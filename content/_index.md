+++
title = "Odist"
description = "A fast, keyboard-driven structured document editor built for writers, students, ttrpg designers and keyboard-centric power users."

[extra]
heading = "A quiet document editor"
lead = "Odist is a fast, keyboard-driven structured document editor built for writers, students, ttrpg designers and keyboard-centric power users. It stays out of your way and lets you work just the way you want."
first_schemes = ["odist", "steelblue", "sapphire", "naysayer"]
files = [
  { id = "windows-x86", system = "Windows 11", processor = "Intel or AMD", name = "odist-windows-x86_64.exe" },
  { id = "windows-arm", system = "Windows 11", processor = "ARM", name = "odist-windows-arm64.exe" },
  { id = "mac-arm", system = "macOS", processor = "Apple silicon", name = "Odist-macos-arm64.zip" },
  { id = "mac-x86", system = "macOS", processor = "Intel", name = "Odist-macos-x86_64.zip" },
  { id = "linux", system = "Linux", processor = "x86-64, glibc 2.36 or newer", name = "odist-linux-x86_64" },
]
gallery = [
  { image = "columns", title = "Pages and columns", scheme = "Naysayer" },
  { image = "tables", title = "Table styles", scheme = "Odist" },
  { image = "pages", title = "Page settings", scheme = "Odist" },
  { image = "facing", title = "Facing pages", scheme = "Sapphire with metallic colours" },
  { image = "palette", title = "Command palette", scheme = "Rosé Pine" },
  { image = "search", title = "Search in all chapters", scheme = "Steel Blue" },
  { image = "changes", title = "Comments and tracked changes", scheme = "Everforest" },
  { image = "revisions", title = "Revisions", scheme = "Kanagawa" },
  { image = "split", title = "Two chapters side by side", scheme = "Nord" },
  { image = "hints", title = "Vim mode with key hints", scheme = "Gruvbox" },
  { image = "contents", title = "Table of contents of a project", scheme = "Solarized" },
  { image = "keys", title = "Key bindings", scheme = "Catppuccin" },
  { image = "export", title = "Export", scheme = "Odist" },
  { image = "preferences", title = "Preferences", scheme = "Oxocarbon" },
  { image = "free", title = "Distraction-free mode", scheme = "Vague" },
]
+++

### Starting it

Odist is one file and needs no installation. On Linux, make it executable first: `chmod +x odist-linux-x86_64`

---

### Warnings

The files have no certificate from Microsoft or Apple yet, so Windows and macOS warn about them when you open them for the first time.

**macOS:** click **Done**. Open **System Settings**, then **Privacy & Security**. Scroll down to **Security** and click **Open Anyway** beside the message about Odist.

**Windows:** click **More info**, then **Run anyway**.

These are test versions. Keep a backup of your work.

---

### Older versions

All versions are on the [releases page](https://github.com/superarsenic/odist/releases).
