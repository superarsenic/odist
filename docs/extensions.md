# Writing extensions

An extension adds something of your own to Odist. You write its code in Lua. It talks to Odist through one table, `odist`, and this page explains everything in that table.

An extension can:

- add commands
- add a tab to the settings panel, with texts, buttons, number fields and progress bars
- show a text in the status bar
- read the title and the number of words of the open chapter and of the project
- save its own values with a chapter or with the project
- add [blocks with fields](#blocks), such as a stat block, for which no code is needed

An extension cannot:

- read or change the text of a chapter
- show a field for typing text, or open a window
- use files, the network, other programs or the clock

Is something missing that you need? Write an [issue](https://github.com/superarsenic/odist/issues).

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

## How the code runs

Your code runs at three different times. What you may call depends on the time.

**1. At the start.** Odist runs `main.luau` once from top to bottom, when the extension is turned on or Odist starts. Here you tell Odist what the extension adds: its commands, its tab and its status text. No chapter can be read yet.

**2. When Odist draws.** Odist calls the function of your tab, and that of your status text, to ask what to show. It calls them again when something changes, for example when the person types a word. These functions can read, but they cannot save anything.

**3. When the person does something.** Odist calls your function when the person uses your command, clicks your button or changes your number field. Only these functions can save values. Afterwards Odist draws the tab again, so you never update the tab yourself.

This extension has all three:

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

`odist.tab` runs at the start. The function inside it runs when Odist draws the tab. The function inside `odist.button` runs on a click. It saves a new count, and Odist draws the tab with that count.

## Everything you can call

This is the whole API.

**Add something to Odist.** Call these at the start, not inside another function.

| Call | What it does |
|---|---|
| [`odist.command(id, title, run)`](#odist-command-id-title-run) | Adds a command |
| [`odist.tab(title, view)`](#odist-tab-title-view) | Adds a tab to the settings panel |
| [`odist.status(view)`](#odist-status-view) | Adds a text to the status bar |

**Fill the tab.** Return these from the function of your tab.

| Call | What it shows |
|---|---|
| [`odist.section(title)`](#odist-section-title) | A heading |
| [`odist.text(text)`](#odist-text-text) | A line of text |
| [`odist.button(label, pressed)`](#odist-button-label-pressed) | A button |
| [`odist.number(label, value, changed, step)`](#odist-number-label-value-changed-step) | A field for a number |
| [`odist.progress(part, label)`](#odist-progress-part-label) | A progress bar |

**Read.** Use these when Odist draws or when the person does something.

| Value | What it is |
|---|---|
| [`odist.chapter`](#odist-chapter) | The open chapter, or `nil` if no chapter is open |
| [`odist.project`](#odist-project) | The project |
| `odist.chapter.title`, `odist.project.title` | The name, a text |
| `odist.chapter.words`, `odist.project.words` | The number of words, or `nil` while Odist counts |
| `odist.chapter.data`, `odist.project.data` | The values that your extension has saved |

**Change.** Use these only when the person does something.

| Call | What it does |
|---|---|
| [`odist.chapter.data.name = value`](#saving-values) | Saves a value with the chapter |
| [`odist.project.data.name = value`](#saving-values) | Saves a value with the project |
| [`odist.showTab()`](#odist-showtab) | Opens your tab |

## Adding to Odist

### odist.command(id, title, run)

Adds a command. People find it in the command palette by its title.

| Argument | Type | Meaning |
|---|---|---|
| `id` | text | A short name for the command, different for each of your commands. It has letters, digits and hyphens. |
| `title` | text | What people see, 28 letters at most |
| `run` | function | Called when the person uses the command. It gets no arguments. |

```lua
odist.command("done", "Mark chapter as done", function()
	if odist.chapter then
		odist.chapter.data.done = true
	end
end)
```

An extension can have 50 commands. People can give a command a key in Preferences, under Key bindings.

### odist.tab(title, view)

Adds a tab to the settings panel. An extension can have one tab.

| Argument | Type | Meaning |
|---|---|---|
| `title` | text | The title of the tab, 28 letters at most |
| `view` | function | Returns a list of the parts to show, from top to bottom |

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

Adds a text to the status bar. An extension can have one.

| Argument | Type | Meaning |
|---|---|---|
| `view` | function | Returns the text to show, or `nil` to show nothing |

```lua
odist.status(function()
	if odist.chapter and odist.chapter.data.done then
		return "Done"
	end
	return nil
end)
```

### odist.showTab()

Opens your tab, also when the settings panel is closed. Call it only when the person does something. It is most useful in a command:

```lua
odist.tab("Notes", function()
	return { odist.text("This is the tab.") }
end)

odist.command("show", "Show my tab", function()
	odist.showTab()
end)
```

## Parts of a tab

The function of your tab returns a list of parts. Odist draws them in the colours and the size that the person has chosen. A tab can have 200 parts.

### odist.section(title)

A heading above the parts that follow it.

### odist.text(text)

A line of text, 1,000 letters at most. To show a number, put it into a text with backticks and braces:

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

| Argument | Type | Meaning |
|---|---|---|
| `label` | text | The text on the button |
| `pressed` | function | Called on a click. It gets no arguments. |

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

A field for a whole number above 0, with a minus and a plus button.

| Argument | Type | Meaning |
|---|---|---|
| `label` | text | The text beside the field |
| `value` | number or `nil` | The number to show. `nil` shows an empty field. |
| `changed` | function | Called with the new number, or with `nil` if the person emptied the field |
| `step` | number | How much the buttons add or take away. You can leave it out; then it is 1. |

The field does not save the number. Do that in `changed`:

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

| Argument | Type | Meaning |
|---|---|---|
| `part` | number | How full the bar is: `0` is empty, `0.5` is half, `1` is full |
| `label` | text | Read aloud by screen readers. It is not shown, so add an `odist.text` if people should see it. |

```lua
odist.tab("Progress", function()
	return {
		odist.text("400 of 1,000 words"),
		odist.progress(400 / 1000, "400 of 1,000 words"),
	}
end)
```

### Showing a part only sometimes

Start with a list and add to it with `table.insert`:

```lua
odist.tab("Words", function()
	local rows = { odist.section("Words") }
	if odist.chapter and odist.chapter.words then
		table.insert(rows, odist.text(`{odist.chapter.words} in this chapter`))
	end
	return rows
end)
```

## Reading

### odist.chapter

The chapter that is open. It is `nil` if no chapter is open, so check it first: `if odist.chapter then`.

| Field | Type | Meaning |
|---|---|---|
| `title` | text | The name of the chapter |
| `words` | number or `nil` | The number of words. It is `nil` for a moment while Odist counts. |
| `data` | table | The values that your extension has saved with this chapter |

### odist.project

The project. It is always there and has the same three fields.

| Field | Type | Meaning |
|---|---|---|
| `title` | text | The name of the project |
| `words` | number or `nil` | The number of words in all chapters. It is `nil` for a moment while Odist counts. |
| `data` | table | The values that your extension has saved with this project |

```lua
odist.tab("Count", function()
	local words = odist.project.words
	if not words then
		return { odist.text("Counting…") }
	end
	return { odist.text(`{words} words in {odist.project.title}`) }
end)
```

You cannot set `title` and `words`. You can only change `data`.

## Saving values

Put a value into `data` to save it. It is still there when the person opens the project again.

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

- `odist.chapter.data` belongs to one chapter. The person can undo changes to it.
- `odist.project.data` belongs to the whole project.
- You choose the names, such as `goal`. A name has letters, digits and hyphens, 60 at most.
- A value is a number, a text, `true` or `false`. Set it to `nil` to delete it.
- You cannot save a table. Use several names instead, such as `goal-1` and `goal-2`, written as `data["goal-1"]`.
- A text can have 10,000 bytes. There is room for 200 values in each chapter and 200 in the project.
- You can only save when the person does something: in a command, in `pressed` or in `changed`.
- If your function stops with an error, Odist saves nothing of what it changed.
- Other extensions cannot see your values.

A variable at the top of your code is not saved. It is lost when Odist closes.

## A larger example

This extension keeps a word goal for each chapter. It has a tab with a field and a progress bar, a text in the status bar and a command.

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

## Lua in Odist

Odist uses [Luau](https://luau.org), a variant of Lua. It has two additions that the examples use or that save typing: a text in backticks can contain values in braces, and `count += 1` adds to a variable.

| There | Not there |
|---|---|
| `string`, `table`, `math`, `utf8`, `coroutine` | `io`, `os`, `debug`, `package` |
| `pairs`, `ipairs`, `type`, `tostring`, `tonumber`, `select`, `unpack`, `next` | `require`, `loadstring`, `print` |
| `pcall`, `error`, `assert` | `getfenv`, `setfenv`, `newproxy`, `collectgarbage`, `gcinfo` |

All code of an extension is in one file, because there is no `require`.

## Finding mistakes

There is no `print`. To look at a value, show it in your tab with `odist.text(tostring(value))`.

When your code has an error, Odist stops only your extension. It shows the name of the extension, the reason and the line. Correct the code, pack it and install it again.

| Message | What to do |
|---|---|
| `commands, the tab and the status are named only at the start` | Move `odist.command`, `odist.tab` or `odist.status` out of the function it is in. |
| `this is possible only when a command, a button or a field is used` | You saved a value or called `odist.showTab()` while Odist was drawing. Move it into a command, `pressed` or `changed`. |
| `attempt to index nil with 'title'` | No chapter was open. Check `if odist.chapter then` first. |
| `only numbers, texts, true and false can be kept` | You tried to save a table or a function. |
| `no chapter is open` | You saved into the data of a chapter that is no longer open. |
| `a tab holds only what odist makes` | The list of your tab contains something that is not a part. Put texts into `odist.text(…)`. |
| `It took too long.` | One call took more than 200 milliseconds. |
| `It used too much memory.` | The extension used more than 32 MB. |

## Blocks

A block is a box with fields that people fill in, such as a stat block or a character sheet. You describe it in `extension.json`, without code. People then add it with **Insert → Block…**

This is a complete `extension.json` with one block:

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

An extension without code needs no packing. Save the file as `tavern.odist-extension` and install it.

**A block has:**

| Field | Meaning |
|---|---|
| `type` | The name of the block for Odist, in lowercase letters, digits and hyphens. Do not change it later. |
| `name` | The name that people see |
| `boxStyle` | The look: `note`, `tip`, `warning`, `sidebar` or `read-aloud` |
| `fields` | The list of its fields, from top to bottom |

**A field has:**

| Field | Meaning |
|---|---|
| `name` | The name of the field for Odist |
| `kind` | `text` for paragraphs, or `values` for a small table |
| `title` | A label above the field. You can leave it out. |
| `style` | For `text`: the paragraph style, such as `Heading 3`. You can leave it out. |
| `values` | For `values`: the titles of the columns |

An extension can have blocks and code. The code cannot read or change what is in a block.

## The extension file

These fields stand in every `extension.json`:

| Field | Meaning |
|---|---|
| `format` | Always `odist-extension` |
| `formatVersion` | `2` with code, `1` without code |
| `id` | Your name and the name of the extension, such as `anna.word-mark`, in lowercase letters, digits and hyphens. Do not change it later: saved values and blocks belong to it. |
| `name`, `version`, `author`, `licence` | Texts that people see. All four are needed. |
| `blocks` | The blocks, if there are any |
| `code` | The code. The script `pack.py` puts it there. |

To share an extension, give people the `.odist-extension` file. Everyone can read the code in it. `licence` says what they may do with it.

## Versions

| Odist | New |
|---|---|
| 0.7.0 | Code in Lua, with everything on this page (`formatVersion` 2) |
| 0.3.0 | Blocks (`formatVersion` 1) |
