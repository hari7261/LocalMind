#!/usr/bin/env python3
"""Exercise the installed Tauri app using Android accessibility and the system picker."""

import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

PACKAGE = "com.localmind.android"
FIXTURE = "localmind-offline-fixture.txt"
CODE = "ORCHID-742"


def adb(*args, binary=False):
    return subprocess.check_output(["adb", *args], text=not binary, timeout=35)


def shell(*args):
    return adb("shell", *args)


def snapshot():
    shell("uiautomator", "dump", "/sdcard/localmind-e2e.xml")
    raw = adb("exec-out", "cat", "/sdcard/localmind-e2e.xml")
    return ET.fromstring(raw)


def wait(predicate, limit=35, description="UI condition"):
    deadline = time.monotonic() + limit
    last_snapshot = None
    while time.monotonic() < deadline:
        try:
            last_snapshot = snapshot()
            result = predicate(last_snapshot)
            if result is not None and result is not False:
                return result
        except (subprocess.CalledProcessError, ET.ParseError):
            pass
        time.sleep(0.5)
    if last_snapshot is not None:
        print(ET.tostring(last_snapshot, encoding="unicode"), file=sys.stderr)
    raise AssertionError(f"Timed out waiting for {description}")


def labels(node):
    return node.get("text", ""), node.get("content-desc", "")


def find(tree, label, *, contains=False, enabled=True, actionable=False):
    for node in tree.iter("node"):
        if enabled and node.get("enabled") != "true":
            continue
        if actionable and node.get("clickable") != "true" and node.get("focusable") != "true":
            continue
        if any((label in value if contains else label == value) for value in labels(node)):
            return node
    return None


def seen(label, limit=35, *, contains=False):
    return wait(lambda tree: find(tree, label, contains=contains), limit, label)


def tap_node(node):
    left, top, right, bottom = map(int, re.findall(r"\d+", node.attrib["bounds"]))
    shell("input", "tap", str((left + right) // 2), str((top + bottom) // 2))


def tap(label, limit=35):
    def control(tree):
        node = find(tree, label, actionable=True)
        return node if node is not None else find(tree, label)

    tap_node(wait(control, limit, label))


def type_text(label, text):
    tap(label)
    shell("input", "text", text.replace(" ", "%s"))


def dismiss_keyboard():
    keyboard = shell("dumpsys", "input_method")
    if "mInputShown=true" in keyboard or "mIsInputViewShown=true" in keyboard:
        shell("input", "keyevent", "KEYCODE_BACK")


def start():
    shell("am", "start", "-W", "-n", f"{PACKAGE}/.MainActivity")
    seen("LocalMind")


def answer(marker, timeout=250):
    try:
        seen(marker, timeout, contains=True)
        seen("New chat", 270)
    except AssertionError:
        raise AssertionError(f"No expected completed answer containing {marker!r}") from None


def main():
    apk, fixture = sys.argv[1:]
    adb("install", "-r", apk)
    shell("cmd", "connectivity", "airplane-mode", "enable")
    shell("svc", "wifi", "disable")
    shell("svc", "data", "disable")
    assert shell("settings", "get", "global", "airplane_mode_on").strip() == "1"
    adb("push", fixture, f"/sdcard/Download/{FIXTURE}")
    shell("content", "call", "--uri", "content://media", "--method", "scan_file",
          "--arg", f"/sdcard/Download/{FIXTURE}")

    start()
    tap("Settings")
    tap("Response token limit")
    tap("64")
    tap("Chat")
    type_text("Message", "What is 2 + 2? Reply with only the answer.")
    dismiss_keyboard()
    tap("Send")
    wait(lambda tree: any(
        re.search(r"(?:^|=)\s*\*{0,2}4\*{0,2}(?:[.\s]|$)", text)
        for node in tree.iter("node") for text in labels(node)
    ), 250, "arithmetic response from bundled model")
    seen("New chat", 270)

    tap("Library")
    tap("Import document")
    try:
        file_node = seen(FIXTURE, 15)
    except AssertionError:
        tree = snapshot()
        roots = find(tree, "Show roots")
        if roots is None:
            roots = find(tree, "Open navigation drawer")
        if roots is not None:
            tap_node(roots)
        tap("Downloads")
        file_node = seen(FIXTURE)
    tap_node(file_node)
    seen("Document indexed.")
    tap("Preview")
    seen(CODE, contains=True)
    type_text("Search indexed documents", "ORCHID")
    dismiss_keyboard()
    tap("Search")
    seen(CODE, contains=True)
    tap("Ask document")
    type_text("Message", "What is the vault code?")
    dismiss_keyboard()
    tap("Send")
    answer(CODE)
    seen("Retrieved excerpts", contains=True)
    seen(FIXTURE, contains=True)

    tap("Summary")
    answer("Retrieved excerpts")

    tap("Settings")
    tap("Response token limit")
    tap("384")
    tap("Chat")
    tap("New chat")
    type_text("Message", "Write a long story about a garden.")
    dismiss_keyboard()
    send = seen("Send")
    tap_node(send)
    # The composer swaps Send for Stop in the same action area. Avoid waiting
    # for accessibility idleness while generated tokens update the WebView.
    time.sleep(1)
    tap_node(send)
    seen("Generation stopped.", 45)
    tap("History")
    seen("What is 2 + 2?", contains=True)

    shell("am", "force-stop", PACKAGE)
    start()
    tap("History")
    seen("What is 2 + 2?", contains=True)
    tap("Open chat")
    seen("You")
    tap("Library")
    seen(FIXTURE)
    tap("Delete document")
    tap("OK")
    wait(lambda tree: find(tree, FIXTURE) is None, description="document deletion")

    tap("History")
    tap("Share chat")
    wait(lambda tree: any("chooser" in node.get("resource-id", "").lower()
                          for node in tree.iter("node")), description="Android share sheet")
    shell("input", "keyevent", "KEYCODE_BACK")
    tap("Delete chat")
    tap("OK")
    print("Installed APK passed offline inference, cancellation, document retrieval, persistence, sharing and deletion.")


if __name__ == "__main__":
    main()
