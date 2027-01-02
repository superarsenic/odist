# Changelog

## 0.8.25

**Fixed**
- The numbers and marks on the ruler were almost invisible in dark mode when "Dark pages" was off. The ruler now keeps the colours of the window.

## 0.8.24

**New**
- Tab stops. Click the ruler to add a stop, drag a stop to move it, and drag it off the ruler to remove it. Double-click a stop to change its type: left, centre, right or decimal. The settings panel has the same stops for the text and for its style, so you can also set them with the keyboard. Word and LibreOffice files keep the stops.

**Changed**
- Tab writes a tab in normal text. It goes to the next stop, or to the next half inch if there is no stop. In a list, Tab still changes the level, and in a table it goes to the next cell. With more than one paragraph selected, it indents them. "Tab character" in the menu Insert writes a tab everywhere.

## 0.8.23

**New**
- A ruler above the page shows the margins and the indents of the paragraph, in centimetres. Drag its small triangles to change the indents: the top one moves the first line, the bottom one moves the full paragraph, and the one on the right moves the right side. Drag the edge of the text on the ruler to change the left or right margin of all pages. The ruler shows the new value while you drag, and Esc stops without a change. Undo takes back an indent, but not a margin: drag the margin back, or set it in the settings panel. To hide the ruler, click "Ruler" in the menu View under "Bars", or in Preferences under Appearance.

## 0.8.22

**Removed**
- The tab "Minimap" in the left sidebar and its two commands are gone. The outline below the chapters shows the headings and goes to them. If you gave one of them your own keys, Odist says that there is no such command. Remove that line from your file with key bindings.

## 0.8.21

**New**
- "Transparency" sets how much of the desktop shows through the bars and panels when the window background is Translucent: Low, Medium, High or Highest. Low is the look as before. The setting is in Preferences under Appearance and in the menu View under Interface. With High and Highest, the names in the bars can be harder to read if the wallpaper is very bright in dark mode, or very dark in light mode.

## 0.8.20

**New**
- "Print…" in the menu File makes a PDF of the chapter and opens it in your program for PDF files. You print the pages there.

## 0.8.19

**New**
- "Move paragraph up" (Alt+Shift+Up) and "Move paragraph down" (Alt+Shift+Down) move the paragraph with the cursor, or all paragraphs that you selected. The commands are in the menu Edit under "Move".

**Changed**
- Alt+Shift+Up and Alt+Shift+Down move a section only when the cursor is in its heading. In other text they move the paragraph. "Move section up" and "Move section down" in the menu still work from everywhere in a section.

## 0.8.18

**Changed**
- The welcome screen has one button "Import…" instead of two. It opens a menu with the kinds of files, and with the Obsidian vault.

## 0.8.17

**Fixed**
- Programs that read the text of a PDF file, for example those for job applications, now find the sign of a list item before its text. They read a tab as a space.

## 0.8.16

**New**
- On Windows, the properties of the program file and the Task Manager show the name Odist. The properties also show the version.

## 0.8.15

**New**
- The command list (Ctrl+Shift+P) begins with the five commands that you used last from it.

## 0.8.14

**New**
- More keys in Vim mode: `zt`, `zz` and `zb` move the line of the cursor to the top, the middle and the bottom. `gx` opens the link at the cursor. `gv` selects the last selection again.

## 0.8.13

**New**
- "Back" (Alt+Left) goes to the place where you were before you followed a link, chose a heading or a search result, or opened a different chapter. "Forward" (Alt+Right) goes the other way. The buttons at the side of the mouse do the same. The commands are in the menu Edit under "Go to".
- In Vim mode, Ctrl+O and Ctrl+I now also go through the chapters.

**Changed**
- "Next column" and "Previous column" no longer have a shortcut. In Vim mode they stay on `gl` and `gh`.

## 0.8.12

**New**
- "Strong borders" makes the lines between the parts of the window easier to see, in every style. Before, only the style Blocky had them. The setting is in Preferences under Appearance and in the menu View under Interface.

## 0.8.11

**New**
- Tables have a menu of their own in the menu bar. The menu Help has the key bindings, the sample project and the website of Odist.
- The toolbar has buttons for "Find" and, with the extension Review, for "Add comment".
- Projects can be created, opened from a folder and imported from the menu File.
- New shortcuts: Ctrl+Alt+F for a footnote, Ctrl+O to open a project, Ctrl+Shift+S to export the chapter and F1 for all key bindings.

**Changed**
- Other shortcuts for frequent commands: Ctrl+Shift+F searches all chapters, F9 shows the chapters, Shift+F9 shows the settings panel, and Ctrl+Shift+M decreases the indent. Shortcuts that you chose yourself stay as they are.
- These commands no longer have a shortcut: Dark mode, Dark pages, Menu bar, Status bar, Line numbers, Relative line numbers, Key hints, Centre pages, Fit page width and Font. They are in the menus and in the command list, and you can give them a shortcut under "Key bindings…".
- The chapters are shown on the left when a wide window opens for the first time. Odist then remembers whether you closed them.
- Line numbers are off, except in Vim mode, until you turn them on.
- The menu of the right mouse button is shorter in tables. Its table commands are in submenus.

## 0.8.10

**New**
- Vim mode has keys for spelling. `]s` and `[s` go to the next and the previous unknown word, `z=` shows suggestions, and `zg` adds the word to your dictionary.

## 0.8.9

**New**
- Links between chapters are kept in Markdown exports. They lead to the exported files and their headings.
- Select "Write for Obsidian" in the export window to open the exported folder as an Obsidian vault. Links and tables of contents are then written as Obsidian links, and highlighted text stays highlighted, without its colour.

## 0.8.8

**New**
- "Import Obsidian vault…" makes a new project from the folder of an Obsidian vault. It is on the welcome screen and in the project menu. Each note becomes a chapter, and folders stay folders. Links between notes, embedded pictures, highlights, callouts and tags are kept. The vault itself is not changed.
- If something was left out, for example properties or comments, the new chapter "Import report" names it for each note.
- You can stop the import. No unfinished project stays behind.

**Fixed**
- A chapter that you open again right after you close it stays open. Before, it could close again.

## 0.8.7

**New**
- A tag can be nested, for example #world/city. A search for #world also finds #world/city and all other tags in #world. If you rename the tag "world", the tags in it change too.

**Changed**
- A word such as #and/or is now one tag. Before, only #and was the tag.

## 0.8.6

**New**
- Markdown signs become formatting while you type. "#" to "######" and a space make a heading. `**bold**`, `*italic*`, `~~struck through~~`, `==highlighted==`, `` `code` `` and `[text](address)` change when you type the last sign. One undo brings the signs back.
- "Tools" > "Markdown shortcuts" sets this to on or off. It also applies to lists, quotes and lines that you start with signs. It is on at first.

**Fixed**
- In Vim mode, `.` and macros start a list or a quote from typed signs, as the first time.

## 0.8.5

**New**
- Markdown files can contain the tags, so that Obsidian and similar programs find them. Select "Include the tags" in the export window. Tags of the chapter go into the properties at the start of the file. Tags of a paragraph or a heading are written at its end, and tags of a block in its last line.
- The import of Markdown files reads the tags from the properties and gives them to the chapter.

## 0.8.4

**New**
- Each project has a window of its own. If you open a second project, it opens in a new window, and the first one stays open. A project that is open already comes to the front.
- The language and words for spellcheck, the list of tags, the zoom and distraction-free mode belong to each window. Preferences apply to all windows at once.
- "Quit" closes all windows. The close button of a window closes only that window.

## 0.8.3

**New**
- The left sidebar has the tab "Links". It lists the places in all chapters that link to the open chapter or to one of its headings. Click a place to go to it. The command is "View" > "Links to this chapter".

## 0.8.2

**New**
- The left sidebar has tabs. "Chapters" shows the chapters with the outline below them, as before.
- The tab "Minimap" shows the chapter in small, with its headings. A band marks the part you see. Click or drag to go to a different part. The command is "View" > "Minimap". "Go to minimap" lets you use it with the keyboard: Up and Down go from heading to heading, Enter puts the cursor there.

## 0.8.1

**New**
- "Import files…" on the welcome screen makes a new project from Word, LibreOffice, Markdown or JSON files. Each file becomes a chapter. If you do not type a name for the project, it gets the name of the first file. The same command is in the project menu: "New project from files…".
- The sample project explains more functions: spelling and languages, tracked changes, headers and footers, search in all chapters, folders, and the import of Word files.

## 0.8.0

**New**
- A chapter can have its own language. Push "Chapter language" in "Tools" > "Language". The status bar shows the language of the chapter.
- A part of the text can have its own language. Select the text and push "Text language" in the same menu. If no text is selected, the full paragraph gets the language.
- "No language, not checked" is for text that no dictionary knows, for example an invented language.
- Word files and LibreOffice files contain the languages.

**Fixed**
- A picture that was pasted into a different chapter could sometimes be shown as missing until the chapter was opened again.
- The list of key bindings could remove the keys you were typing while Odist saved other settings.

## 0.7.14

**New**
- "Unknown words" in "Tools" > "Spelling" lists the unknown words of all chapters and how often each one occurs. Choose a word to find it in the text or to add it to a dictionary. After you add a word, the list opens again.
- Shortcuts such as Ctrl+Z are not checked. The sample project uses British English, so its own text has no wavy lines.

## 0.7.13

**New**
- Odist checks the spelling in ten more languages: Dutch, French, German, Italian, Polish, Portuguese, Romanian, Russian, Spanish and Ukrainian.
- German has dictionaries for Germany, Austria and Switzerland. Portuguese has dictionaries for Portugal and Brazil. Spanish has dictionaries for Spain, Mexico, Argentina and the United States. Other countries use the nearest one.

## 0.7.12

**New**
- A right click on a word with a wavy line shows corrections. A click on a correction replaces the word. Undo brings the old word back.
- "Spelling suggestions" (F7) goes to the next unknown word of the chapter and shows corrections for it.
- Words such as names can be added to the dictionary of the project or to your own dictionary. Your own dictionary is used in all projects on this computer.
- "Added words" in "Tools" > "Spelling" lists the words that you added. Choose a word there to remove it.

## 0.7.11

**New**
- Odist checks the spelling. Words that the dictionary does not know get a wavy line. Dictionaries for American, British, Canadian and Australian English come with Odist. More languages will follow.
- The language of the project decides which dictionary is used. A word is not marked while you type it. Code, web addresses, file paths, tags and text that is marked as deleted are not checked.
- "Check spelling" in "Preferences" > "Editing", and in "View" > "Marks and guides", turns the check off and on.

## 0.7.10

**New**
- Extension "Tags". It comes with Odist and is off at first. A tag is a word such as #plot in the text. Tags can also be given to a chapter, a heading, a block or a paragraph.
- While a tag is typed, Odist shows the tags that the project has. Tab takes the first one.
- The tab "Tags" in the settings panel lists all tags of the project. A click finds the places in all chapters. A tag can be renamed in all chapters at once.
- "Find in all chapters" finds the parts that have all the tags in the search field.
- Exports leave the tags out, unless they are wanted in the export window.

## 0.7.9

**New**
- Extension "TTRPG" for tabletop role-playing games. It comes with Odist and is off at first. It adds blocks for stat blocks, spells, magic items, characters, locations, factions and traps.
- The extension has a tab in the settings panel. The tab adds blocks to the text and lists the blocks of the chapter.

## 0.7.8

**New**
- Later versions of Odist will have chapters that are not text, such as maps. This version already names the type of such a chapter in the list of chapters. It does not open or change the file, and it leaves the chapter out of search and exports.

## 0.7.7

**New**
- Pages can have a header and a footer. Each has a left, a centre and a right place, which shows the title of the project, the title of the chapter or your own text. You find them in the Page tab of the project settings.
- Left pages can have a header and a footer of their own. The page number then stands on the outer side of both pages.
- The first page of a chapter has no header and footer, unless you turn them on for it.
- PDF, Word and LibreOffice files contain the headers and footers.

## 0.7.6

**New**
- A paragraph no longer leaves one line alone at the end or the start of a page or column. Page numbers can change a little because of this.
- Headings, titles and subtitles stay on the page of the text, table or box below them. To turn this off, choose "On any page" in the style of the heading.

## 0.7.5

**New**
- "Import chapters…" reads LibreOffice files (.odt), in the same way as Word files. Comments, replies and tracked changes come along with the names of their authors.

## 0.7.4

**New**
- Odist exports LibreOffice files (.odt). They contain the same parts as Word files: all selected chapters in one file, with styles, lists, tables, boxes, pictures, columns, links, footnotes, tables of contents, comments and tracked changes.

**Changed**
- Quotes in Word files that LibreOffice wrote are imported as quotes.

## 0.7.3

**New**
- "Import chapters…" reads Word files (.docx). Each file becomes one chapter with its headings, lists, tables, pictures, columns, links and notes. Comments and tracked changes come along with the names of their authors. Text in the usual font, size and spacing of the file takes the look of your project. Text that differs from it, for example a larger word, keeps the difference.
- Headers, footers and page numbers of a Word file are not imported.

## 0.7.2

**New**
- Odist exports Word files (.docx). All selected chapters go into one file, with their styles, lists, tables, boxes, pictures, columns, links, footnotes and tables of contents. Comments and tracked changes stay comments and tracked changes in Word. The preview in the export window shows the pages.

**Fixed**
- On Linux, the buttons at the right end of the toolbar no longer stand on top of each other in some widths of the window.

## 0.7.1

**Fixed**
- The line number of a merged cell no longer stands on top of the number of the row beside it. The number of the row is shown, or that of the merged cell while the cursor is in it.

## 0.7.0

**New**
- Facing pages. Two pages stand side by side, as in an open book. "First page on the right" puts the first page alone on the right, or lets the pages start in pairs. Both are under View, Pages, and a button in the bottom bar beside the zoom turns facing pages on and off. They only change the view, not the chapter or its exports.
- Odist has a logo. It stands at the left of the top bar in the colour of the text and on the welcome screen.
- The program itself has the icon in plain blue, on Windows, on a Mac and in the window lists of Linux with X11.
- Two colour schemes of our own: Steel Blue, whose light version is metallic grey, and Sapphire. "Metallic colours" gives the bars of any scheme except the high contrast ones a sheen of metal.
- Find in all chapters (Ctrl+Alt+Shift+F, in the menu Edit) searches the whole project. The matches stand under the names of their chapters with the words around them. Enter or a click goes to a match, and F3 continues in that chapter.
- Preferences has a page for key bindings. It lists all commands with their keys and finds them by name or by keys. Click a command to change its shortcut or its keys after the leader, to remove them or to reset them. Changed keys have the accent colour. The command "Key bindings…" opens the page, and "Key bindings file" still opens the text file.
- Brackets, quotes and formatting around text in Vim mode. ysiw) puts a word in brackets, cs)" changes them into quotes, ds" removes them, and S does it for a selection. q stands for “ ” and Q for ‘ ’. The signs *, /, _ and ~ stand for bold, italic, underline and strikethrough. d_, y_ and c_ take the whole line.
- Any command can become an operator in Vim mode. With "noremap gb <Op>editor.format.bold<CR>" in the mappings file, gbiw makes a word bold, and a dot repeats it.
- Your own mappings in Vim mode. Tools, "Vim mappings file" opens a text file that is read like a vimrc: nmap, vmap, imap, omap and map, the same with noremap, <leader> and mapleader. For example, "inoremap jj <Esc>" leaves insert mode. <Cmd>editor.format.bold<CR> runs a command of Odist. Mappings with <leader> appear in the key hints, and changes to the file work at once.
- Commands for many paragraphs in Vim mode. :g/word/d deletes every paragraph with a match and :v/word/d every one without, and any other command can stand in place of d. :%normal runs keys in every paragraph, for example `:%normal @a`. One u undoes all of it. :d, :y, :> and :< take a range too.
- Macros in Vim mode. q and a letter records what you do, q ends it, and @ with the letter repeats it, also many times, for example `20@a`. Searches and shortcuts are part of a macro. One u undoes the whole repetition. A macro is text in its register, so you can paste, change and copy it again.
- Templates. "Save look as template…" keeps all styles, block styles and the page settings of a project in a file, without its text. "Apply template…" gives that look to another project. Styles that only that project has stay, and its earlier look is kept in a file. Both are under File, Template.
- Odist also runs on Macs with an Intel processor and on Windows computers with an ARM processor, each with a file of its own.
- Extensions can contain code, written in Lua. They can add commands, a tab in the settings panel and a text in the status bar, and keep values with a chapter or the project. They cannot reach files, the network or other programs. Odist stops an extension that hangs and tells you its name.
- The sample project has a chapter with a table of contents of the whole project.

**Changed**
- Odist is now free software under the GNU GPL, version 3 or later, and its source is public at https://github.com/superarsenic/odist.
- Community extensions, which are all extensions installed from a file, are off until you enable them in Preferences under Extensions. Odist first warns that they may contain vulnerabilities or malicious code. If you already use one, for example the stat block, enable them once. What you wrote with it stays as it is.
- A click on the logo in the top bar opens a menu with About Odist, Update, Preferences, Key bindings, Extensions and Quit, which were under File and Tools before. "Check for updates…" is now called "Update Odist". The menu is there even when the other menus are hidden.
- The menus are shorter, above all View: entries that belong together are in submenus, such as Pages, Zoom, Split view and Interface under View, or Export and Chapter under File. Everything keeps its shortcut and its name in the command palette.
- An update is a small button in the title bar instead of a box over the text. It shows when Odist looks for a new version, offers it, shows how much is downloaded and then says "Restart to update". You go on writing meanwhile and restart when it suits you. The × puts it off or stops the download, and "Update Odist" brings a finished download back.

## 0.6.0

**New**
- Tracked changes, in the extension Review. "Track changes" (Ctrl+Alt+Shift+E) is turned on for each chapter and stays with it. Inserted text is then underlined and deleted text is struck through, in the colour of its author, with a line in the margin. New formatting of characters gets the line in the margin only. Paragraph styles, tables and new pictures change at once.
- Changes are accepted and rejected one by one, in the selected text or all together, in the menus under Edit and in the Comments tab, which lists them. "Show changes as accepted" shows the finished text until you press Escape, click or write.
- Exports contain the text with all changes accepted, and the export window says so.
- A table of contents can be put anywhere in a chapter, from the menu Insert. It lists the headings of the chapter or of the whole project and follows every change to them. Ctrl+click an entry to go to its heading, or press Alt+Enter to choose one.
- "New contents chapter" makes a chapter that lists the whole project: every chapter with its headings below it. "Chapter titles" in the Contents tab leaves the chapters out.
- The Contents tab of the settings panel sets what is listed and how many levels of headings. Each level has its own paragraph style, Contents 1 to Contents 6.
- In a PDF, a table of contents has page numbers after a dotted line, and each entry leads to its heading. "Page numbers" in the Contents tab leaves them out. Markdown gets a linked list and plain text a simple one.
- The page numbers of a table of contents are also on the screen when the text is shown on pages. For the whole project, they go on from chapter to chapter, as in a PDF of all chapters.
- Chapters and folders can be put in any order: drag them in the list of chapters, use "Move chapter up" and "Move chapter down", or press Shift+K and Shift+J in the list. The order is kept in the project and used by exports, tables of contents and "Next chapter". Files keep their names, and a chapter stays in its folder.
- The size of the interface is Small, Normal, Large, Very large or Largest, which is twice the normal size. Menus, toolbar, panels, windows and comments grow together, and pages keep their own zoom. A window that is too small for the chosen size shows a smaller one until it has room. It is at the top of Preferences under Appearance, and under View.
- The interface can be compact: rows, fields, bars and the gaps between them are lower, and the text keeps its size. It is in Preferences under Appearance, and under View.
- The interface can use any installed font: Preferences under Appearance, or "Interface font…" under View.
- The cursor can be a line, a block or an underline, thin, normal or thick, with or without blinking, and in the accent colour, the colour of the text or your own colour. An own colour is made lighter or darker where the page would hide it. This is in Preferences under Editing, and under View. In Vim Mode the shape still shows the mode.
- A recent project can be removed from the welcome screen: with the × in its row, or with Delete while the row is selected. Its files stay where they are, and the project is listed again when it is opened.
- Six more colour schemes, each light and dark: Oxocarbon, Naysayer, Vague, Catppuccin, Everforest and Kanagawa. Some of their colours are a little stronger than in the originals, so that all text is easy to read.
- Preferences, Appearance: the interface style is Standard, Blocky with square corners and stronger lines, or Round.
- The accent colour comes from the colour scheme or is one of eight others: blue, teal, green, yellow, orange, red, pink and purple. You can also mix your own. Odist makes it lighter or darker where it would be hard to read.
- Every list of colours has a colour picker, a field for the colour code and "Your colours". Save a colour there to have it for texts, highlights, tables, borders, boxes, styles and the accent, in every project. Press Delete on a saved colour, or "Remove", to take it out.
- The window background is Solid, Tinted by the wallpaper (Windows 11 22H2 or newer) or Translucent (Windows, Mac and Linux with Wayland). Bars and panels change, pages and menus stay solid.
- The toolbar can be hidden, under View or in Preferences.
- "Export preferences…" saves preferences, saved colours and your own keys in a file, and "Import preferences…" takes them over, on another computer for example. Your name and the list of recent projects are not in the file. An import keeps the earlier preferences in a file, and Odist says where it is.
- Two colour schemes with high contrast, High contrast and Warm contrast, each light and dark. All words and lines in them are easy to see, and the window stays solid.
- All of these are also commands of their own in the command palette.

**Changed**
- Review is also offered for a chapter with tracked changes, not only for one with comments.
- Preferences show the colour scheme with a small picture. A click opens the pictures of all schemes.
- Odist always draws its own title bar where the desktop allows it. The preference "System title bar" is gone.
- Bars, pages and the space around them are easier to tell apart in the dark themes.
- The pictures in the sample project are colour gradients that Odist draws itself, instead of a lighthouse. The table there and the preview in the styles window have other words, too.

**Fixed**
- A problem that comes up while Preferences are open is told at once, not only after they are closed.
- The export window always shows how many pages the chapter has. The number could be missing until the mouse moved.
- The lists of fonts, sizes, styles and colours open by command in distraction-free mode, where nothing appeared before.
- Fields with numbers are as high as lists, and the tabs of the styles window have room around their words.

## 0.5.0

**New**
- Undo and redo still work after a chapter was closed and opened again, for its last 50 steps.
- Comments, in the new extension Review, which is turned on in Preferences under Extensions. Select some words and press Ctrl+Alt+N, or choose "Add comment" in the menus. Comments stand beside the page at the height of their words, with their author and time, and can be answered, changed, resolved, opened again and deleted. In a narrow window a comment opens when the cursor is in its words. Ctrl+Alt+Page Down and Page Up go from one comment to the next. Your name comes from Preferences under Author.
- A chapter with comments says so while Review is off, with a button that turns it on.
- Every block is a command of its own in the command palette: type "stat block" to insert one. Your own block styles are there too, and all of them can get keys in the key bindings file.
- The toolbar has a button for blocks beside the one for boxes. It opens the list of blocks, and is shown while there are blocks to choose from. The list also has "Remove block".
- The settings panel has more tabs. Image and Box appear while the cursor is on an image or in a box: size, alignment and description of the image, and style, colour and label of the box, which were in the Text tab before.
- The tabs Comments and Revisions list every comment of the chapter, also the resolved ones, and every part with revisions. A click goes to the words. They are there while their extension is on, and stay open while the cursor moves. While the tab Comments is open, comments are written, answered and resolved in it, and no longer stand beside the page.
- Versions of a chapter: "Save version…" remembers which revision every part shows, and a click on a version in the tab Revisions, or "Switch version…", shows them all again. This way one chapter can hold two endings, or a text for players and one for the game master.
- A comment can start another wording of its words: "New revision" at the comment, or "New revision from comment" in the menus, while Review and Revisions are both on. The comment stays with every wording until it is resolved or deleted.
- The words of a comment are highlighted more strongly while the mouse rests on its card or on its entry in the Comments tab. This also shows which words a resolved comment is about.
- The sample project has a chapter about the included extensions: what they are, how to turn them on, and what Review, Revisions and Vim Mode do. An example in it has a version for players and one for the game master.
- "Open project file…" opens a project by any of its files, so the file window shows which folder is a project. "Open project…" on the welcome screen does the same.
- The sample project is written in Simplified Technical English, with short sentences and simple words, and its headings say what each part is about.
- In Vim mode, copied text lights up for a moment, so you can see what `y` took.
- "Duplicate chapter" makes a full copy of a chapter beside it.
- A first draft of the extension Revisions, turned on in Preferences under Extensions. Select a paragraph or a few words and press + to keep the old text and write another version. Marks beside the page show which parts have revisions. The part at the cursor is highlighted, and so is the one whose mark or entry in the list the mouse rests on. A click on a mark opens a window where revisions are named, previewed, compared, shown on the page and deleted.

**Changed**
- Commands have short names, such as "Dark mode" instead of "Switch between dark and light theme". Where a name leaves something open, an explanation appears when the mouse rests on it. The command palette says whether a switch is on or off.
- "White pages" is now called "Dark pages" and works the other way round: on means dark pages. Your pages keep their colour.
- Chapter files stay small: they no longer keep every change ever made, only the last ones. A file that has grown shrinks when it is next changed and closed.
- Updates no longer open a window over the text. A small box in the lower left corner says "New version found" and has the button "Update and restart". It stays until it is answered and shows the download, and you can go on writing meanwhile. "Check for updates…" uses the same box; choosing it again moves the keyboard into the box.

**Fixed**
- The field for the text size in the toolbar no longer sticks out of its box when it is clicked.
- The list beside the Vim button goes away together with the button when Vim Mode is off. Line numbers and paragraph bars are in the View menu.

## 0.3.0

**New**
- Preferences has a page for extensions, also reached with the command "Extensions…". Vim Mode is the first one.
- Extensions can be installed from a file, switched on and off, and removed on that page.
- Extensions can bring blocks with named fields. The first one is a stat block with name, type, armour, health, speed, ability scores, traits and actions. “Block…” in the Insert menu puts it into the chapter, and exports show it as a box with its labels. Tab goes from value to value and on to the next field. The block stays as it is when the extension is removed.
- You can make your own block styles, with “Edit block styles” in the Insert menu: name a block, choose its box style, and add, rename, reorder and remove its fields. “New” starts from a copy of the chosen block, so the stat block can serve as an example. They are kept with the project.
- “Block…” inside a block gives it another style. Fields with the same name keep their text, and text that has no place in the new style moves to the end of the block.
- The welcome screen offers Vim mode.

**Changed**
- The Vim button is there only while the extension Vim Mode is on. It turns the mode on and off, and the list beside it holds all settings of the mode, now also how j and k move. The shortcut for Vim mode works always and turns the extension on when needed.

**Fixed**
- On Linux, a good update could in rare cases be taken for a broken one and undone, when the new program was still being let go by the system.

## 0.2.0

The first version that updates itself. It is a test version: the file format may still change.

**New**
- The program is called Odist now. It was Sanat before.
- "Check for updates…" downloads a new version, saves everything, and starts it with the same chapter open. If the new version doesn't start, the former one comes back.
- Odist can look for updates by itself when it starts. This is a preference and is off at first.

**Changed**
- Documents end in `.odist`. Files from before, ending in `.sana` or `.scribe`, are no longer opened.
- Preferences start afresh, because they are kept in a folder with the new name.
- On a Mac, the sample project names the keys of a Mac.
- On Linux, Odist runs on older distributions too, such as Debian 12 and Ubuntu 24.04.

**Fixed**
- A chapter opened through a linked folder is found again while its cloud folder is missing.

## 0.1.0

The first builds for trying out, handed over by hand.
