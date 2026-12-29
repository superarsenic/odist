# Writing extensions

Extensions add features to Odist. They are written in Lua and use the global table `odist` to communicate with the program. This page is a tutorial and a complete reference.

An extension can:

- add commands
- add a tab to the settings panel, with text, buttons, number fields and progress bars
- show text in the status bar
- read the title and word count of the open chapter and of the project
- store its own data in a chapter or in the project
- add [blocks](#blocks) with fields, such as stat blocks, without code

An extension cannot:

- read or change the text of a chapter
- show text fields or open windows
- access files, the network, other programs or the clock

To request a feature, open an [issue](https://github.com/superarsenic/odist/issues).

## Your first extension

This extension stores the word count of the open chapter when you press a button. It then shows how many words you have written since.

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

Odist installs an extension from a single JSON file, in which the field `code` contains the code. This Python script creates that file:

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
2. Community extensions are off by default. Click **Enable community extensions…** and read the warning.
3. Click **Install from a file…** and choose the file.

To update the extension, pack it and install it again. A file with the same `id` replaces the installed version and keeps its stored data.

## Execution model

Odist runs the code of an extension in three phases. The phase determines which functions are available.

| Phase | When it runs | What is available |
|---|---|---|
| Start | Once, when Odist starts or the extension is turned on. Odist runs `main.luau` from top to bottom. | Registering commands, the tab and the status text. No chapter data is available yet. |
| Draw | Each time Odist updates the tab or the status text, for example after the user types a word. Odist calls the `view` callbacks. | Reading data |
| Action | When the user runs a command, clicks a button or changes a number field. Odist calls the `run`, `pressed` or `changed` callback. | Reading and storing data, opening the tab |

After each action, Odist draws the tab again. You do not need to update it yourself.

This example uses all three phases:

```lua
odist.tab("Counter", function()
	local count = odist.project.data.count or 0
	return {
		odist.text(`Count: {count}`),
		odist.button("Add one", function()
			odist.project.data.count = count + 1
		end),
	}
end)
```

The call to `odist.tab` runs in the start phase. Its callback runs in the draw phase. The callback of `odist.button` runs in the action phase: it stores the new count, and Odist then draws the tab again.

## API

**Registration.** Available in the start phase.

| Function | Description |
|---|---|
| [`odist.command(id, title, run)`](#odist-command-id-title-run) | Adds a command |
| [`odist.tab(title, view)`](#odist-tab-title-view) | Adds a tab to the settings panel |
| [`odist.status(view)`](#odist-status-view) | Adds text to the status bar |

**Tab elements.** Returned by the `view` callback of the tab.

| Function | Description |
|---|---|
| [`odist.section(title)`](#odist-section-title) | Heading |
| [`odist.text(text)`](#odist-text-text) | Line of text |
| [`odist.button(label, pressed)`](#odist-button-label-pressed) | Button |
| [`odist.number(label, value, changed, step)`](#odist-number-label-value-changed-step) | Number field |
| [`odist.progress(part, label)`](#odist-progress-part-label) | Progress bar |

**Data.** Can be read in the draw and action phases.

| Value | Description |
|---|---|
| [`odist.chapter`](#odist-chapter) | The open chapter, or `nil` |
| [`odist.project`](#odist-project) | The project |

**Actions.** Available in the action phase.

| Function | Description |
|---|---|
| [`odist.showTab()`](#odist-showtab) | Opens the tab of the extension |
| [`odist.chapter.data.name = value`](#storing-data) | Stores a value in the chapter |
| [`odist.project.data.name = value`](#storing-data) | Stores a value in the project |

## Registration

### odist.command(id, title, run)

Adds a command to the command palette. Users can assign a shortcut to it in Preferences, under Key bindings.

| Parameter | Type | Description |
|---|---|---|
| `id` | string | Identifier of the command, unique within the extension. Letters, digits and hyphens. |
| `title` | string | Title in the command palette. At most 28 characters. |
| `run` | function | Called without arguments when the user runs the command. |

```lua
odist.command("done", "Mark chapter as done", function()
	if odist.chapter then
		odist.chapter.data.done = true
	end
end)
```

### odist.tab(title, view)

Adds a tab to the settings panel. An extension can have one tab.

| Parameter | Type | Description |
|---|---|---|
| `title` | string | Title of the tab. At most 28 characters. |
| `view` | function | Returns a list of [tab elements](#tab-elements), from top to bottom. |

```lua
odist.tab("Chapter", function()
	if not odist.chapter then
		return { odist.text("No chapter is open.") }
	end
	return {
		odist.section("Title"),
		odist.text(odist.chapter.title),
	}
end)
```

### odist.status(view)

Adds text to the status bar. An extension can have one status text.

| Parameter | Type | Description |
|---|---|---|
| `view` | function | Returns a string, or `nil` to show nothing. |

```lua
odist.status(function()
	if odist.chapter and odist.chapter.data.done then
		return "Done"
	end
	return nil
end)
```

## Tab elements

The `view` callback of a tab returns a list of the elements below. Their colours and size follow the preferences of the user.

### odist.section(title)

A heading for the elements that follow it.

| Parameter | Type | Description |
|---|---|---|
| `title` | string | Text of the heading |

### odist.text(text)

A line of text.

| Parameter | Type | Description |
|---|---|---|
| `text` | string | Text to show |

Use backticks and braces to insert a value into a string:

```lua
odist.tab("Project", function()
	return {
		odist.section("Project"),
		odist.text(`The title is {odist.project.title}.`),
	}
end)
```

### odist.button(label, pressed)

A button.

| Parameter | Type | Description |
|---|---|---|
| `label` | string | Text on the button |
| `pressed` | function | Called without arguments when the user clicks the button. |

```lua
odist.tab("Chapter state", function()
	local chapter = odist.chapter
	if not chapter then
		return { odist.text("No chapter is open.") }
	end
	return {
		odist.text(`State: {chapter.data.state or "none"}`),
		odist.button("Draft", function()
			chapter.data.state = "draft"
		end),
		odist.button("Finished", function()
			chapter.data.state = "finished"
		end),
	}
end)
```

### odist.number(label, value, changed, step)

A field for a positive whole number, with buttons to decrease and increase it.

| Parameter | Type | Description |
|---|---|---|
| `label` | string | Text beside the field |
| `value` | number or `nil` | Number to show. `nil` leaves the field empty. |
| `changed` | function | Called with the new number, or with `nil` if the user clears the field. |
| `step` | number | Optional. Amount by which the buttons change the number. The default is 1. |

The field does not store the number. Store it in the `changed` callback:

```lua
odist.tab("Goal", function()
	local data = odist.project.data
	return {
		odist.number("Words", data.goal, function(typed)
			data.goal = typed
		end, 1000),
	}
end)
```

### odist.progress(part, label)

A progress bar.

| Parameter | Type | Description |
|---|---|---|
| `part` | number | Progress from `0` (empty) to `1` (full) |
| `label` | string | Description for screen readers. It is not visible. To show it as well, add an `odist.text`. |

```lua
odist.tab("Progress", function()
	return {
		odist.text("400 of 1,000 words"),
		odist.progress(400 / 1000, "400 of 1,000 words"),
	}
end)
```

### Conditional elements

To add elements under a condition, build the list with `table.insert`:

```lua
odist.tab("Words", function()
	local rows = { odist.section("Words") }
	if odist.chapter and odist.chapter.words then
		table.insert(rows, odist.text(`{odist.chapter.words} in this chapter`))
	end
	return rows
end)
```

## Data

### odist.chapter

The open chapter, or `nil` if no chapter is open. Check for `nil` before you use a field.

| Field | Type | Description |
|---|---|---|
| `title` | string | Title of the chapter. Read-only. |
| `words` | number or `nil` | Word count. `nil` until Odist has counted. Read-only. |
| `data` | table | [Stored data](#storing-data) of the extension in this chapter |

### odist.project

The project. It is never `nil`.

| Field | Type | Description |
|---|---|---|
| `title` | string | Title of the project. Read-only. |
| `words` | number or `nil` | Word count of all chapters. `nil` until Odist has counted. Read-only. |
| `data` | table | [Stored data](#storing-data) of the extension in this project |

```lua
odist.tab("Count", function()
	local words = odist.project.words
	if not words then
		return { odist.text("Counting…") }
	end
	return { odist.text(`{words} words in {odist.project.title}`) }
end)
```

## Actions

### odist.showTab()

Opens the tab of the extension, and the settings panel if it is closed.

```lua
odist.tab("Notes", function()
	return { odist.text("This is the tab.") }
end)

odist.command("show", "Show my tab", function()
	odist.showTab()
end)
```

### Storing data

Assign a value to a field of `data` to store it. Assign `nil` to delete it. Stored data remains available after Odist is closed.

| Table | Scope | Undo |
|---|---|---|
| `odist.chapter.data` | One chapter | Yes |
| `odist.project.data` | The project | No |

```lua
odist.command("save", "Save example values", function()
	odist.project.data.goal = 50000
	odist.project.data.name = "First draft"
	odist.project.data.started = true
end)

odist.command("forget", "Forget example values", function()
	odist.project.data.goal = nil
	odist.project.data.name = nil
	odist.project.data.started = nil
end)
```

These rules apply:

- Values are numbers, strings or booleans. Tables and functions cannot be stored.
- Names contain letters, digits and hyphens. A name with a hyphen needs brackets: `data["goal-1"]`.
- If a callback fails, Odist discards all changes that it made.
- Each extension can access only its own data.

Variables in your code are not stored. They are lost when Odist closes.

## Complete example

This extension sets a word goal for each chapter. It adds a tab with a number field and a progress bar, a status text and a command.

```lua
local function percent(chapter)
	return math.floor(100 * chapter.words / chapter.data.goal)
end

odist.tab("Chapter goal", function()
	local chapter = odist.chapter
	if not chapter then
		return { odist.text("No chapter is open.") }
	end
	local rows = {
		odist.section(chapter.title),
		odist.number("Word goal", chapter.data.goal, function(typed)
			chapter.data.goal = typed
		end, 100),
	}
	if chapter.words and chapter.data.goal then
		local text = `{chapter.words} of {chapter.data.goal} words`
		table.insert(rows, odist.text(text))
		table.insert(rows, odist.progress(chapter.words / chapter.data.goal, text))
	end
	return rows
end)

odist.status(function()
	local chapter = odist.chapter
	if chapter and chapter.words and chapter.data.goal then
		return `{percent(chapter)}% of goal`
	end
	return nil
end)

odist.command("show", "Show chapter goal", function()
	odist.showTab()
end)
```

## Lua environment

Odist uses [Luau](https://luau.org), a dialect of Lua. Luau supports string interpolation (`` `{count} words` ``) and compound assignment (`count += 1`).

| Available | Not available |
|---|---|
| `string`, `table`, `math`, `utf8`, `coroutine` | `io`, `os`, `debug`, `package` |
| `pairs`, `ipairs`, `type`, `tostring`, `tonumber`, `select`, `unpack`, `next` | `require`, `loadstring`, `print` |
| `pcall`, `error`, `assert` | `getfenv`, `setfenv`, `newproxy`, `collectgarbage`, `gcinfo` |

Because `require` is not available, all code must be in one file.

## Limits

| Item | Limit |
|---|---|
| Run time of one call | 200 milliseconds |
| Memory | 32 MB |
| Commands | 50 |
| Title of a command or tab | 28 characters |
| Elements in a tab | 200 |
| Text in a tab or in the status bar | 1,000 characters |
| Number in a number field | 1,000,000,000 |
| Stored values | 200 in each chapter, 200 in the project |
| Name of a stored value | 60 characters |
| Stored string | 10,000 bytes |
| Blocks | 100 |

## Troubleshooting

If the code fails, Odist stops the extension and shows its name, the error and the line number. Odist and other extensions continue to run. Correct the code, pack it and install it again.

To inspect a value, show it in the tab with `odist.text(tostring(value))`.

| Error | Cause and solution |
|---|---|
| `commands, the tab and the status are named only at the start` | `odist.command`, `odist.tab` or `odist.status` was called in a callback. Call it at the top level of the code. |
| `this is possible only when a command, a button or a field is used` | The code stored data or called `odist.showTab()` outside the action phase. Move the call into a `run`, `pressed` or `changed` callback. |
| `attempt to index nil with 'title'` | No chapter is open. Check that `odist.chapter` is not `nil`. |
| `only numbers, texts, true and false can be kept` | The code tried to store a table or a function. |
| `no chapter is open` | The code stored data in a chapter that is no longer open. |
| `a tab holds only what odist makes` | The list contains a value that is not a tab element. Use `odist.text` for strings. |
| `It took too long.` | A call exceeded the time limit. |
| `It used too much memory.` | The extension exceeded the memory limit. |

## Blocks

A block is a box with fields that the user fills in, such as a stat block or a character sheet. Blocks are defined in `extension.json` and need no code. Users add a block with **Insert → Block…**

This `extension.json` defines one block:

```json
{
  "format": "odist-extension",
  "formatVersion": 1,
  "id": "example.tavern",
  "name": "Tavern",
  "version": "1.0",
  "author": "Your name",
  "licence": "CC0-1.0",
  "blocks": [
    {
      "type": "tavern",
      "name": "Tavern",
      "boxStyle": "sidebar",
      "fields": [
        { "name": "name", "kind": "text", "style": "Heading 3" },
        { "name": "prices", "kind": "values", "values": ["Bed", "Meal", "Ale"] },
        { "name": "rumours", "title": "Rumours", "kind": "text" }
      ]
    }
  ]
}
```

An extension without code does not need to be packed. Save the file as `tavern.odist-extension` and install it.

Properties of a block:

| Property | Description |
|---|---|
| `type` | Identifier of the block. Lowercase letters, digits and hyphens. Do not change it after release. |
| `name` | Name shown to the user |
| `boxStyle` | Style of the box: `note`, `tip`, `warning`, `sidebar` or `read-aloud` |
| `fields` | List of fields, from top to bottom |

Properties of a field:

| Property | Description |
|---|---|
| `name` | Identifier of the field |
| `kind` | `text` for paragraphs, or `values` for a small table |
| `title` | Optional. Label above the field. |
| `style` | Optional, for `text` only. Paragraph style, such as `Heading 3`. |
| `values` | For `values` only. List of column titles. |

An extension can contain both blocks and code, but the code cannot access the content of blocks.

## Extension file

An extension file is a JSON file with the ending `.odist-extension`. It has these properties:

| Property | Description |
|---|---|
| `format` | Always `odist-extension` |
| `formatVersion` | `2` for extensions with code, `1` for extensions without code |
| `id` | Identifier of the extension: your name and the name of the extension, such as `anna.word-mark`. Lowercase letters, digits and hyphens. Do not change it after release, because stored data and blocks are linked to it. |
| `name`, `version`, `author`, `licence` | Information shown to the user. All four are required. |
| `blocks` | Optional. List of [blocks](#blocks). |
| `code` | Optional. The code, added by `pack.py`. |

To share an extension, distribute this file. Anyone can read the code in it. Use `licence` to state the terms of use.

## Version history

| Odist | Changes |
|---|---|
| 0.7.0 | Code in Lua (`formatVersion` 2) |
| 0.3.0 | Blocks (`formatVersion` 1) |
