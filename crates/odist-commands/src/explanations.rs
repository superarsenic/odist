use crate::command::Command;

pub const EXPLANATIONS: [(&str, &str); 72] = [
    (
        "view.ruler.toggle",
        "The bar above the page with its margins, indents and tab stops.",
    ),
    (
        "editor.tab",
        "Moves the text after it to the next tab stop.",
    ),
    (
        "app.extensions.review",
        "Comments beside the page, and tracked changes.",
    ),
    (
        "app.extensions.revisions",
        "Other wordings for parts of the text.",
    ),
    (
        "app.extensions.ttrpg",
        "Blocks for role-playing games, such as spells and traps.",
    ),
    (
        "app.extensions.tags",
        "Words such as #plot, to find parts of the text again.",
    ),
    (
        "editor.tag.list",
        "Every tag of the project, and the tags of the chapter.",
    ),
    (
        "editor.extensionBlock.list",
        "Every block for role-playing games in the chapter.",
    ),
    (
        "app.keyBindings",
        "Lists all commands with their keys, which can be changed.",
    ),
    (
        "app.keyBindings.file",
        "Opens the file which holds your changes to the keys.",
    ),
    (
        "app.preferences.export",
        "Saves preferences, colours and keys in a file.",
    ),
    (
        "app.preferences.import",
        "Replaces preferences, colours and keys by those of a file.",
    ),
    (
        "editor.revision.create",
        "Keeps the selected text and starts another wording of it.",
    ),
    (
        "editor.revision.list",
        "Every part of the chapter that has revisions.",
    ),
    (
        "editor.version.save",
        "Remembers which revision every part of the chapter shows.",
    ),
    (
        "editor.version.switch",
        "Shows the revisions that a saved version remembers.",
    ),
    (
        "editor.comment.list",
        "Every comment of the chapter, open or resolved.",
    ),
    (
        "editor.comment.resolve",
        "Opens it again if it is resolved.",
    ),
    (
        "editor.comment.revise",
        "Starts another wording of the words the comment is about.",
    ),
    (
        "editor.markdownShortcuts.toggle",
        "Signs such as # and ** become formatting while you type.",
    ),
    (
        "editor.pasteKeepsLook.toggle",
        "Pasted text looks as it did where it was copied.",
    ),
    (
        "editor.column.next",
        "Moves the cursor to the column on the right.",
    ),
    (
        "editor.column.previous",
        "Moves the cursor to the column on the left.",
    ),
    (
        "window.toggleMaximized",
        "Restores its size if it is maximized.",
    ),
    (
        "view.links.toggle",
        "The places in all chapters that link to this one.",
    ),
    (
        "view.pageSetup.toggle",
        "Page setup, text and table settings.",
    ),
    (
        "view.background.tinted",
        "The wallpaper gives bars and panels a tint of its colour.",
    ),
    (
        "view.background.translucent",
        "The desktop shows through bars and panels, blurred.",
    ),
    ("view.theme.system", "Dark or light, as the system is."),
    (
        "view.whitePages.toggle",
        "Turned off, pages stay white in dark mode, as they are printed.",
    ),
    ("view.pageless.toggle", "One long page without breaks."),
    (
        "view.facingPages.toggle",
        "Two pages side by side, as in an open book.",
    ),
    (
        "view.firstPageAlone.toggle",
        "With facing pages, the first page stands alone on the right.",
    ),
    (
        "view.footnotesOnPages.toggle",
        "Footnotes stand at the bottom of their page.",
    ),
    (
        "view.relativeLineNumbers.toggle",
        "In Vim mode, lines are counted from the cursor.",
    ),
    (
        "view.whichKey.toggle",
        "Shows which keys can follow in Vim mode.",
    ),
    (
        "view.vimDisplayLines.toggle",
        "In Vim mode, j and k go by lines on the screen.",
    ),
    (
        "editor.language.chapter",
        "The spelling of this chapter is checked in the language you choose.",
    ),
    (
        "editor.language.text",
        "Sets the language of the selected text, or of the paragraph.",
    ),
    (
        "editor.spelling.suggest",
        "Goes to the next unknown word and offers corrections.",
    ),
    (
        "editor.spelling.addToPersonal",
        "The word is known in all your projects on this computer.",
    ),
    (
        "editor.spelling.list",
        "Counts the unknown words of all chapters, to find them or add them.",
    ),
    (
        "editor.spelling.words",
        "Lists the words you added and removes the one you choose.",
    ),
    (
        "view.spelling.toggle",
        "Marks words that the dictionary does not know.",
    ),
    (
        "view.tableGuides.toggle",
        "Thin lines in tables without borders.",
    ),
    (
        "view.tableSettings.automatic",
        "Shows the table settings while the cursor is in a table.",
    ),
    (
        "view.panelFollowsCursor.toggle",
        "The settings panel shows the page that fits the cursor.",
    ),
    (
        "editor.style.update",
        "Changes the style to match the text at the cursor.",
    ),
    (
        "editor.paragraph.keepWithNext",
        "Both stay on the same page.",
    ),
    (
        "editor.paragraph.clear",
        "Removes the paragraph's own spacing and indents.",
    ),
    ("editor.columns.0", "As in the style or the page setup."),
    ("editor.callout.remove", "The text stays."),
    (
        "editor.footnote.follow",
        "Inside a footnote, goes back to the text.",
    ),
    (
        "editor.image.move",
        "Outside the text, it has a line of its own.",
    ),
    (
        "editor.list.continuation",
        "Belongs to the list item above.",
    ),
    ("editor.list.check", "Unticks it if it is ticked."),
    ("editor.table.insertSized", "Asks for its size."),
    ("editor.table.headerRow", "Shows it again on every page."),
    ("editor.table.divide", "Into rows and columns."),
    ("editor.table.sortAscending", "By the column at the cursor."),
    (
        "editor.table.sortDescending",
        "By the column at the cursor.",
    ),
    (
        "editor.table.sum",
        "Adds up the numbers above or to the left.",
    ),
    ("editor.table.splitTable", "Above the row at the cursor."),
    ("editor.table.joinTables", "With the table below."),
    (
        "workspace.print",
        "Opens the chapter as a PDF in the program for PDF files.",
    ),
    ("workspace.switchProject", "Finds a project or creates one."),
    (
        "workspace.openProjectFile",
        "Opens the project that a chapter or project file belongs to.",
    ),
    (
        "workspace.importProject",
        "Makes a chapter from each Word, LibreOffice, Markdown or JSON file.",
    ),
    (
        "workspace.importVault",
        "Makes a project from a vault and doesn't change the vault.",
    ),
    ("workspace.openSample", "Opens a new copy."),
    (
        "workspace.saveTemplate",
        "Keeps styles and page settings in a file, without the text.",
    ),
    (
        "workspace.applyTemplate",
        "Gives the project the styles and page settings of a file.",
    ),
];

impl Command {
    pub fn explanation(&self) -> Option<&'static str> {
        let mut known = EXPLANATIONS.iter();
        known
            .find(|(id, _)| *id == self.id)
            .map(|(_, words)| *words)
    }
}
