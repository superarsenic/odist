# Writing extensions

An extension is one text file with the ending `.odist-extension`. It can add blocks with named fields, and it can contain code that adds commands, a tab in the settings panel and a text in the status bar. The code is written in Lua, in the variant [Luau](https://luau.org). Code needs Odist 0.7.0 or newer.

## Your first extension

This extension keeps a note about the chapter that is open: how many words it had when you last pressed a button.

```json
{
  "format": "odist-extension",
  "formatVersion": 2,
  "id": "example.word-mark",
  "name": "Word mark",
  "version": "1.0",
  "author": "Your name",
  "licence": "CC0-1.0"
}
```

Save this as `extension.json` in a new folder named `word-mark`. Save the code beside it as `main.luau`:

```lua
odist.command("show", "Show word mark", function()
	odist.showTab()
end)

odist.tab("Word mark", function()
	local chapter = odist.chapter
	if not chapter then
		return { odist.text("No chapter is open.") }
	end
	local rows = { odist.section(chapter.title) }
	if not chapter.words then
		table.insert(rows, odist.text("Counting…"))
		return rows
	end
	local mark = chapter.data.mark
	if mark then
		table.insert(rows, odist.text(`{chapter.words - mark} words since the mark`))
	end
	table.insert(rows, odist.button("Set mark", function()
		chapter.data.mark = chapter.words
	end))
	return rows
end)
```

Put both into one file. The file is JSON, and its field `code` holds the code as text. This Python script does it:

```python
import json, pathlib, sys

folder = pathlib.Path(sys.argv[1]).resolve()
package = json.loads((folder / "extension.json").read_text(encoding="utf-8"))
package["code"] = (folder / "main.luau").read_text(encoding="utf-8")
file = folder / (folder.name + ".odist-extension")
file.write_text(json.dumps(package, indent=2, ensure_ascii=False), encoding="utf-8")
```

Save it as `pack.py` beside the folder and run `python pack.py word-mark`.

To install the file:

1. Click the logo in the top bar of Odist and choose **Extensions…**
2. Community extensions are off at first. Click **Enable community extensions…** and read the warning.
3. Click **Install from a file…** and choose the file.

After a change, pack and install it again. The new file replaces the old one because the `id` is the same. The kept values stay.

## The file

| Field | Holds |
|---|---|
| `format` | Always `odist-extension` |
| `formatVersion` | `2` for an extension with code, `1` for one without. Versions of Odist before 0.7.0 only read `1`. |
| `id` | `publisher.extension`, in lowercase letters, digits and hyphens. Never change it: kept values and blocks belong to it. |
| `name`, `version`, `author`, `licence` | One line of text each. All four are needed and shown to people. |
| `blocks` | A list of blocks, if the extension adds any |
| `code` | The code, if the extension has any |

Odist ignores fields it does not know. A file can be 16 MB at most.

## Commands, tab and status

Call these three while the code starts, not later from inside a function.

### odist.command(id, title, run)

Adds a command to the command palette. `run` is called when somebody uses it. `id` has letters, digits and hyphens, and each command needs its own. `title` has 28 letters at most. An extension can have 50 commands.

```lua
odist.command("reset", "Reset word mark", function()
	if odist.chapter then
		odist.chapter.data.mark = nil
	end
end)
```

People can give the command a key. In the key bindings file it is called `extension.<id of the extension>.<id>`, here `extension.example.word-mark.reset`.

### odist.tab(title, view)

Adds a tab to the settings panel. An extension can have one. `view` returns a list of parts, which are described below. Odist calls it again when something it can read has changed.

### odist.status(view)

Adds a text to the status bar. `view` returns the text, or `nil` to show nothing.

```lua
odist.status(function()
	local mark = odist.chapter and odist.chapter.data.mark
	return mark and `Mark at {mark}` or nil
end)
```

### odist.showTab()

Opens the tab of the extension. It works only inside a command, a button or a field.

## Parts of a tab

Odist draws all parts itself, in the colours and the size that the person has chosen. A tab can have 200 parts, and a text in it 1,000 letters.

### odist.section(title)

A heading.

### odist.text(text)

A line of text.

### odist.progress(part, label)

A bar. `part` goes from `0` for empty to `1` for full. Screen readers read `label`.

```lua
odist.progress(0.4, "400 of 1,000 words")
```

### odist.number(label, value, changed, step)

A field for a whole number above 0, with a plus and a minus button. `value` is the number to show, or `nil` for an empty field. `changed` is called with the new number, or with `nil` when the field was emptied. `step` is what the buttons add; without it they add 1.

```lua
odist.number("Goal", odist.chapter.data.goal, function(typed)
	odist.chapter.data.goal = typed
end, 100)
```

### odist.button(label, pressed)

A button. `pressed` is called on a click.

### Parts that are only sometimes there

`false` in the list is skipped, so a part can depend on something. Do not use `nil` for this in the middle of a list: Lua may end the list there.

```lua
return {
	odist.section("Chapter"),
	odist.chapter ~= nil and odist.text(odist.chapter.title),
	odist.text("This line is always there."),
}
```

## Reading the chapter and the project

`odist.chapter` is the open chapter, or `nil` if none is open. `odist.project` is always there. Both have the same fields:

| Field | Holds |
|---|---|
| `title` | The name |
| `words` | The number of words, or `nil` while Odist counts them |
| `data` | The values that your extension keeps |

An extension can not read the text of a chapter.

## Keeping values

`odist.chapter.data` is saved in the chapter, and people can undo changes to it. `odist.project.data` is saved with the project.

```lua
odist.project.data.goal = 50000
odist.project.data.goal = nil
```

- A value is a number, a text of 10,000 bytes at most, `true` or `false`. `nil` removes it. Tables can not be kept.
- A name has letters, digits and hyphens, 60 at most. There is room for 200 values in each place.
- Values can only change inside a command, a button or a field, not while a tab or the status is drawn.
- If the function fails halfway, none of its changes are kept.
- No extension can see the values of another one.

## Blocks

An extension can add blocks with named fields, with or without code. This is the stat block from the extension Stat blocks, a little shorter:

```json
"blocks": [
  {
    "type": "stat-block",
    "name": "Stat block",
    "boxStyle": "sidebar",
    "fields": [
      { "name": "name", "kind": "text", "style": "Heading 3" },
      { "name": "abilities", "kind": "values",
        "values": ["STR", "DEX", "CON", "INT", "WIS", "CHA"] },
      { "name": "actions", "title": "Actions", "kind": "text" }
    ]
  }
]
```

| Field | Holds |
|---|---|
| `type` | The name of the block inside the extension, in lowercase letters, digits and hyphens. Do not change it later. |
| `name` | The name that people see |
| `boxStyle` | `note`, `tip`, `warning`, `sidebar` or `read-aloud` |
| `fields` | The fields, in their order |

A field has a `name` and a `kind`. The kind `text` holds paragraphs, and `style` names their paragraph style. The kind `values` is a small table with a title above each value. `title` is a label above the field.

## Limits

- There is no access to files, the network, other programs, the clock or the text of a chapter.
- The libraries `string`, `table`, `math`, `utf8` and `coroutine` are there, and the basic functions of Luau. `require`, `print`, `loadstring`, `getfenv`, `setfenv`, `newproxy`, `collectgarbage` and `gcinfo` are not.
- Each call can take 200 milliseconds.
- An extension can use 32 MB of memory.

## When something goes wrong

Odist stops the extension and shows its name, the reason and the line in the code. The rest of Odist goes on. To start it again, turn it off and on in Preferences, or install a new file.

| Message | Reason |
|---|---|
| It took too long. | A call took more than 200 milliseconds |
| It used too much memory. | The extension used more than 32 MB |
| commands, the tab and the status are named only at the start | `odist.command`, `odist.tab` or `odist.status` was called inside a function |
| this is possible only when a command, a button or a field is used | A value was changed, or the tab opened, while a tab or the status was drawn |
| only numbers, texts, true and false can be kept | A table or a function was put into `data` |
| no chapter is open | A value was put into the data of a chapter that is not there any more |
| a tab holds only what odist makes | `view` returned a list with something other than the parts above |

## Sharing an extension

Give the `.odist-extension` file to others. Everyone can read the code in it. Choose a licence that says what they may do with it, and write its short name into `licence`.

## Versions of the API

| Odist | Format | New |
|---|---|---|
| 0.7.0 | 2 | Code, with everything on this page |
| 0.3.0 | 1 | Blocks |
