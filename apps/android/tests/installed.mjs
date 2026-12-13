import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { _android } from "playwright-core";

const appId = "com.localmind.android";
const fixtureName = "localmind-offline-fixture.txt";
const code = "ORCHID-742";
const [apk, fixture] = process.argv.slice(2);
const adb = (...args) => execFileSync("adb", args, { encoding: "utf8", timeout: 120_000 });
const shell = (...args) => adb("shell", ...args);

adb("install", "-r", apk);
shell("cmd", "connectivity", "airplane-mode", "enable");
shell("svc", "wifi", "disable");
shell("svc", "data", "disable");
assert.equal(shell("settings", "get", "global", "airplane_mode_on").trim(), "1");
adb("push", fixture, `/sdcard/Download/${fixtureName}`);
shell("content", "call", "--uri", "content://media", "--method", "scan_file",
  "--arg", `/sdcard/Download/${fixtureName}`);

async function emulator() {
  const [connected] = await _android.devices();
  assert.ok(connected, "ADB did not detect the Android emulator");
  return connected;
}

let device = await emulator();

async function launch() {
  shell("am", "start", "-W", "-n", `${appId}/.MainActivity`);
  const webview = await device.webView({ pkg: appId }, { timeout: 45_000 });
  const page = await webview.page();
  page.setDefaultTimeout(20_000);
  await page.getByRole("heading", { name: "LocalMind" }).waitFor();
  return page;
}

function button(page, name) {
  return page.getByRole("button", { name, exact: true });
}

async function ask(page, question) {
  await page.getByRole("textbox", { name: "Message", exact: true }).fill(question);
  await button(page, "Send").click();
}

async function answer(page, timeout = 900_000) {
  // Software-emulated CPU decoding can take minutes. Distinguish a stalled reply
  // from one that is still streaming, while bounding the total test duration.
  const deadline = Date.now() + timeout;
  let lastChange = Date.now();
  let previous = "";
  const send = button(page, "Send");
  while (!await send.isVisible()) {
    const current = await page.locator(".assistant[aria-busy=true]").allTextContents();
    const text = current.join("");
    if (text !== previous) { previous = text; lastChange = Date.now(); }
    assert.ok(Date.now() < deadline, "Generation exceeded its overall time budget");
    assert.ok(Date.now() - lastChange < 180_000, "Generation stopped making visible progress");
    await new Promise(resolve => setTimeout(resolve, 1000));
  }
  const error = await page.getByRole("alert").allTextContents();
  assert.deepEqual(error, [], "LocalMind reported an inference error");
  return page.locator(".messages article.assistant").last().innerText();
}

function androidActivity(stage, filename = fixtureName) {
  execFileSync("python3", ["scripts/android/e2e.py", stage, filename], { stdio: "inherit" });
}

try {
  let page = await launch();
  await button(page, "Settings").click();
  await page.getByRole("combobox", { name: "CPU threads" }).selectOption("2");
  await page.getByRole("combobox", { name: "Generation chunk size" }).selectOption("64");
  await button(page, "Chat").click();

  const coldStart = performance.now();
  await ask(page, "What is 2 + 2? Reply with only the answer.");
  assert.match(await answer(page), /(?:^|=)\s*\*{0,2}4\*{0,2}(?:[.\s]|$)/m);
  console.log("Cold offline arithmetic turn including model extraction (ms)", Math.round(performance.now() - coldStart));
  const warmStart = performance.now();
  await ask(page, "Reply with only the word violet.");
  assert.match(await answer(page), /\bviolet\b/i);
  console.log("Warm offline violet turn (ms)", Math.round(performance.now() - warmStart));
  await ask(page, "Reply with only the word orange.");
  assert.match(await answer(page), /\borange\b/i);

  await button(page, "Library").click();
  await button(page, "Import document").click();
  androidActivity("pick");
  await page.getByText("Document indexed.", { exact: true }).waitFor();
  await button(page, "Preview").click();
  await page.getByText(code, { exact: false }).waitFor();
  await page.getByRole("textbox", { name: "Search indexed documents" }).fill("ORCHID");
  await button(page, "Search").click();
  await page.getByText(code, { exact: false }).waitFor();
  await button(page, "Ask document").click();
  await ask(page, "What is the vault code?");
  const grounded = await answer(page);
  assert.match(grounded, /ORCHID-742/);
  assert.match(grounded, /Retrieved excerpts/);
  assert.ok(grounded.includes(fixtureName));
  const citation = page.locator(".assistant details").last();
  await citation.locator("summary").click();
  await citation.locator("blockquote").filter({hasText:code}).waitFor();
  await button(page, "Summary").click();
  assert.match(await answer(page), /Retrieved excerpts/);
  console.log("System picker, indexing, preview, retrieval and summary passed");

  await button(page, "Settings").click();
  await page.getByRole("combobox", { name: "Generation chunk size" }).selectOption("384");
  await button(page, "Chat").click();
  await button(page, "New chat").click();
  await ask(page, "Write a long story about a garden.");
  await page.waitForFunction(() => {
    const tokenText = document.querySelector(".assistant[aria-busy=true] p")?.textContent;
    return tokenText && !tokenText.endsWith("…");
  }, undefined, { timeout: 45_000 });
  await button(page, "Stop").click();
  await page.getByText("Generation stopped.", { exact: true }).waitFor();
  console.log("Generation cancellation passed");
  await button(page, "Settings").click();
  await page.getByRole("combobox", { name: "Generation chunk size" }).selectOption("64");
  await button(page, "Chat").click();
  const replies = page.locator(".messages article.assistant");
  const before = await replies.count();
  await ask(page, "Write a 90 word letter thanking a colleague for their help.");
  const letter = await answer(page);
  assert.doesNotMatch(letter, /Draft incomplete|Generation stopped/);
  assert.ok((await replies.last().locator(".reply").innerText()).trim().split(/\s+/).length >= 90, "Letter ended early");
  assert.equal(await replies.count(), before + 1);
  assert.equal(await button(page, "Continue writing").count(), 0);
  console.log("Automatic multi-slice writing passed");
  await button(page, "Settings").click();
  await page.getByRole("combobox", { name: "Generation chunk size" }).selectOption("768");
  await button(page, "Chat").click();

  const oldPid = shell("pidof", appId).trim();
  const closed = page.waitForEvent("close", { timeout: 20_000 });
  shell("am", "force-stop", appId);
  await closed;
  await device.close();
  device = await emulator();
  page = await launch();
  assert.notEqual(shell("pidof", appId).trim(), oldPid, "Android did not start a new app process");
  await button(page, "History").click();
  const arithmetic = page.locator("article").filter({ hasText: "What is 2 + 2?" });
  await button(arithmetic, "Open chat").click();
  await page.locator(".messages article.assistant").last().waitFor();

  await button(page, "Library").click();
  await page.getByText(fixtureName, { exact: true }).waitFor();
  page.once("dialog", dialog => dialog.accept());
  await button(page, "Delete document").click();
  await page.getByText(fixtureName, { exact: true }).waitFor({ state: "hidden" });

  const scan = "shipment-scan.pdf";
  adb("push", "scripts/android/fixtures/" + scan, "/sdcard/Download/" + scan);
  shell("content", "call", "--uri", "content://media", "--method", "scan_file", "--arg", "/sdcard/Download/" + scan);
  await button(page, "Import document").click();
  androidActivity("pick", scan);
  await page.getByText(scan, { exact: true }).waitFor({timeout:90_000});
  await button(page,"Preview").click();
  await page.getByText(/Shipment 257 arrived Friday/i).waitFor();
  console.log("Bundled PDF OCR recognized the offline scan");

  await button(page, "History").click();
  await button(arithmetic, "Share chat").click();
  androidActivity("share");
  page.once("dialog", dialog => dialog.accept());
  await button(arithmetic, "Delete chat").click();
  await arithmetic.waitFor({ state: "hidden" });
  console.log("Restart persistence, sharing and deletion passed");

  await button(page, "Chat").click();
  await button(page, "New chat").click();
  await ask(page, "Write some good story about a lighthouse keeper.");
  const story = await answer(page);
  assert.match(story, /lighthouse|keeper/i);
  assert.doesNotMatch(story, /(?:story|writing) prompts|here are (?:some|five) ideas/i);
  await button(page, "New chat").click();
  await ask(page, "Make a regression math question with a small numerical dataset.");
  const exercise = await answer(page);
  assert.ok(new Set(exercise.match(/\b\d+(?:\.\d+)?\b/g)).size >= 3, "Exercise lacks numerical data");
  await ask(page, "How? Give me a worked example using those numbers.");
  const worked = await answer(page);
  assert.doesNotMatch(worked, /the user is asking|let me help them/i);
  const paragraphs = worked.split(/\n+/).map(p => p.replace(/^\s*\d+\.\s*/, "").trim()).filter(p => p.length > 60);
  assert.equal(new Set(paragraphs).size, paragraphs.length, "Repeated paragraph in worked example");
  await button(page, "New chat").click();
  await ask(page, "What is the GSTIN of Uttarakhand?");
  assert.match(await answer(page), /\b05\b/);
} finally {
  await device.close();
}
