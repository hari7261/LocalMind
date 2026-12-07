#!/usr/bin/env python3
"""Drive system activities outside the LocalMind WebView."""

import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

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
    dismissed_launcher = False
    while time.monotonic() < deadline:
        try:
            last_snapshot = snapshot()
            launcher_messages = (
                "Pixel Launcher isn't responding",
                "Launcher3 isn't responding",
                "Quickstep isn't responding",
                "Launcher isn't responding",
            )
            if not dismissed_launcher and any(find(last_snapshot, label) is not None
                                              for label in launcher_messages):
                close = next((node for node in last_snapshot.iter("node")
                              if node.get("resource-id") == "android:id/aerr_close"), None)
                if close is not None:
                    print("Closing an unresponsive emulator launcher to reveal the system activity.",
                          file=sys.stderr)
                    tap_node(close)
                    dismissed_launcher = True
                    continue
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


def pick(fixture_name):
    try:
        file_node = seen(fixture_name, 15)
    except AssertionError:
        tree = snapshot()
        roots = find(tree, "Show roots")
        if roots is None:
            roots = find(tree, "Open navigation drawer")
        if roots is not None:
            tap_node(roots)
        tap("Downloads")
        file_node = seen(fixture_name)
    tap_node(file_node)


def share():
    wait(lambda tree: any("chooser" in node.get("resource-id", "").lower()
                          for node in tree.iter("node")), description="Android share sheet")
    shell("input", "keyevent", "KEYCODE_BACK")


if __name__ == "__main__":
    stage, fixture = sys.argv[1:]
    if stage == "pick":
        pick(fixture)
    elif stage == "share":
        share()
    else:
        raise ValueError(f"Unknown activity stage {stage}")
