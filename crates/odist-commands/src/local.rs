use crate::command::{Category, Command, Condition};
use crate::press::KeyPress;
use crate::system::System;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Window,
    Text,
    BorderEdges,
    BorderLine,
    FindBar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalCommand {
    pub place: Place,
    pub command: Command,
}

macro_rules! local_commands {
    ($($place:ident, $category:ident, $needs:ident {
        $($id:literal, $title:literal, [$($shortcut:literal),*];)*
    })*) => {
        &[$($(LocalCommand {
            place: Place::$place,
            command: Command {
                id: $id,
                title: $title,
                category: Category::$category,
                needs: Condition::$needs,
                shortcuts: &[$($shortcut),*],
                leader: "",
            },
        },)*)*]
    };
}

pub const LOCAL_COMMANDS: &[LocalCommand] = local_commands! {
    Window, Document, HasChapter {
        "document.saveCopy", "Save a copy…", [];
    }
    Window, View, Always {
        "view.menuBar.focus", "Open the menus", ["F10"];
        "view.moreTools.toggle", "Show the other tools", [];
    }
    Window, Format, HasChapter {
        "editor.style.choose", "Choose a paragraph style…", [];
        "editor.format.color.choose", "Choose a text colour…", [];
        "editor.format.highlight.choose", "Choose a highlight…", [];
    }
    FindBar, Edit, HasChapter {
        "editor.find.matchCase", "Match case", ["Alt+C"];
        "editor.find.wholeWord", "Match whole words", ["Alt+W"];
        "editor.find.expression", "Regular expression", ["Alt+R"];
        "editor.find.replaceMatch", "Replace this match and go to the next", [];
        "editor.find.replaceAll", "Replace every match in the chapter", ["Alt+A"];
        "editor.find.close", "Close the find bar", ["Esc"];
    }
    Text, Navigation, HasChapter {
        "editor.move.left", "Move left", ["Left"];
        "editor.move.right", "Move right", ["Right"];
        "editor.move.word.left", "Move a word left", ["Ctrl+Left"];
        "editor.move.word.right", "Move a word right", ["Ctrl+Right"];
        "editor.move.up", "Move up", ["Up"];
        "editor.move.down", "Move down", ["Down"];
        "editor.move.paragraph.up", "Move a paragraph up", ["Ctrl+Up"];
        "editor.move.paragraph.down", "Move a paragraph down", ["Ctrl+Down"];
        "editor.move.page.up", "Move a page up", ["PgUp"];
        "editor.move.page.down", "Move a page down", ["PgDown"];
        "editor.move.line.start", "Move to the start of the line", ["Home"];
        "editor.move.line.end", "Move to the end of the line", ["End"];
        "editor.move.document.start", "Move to the start of the document", ["Ctrl+Home"];
        "editor.move.document.end", "Move to the end of the document", ["Ctrl+End"];
        "editor.select.left", "Select left", ["Shift+Left"];
        "editor.select.right", "Select right", ["Shift+Right"];
        "editor.select.word.left", "Select a word left", ["Ctrl+Shift+Left"];
        "editor.select.word.right", "Select a word right", ["Ctrl+Shift+Right"];
        "editor.select.up", "Select up", ["Shift+Up"];
        "editor.select.down", "Select down", ["Shift+Down"];
        "editor.select.paragraph.up", "Select a paragraph up", ["Ctrl+Shift+Up"];
        "editor.select.paragraph.down", "Select a paragraph down", ["Ctrl+Shift+Down"];
        "editor.select.page.up", "Select a page up", ["Shift+PgUp"];
        "editor.select.page.down", "Select a page down", ["Shift+PgDown"];
        "editor.select.line.start", "Select to the start of the line", ["Shift+Home"];
        "editor.select.line.end", "Select to the end of the line", ["Shift+End"];
        "editor.select.document.start", "Select to the start of the document", ["Ctrl+Shift+Home"];
        "editor.select.document.end", "Select to the end of the document", ["Ctrl+Shift+End"];
    }
    Text, Edit, CanType {
        "editor.break.paragraph", "New paragraph", ["Enter"];
        "editor.delete.backward", "Delete backward", ["Backspace", "Shift+Backspace"];
        "editor.delete.forward", "Delete forward", ["Del"];
        "editor.delete.word.backward", "Delete a word backward", ["Ctrl+Backspace"];
        "editor.delete.word.forward", "Delete a word forward", ["Ctrl+Del"];
    }
    Text, Edit, OnOfferedTag {
        "editor.tag.take", "Insert the offered tag", ["Tab"];
    }
    Text, Table, InTable {
        "editor.table.nextCell", "Go to the next cell", ["Tab"];
        "editor.table.previousCell", "Go to the previous cell", ["Shift+Tab"];
    }
    Text, List, CanTypeInList {
        "editor.list.tab", "Move the list item one level in", ["Tab"];
        "editor.list.backTab", "Move the list item one level out", ["Shift+Tab"];
    }
    Text, Edit, CanType {
        "editor.tab.type", "Insert a tab", ["Tab"];
    }
    BorderEdges, Table, InTable {
        "editor.table.borders.edges.all", "Border edges: All borders", ["A"];
        "editor.table.borders.edges.outside", "Border edges: Outside", ["O"];
        "editor.table.borders.edges.inside", "Border edges: Inside", ["I"];
        "editor.table.borders.edges.top", "Border edges: Top", ["T"];
        "editor.table.borders.edges.bottom", "Border edges: Bottom", ["B"];
        "editor.table.borders.edges.left", "Border edges: Left", ["L"];
        "editor.table.borders.edges.right", "Border edges: Right", ["R"];
        "editor.table.borders.edges.horizontal", "Border edges: Inside horizontal", ["H"];
        "editor.table.borders.edges.vertical", "Border edges: Inside vertical", ["V"];
        "editor.table.borders.edges.none", "Remove all border lines", ["N"];
        "editor.table.borders.edges.all.add", "Border edges: add or remove All borders", ["Shift+A"];
        "editor.table.borders.edges.outside.add", "Border edges: add or remove Outside", ["Shift+O"];
        "editor.table.borders.edges.inside.add", "Border edges: add or remove Inside", ["Shift+I"];
        "editor.table.borders.edges.top.add", "Border edges: add or remove Top", ["Shift+T"];
        "editor.table.borders.edges.bottom.add", "Border edges: add or remove Bottom", ["Shift+B"];
        "editor.table.borders.edges.left.add", "Border edges: add or remove Left", ["Shift+L"];
        "editor.table.borders.edges.right.add", "Border edges: add or remove Right", ["Shift+R"];
        "editor.table.borders.edges.horizontal.add", "Border edges: add or remove Inside horizontal", ["Shift+H"];
        "editor.table.borders.edges.vertical.add", "Border edges: add or remove Inside vertical", ["Shift+V"];
        "editor.table.borders.line.none", "Border line: No line", ["Del", "Backspace"];
    }
    BorderLine, Table, InTable {
        "editor.table.borders.line.solid", "Border line: Solid", [];
        "editor.table.borders.line.dashed", "Border line: Dashed", [];
        "editor.table.borders.line.dotted", "Border line: Dotted", [];
        "editor.table.borders.line.double", "Border line: Double", [];
        "editor.table.borders.thicker", "Thicker border lines", [];
        "editor.table.borders.thinner", "Thinner border lines", [];
        "editor.table.borders.color.automatic", "Border colour: Automatic", [];
        "editor.table.borders.color.black", "Border colour: Black", [];
        "editor.table.borders.color.grey", "Border colour: Grey", [];
        "editor.table.borders.color.red", "Border colour: Red", [];
        "editor.table.borders.color.orange", "Border colour: Orange", [];
        "editor.table.borders.color.gold", "Border colour: Gold", [];
        "editor.table.borders.color.green", "Border colour: Green", [];
        "editor.table.borders.color.blue", "Border colour: Blue", [];
        "editor.table.borders.color.purple", "Border colour: Purple", [];
        "editor.table.borders.color.white", "Border colour: White", [];
    }
};

impl LocalCommand {
    pub fn in_place(place: Place) -> impl Iterator<Item = &'static Command> {
        LOCAL_COMMANDS
            .iter()
            .filter(move |local| local.place == place)
            .map(|local| &local.command)
    }

    pub fn find(id: &str) -> Option<&'static Command> {
        LOCAL_COMMANDS
            .iter()
            .map(|local| &local.command)
            .find(|command| command.id == id)
    }

    pub fn pressed(place: Place, press: &KeyPress) -> impl Iterator<Item = &'static Command> {
        let strokes = press.strokes();
        Self::in_place(place).filter(move |command| {
            let mut shortcuts = command.default_shortcuts_on(System::CURRENT).into_iter();
            shortcuts.any(|shortcut| match shortcut.strokes() {
                [only] => strokes.contains(only),
                _ => false,
            })
        })
    }
}
