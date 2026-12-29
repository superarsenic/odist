+++
title = "Odist"
description = "A fast, keyboard-driven structured document editor built for writers, students, ttrpg designers and keyboard-centric power users."

[extra]
search_title = "Odist: a quiet document editor for writers"
search_text = "A fast, keyboard-driven document editor for writers, students and TTRPG designers. Import and export Word, LibreOffice and Markdown files, and export to PDF. Free and open source, for Windows, macOS and Linux."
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
  { image = "columns", title = "Pages and columns", scheme = "Naysayer", shows = "A chapter with text in two columns, with the page settings on the right" },
  { image = "tables", title = "Table styles", scheme = "Odist", shows = "A table with a header row and a sum, with a choice of table styles on the right" },
  { image = "pages", title = "Page settings", scheme = "Odist", shows = "A white page with the settings for paper, margins and page numbers on the right" },
  { image = "facing", title = "Facing pages", scheme = "Sapphire with metallic colours", shows = "Two pages of a chapter side by side like an open book, in dark blue" },
  { image = "palette", title = "Command palette", scheme = "Rosé Pine", shows = "A list of commands about tables, found by typing the word table" },
  { image = "search", title = "Search in all chapters", scheme = "Steel Blue", shows = "Every place in a project where the word chapter is found" },
  { image = "changes", title = "Comments and tracked changes", scheme = "Everforest", shows = "A page with inserted and deleted words marked, and comments on the right" },
  { image = "revisions", title = "Revisions", scheme = "Kanagawa", shows = "A chapter with its versions for players and for the game master on the right" },
  { image = "split", title = "Two chapters side by side", scheme = "Nord", shows = "One chapter with a picture beside another chapter with columns" },
  { image = "hints", title = "Vim mode with key hints", scheme = "Gruvbox", shows = "A panel that shows which key comes next in Vim mode" },
  { image = "contents", title = "Table of contents of a project", scheme = "Solarized", shows = "A table of contents with page numbers for the chapters of a project" },
  { image = "keys", title = "Key bindings", scheme = "Catppuccin", shows = "The list of commands and their keys in the preferences" },
  { image = "export", title = "Export", scheme = "Odist", shows = "The export window with a choice of formats and chapters and a preview" },
  { image = "preferences", title = "Preferences", scheme = "Oxocarbon", shows = "The preferences for fonts, colour schemes and the window" },
  { image = "free", title = "Distraction-free mode", scheme = "Vague", shows = "Only the text of a chapter on a dark screen, without menus and toolbars" },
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
