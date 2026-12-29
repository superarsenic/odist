use crate::command::Condition;
use crate::menu::{Menu, Shown};
use crate::menus::EDITOR_OPTIONS;

pub const NARROWEST_PICKER: f32 = 84.0;
pub const COMFORTABLE_PICKER: f32 = 110.0;
const SQUEEZES_PICKERS: u8 = 1;
const MAY_LEAVE_THE_CENTRE: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Separator,
    Button(ToolButton),
    Options {
        hint: &'static str,
        menu: Menu,
        shown: Shown,
    },
    Filled {
        contents: Contents,
        command: &'static str,
    },
    Colors(ColorTool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolButton {
    pub command: &'static str,
    pub face: Face,
    pub is_switch: bool,
    pub shown: Option<Shown>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Icon(&'static str),
    IconBySwitch {
        on: &'static str,
        off: &'static str,
    },
    Letters {
        text: &'static str,
        bold: bool,
        italic: bool,
    },
    Word(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contents {
    ParagraphStyles,
    Fonts,
    TextSizes,
    TextColors,
    Highlights,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorTool {
    pub letter: &'static str,
    pub title: &'static str,
    pub no_color: &'static str,
    pub contents: Contents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolGroup {
    pub name: &'static str,
    pub rank: u8,
    pub tools: &'static [Tool],
}

const fn button(command: &'static str, icon: &'static str) -> Tool {
    Tool::Button(ToolButton {
        command,
        face: Face::Icon(icon),
        is_switch: false,
        shown: None,
    })
}

const fn switch(command: &'static str, face: Face) -> Tool {
    Tool::Button(ToolButton {
        command,
        face,
        is_switch: true,
        shown: None,
    })
}

const fn letters(text: &'static str) -> Face {
    Face::Letters {
        text,
        bold: false,
        italic: false,
    }
}

const fn filled(contents: Contents, command: &'static str) -> Tool {
    Tool::Filled { contents, command }
}

pub const LEFT_TOOLS: &[Tool] = &[switch("view.sidebar.toggle", Face::Icon("sidebar"))];

pub const FIXED_TOOLS: &[Tool] = &[
    button("editor.undo", "undo"),
    button("editor.redo", "redo"),
    Tool::Separator,
    Tool::Button(ToolButton {
        command: "editor.vim.toggle",
        face: Face::Word("Vim"),
        is_switch: true,
        shown: Some(Shown::When(Condition::HasVim)),
    }),
    Tool::Options {
        hint: "Editor options",
        menu: EDITOR_OPTIONS,
        shown: Shown::When(Condition::HasVim),
    },
    Tool::Separator,
    filled(Contents::ParagraphStyles, "editor.styles.edit"),
    filled(Contents::Fonts, "editor.format.font"),
    filled(Contents::TextSizes, "editor.format.size"),
];

pub const RIGHT_TOOLS: &[Tool] = &[
    Tool::Button(ToolButton {
        command: "editor.comment.add",
        face: Face::Icon("comment"),
        is_switch: false,
        shown: Some(Shown::When(Condition::HasReview)),
    }),
    button("editor.find", "search"),
    switch("view.pageSetup.toggle", Face::Icon("sliders")),
    Tool::Button(ToolButton {
        command: "view.theme.toggle",
        face: Face::IconBySwitch {
            on: "sun",
            off: "moon",
        },
        is_switch: false,
        shown: None,
    }),
];

pub const TOOL_GROUPS: &[ToolGroup] = &[
    ToolGroup {
        name: "textTools",
        rank: 1,
        tools: &[
            switch(
                "editor.format.bold",
                Face::Letters {
                    text: "B",
                    bold: true,
                    italic: false,
                },
            ),
            switch(
                "editor.format.italic",
                Face::Letters {
                    text: "I",
                    bold: false,
                    italic: true,
                },
            ),
            switch("editor.format.underline", Face::Icon("underline")),
        ],
    },
    ToolGroup {
        name: "moreTextTools",
        rank: 6,
        tools: &[
            switch("editor.format.strikethrough", Face::Icon("strikethrough")),
            switch("editor.format.superscript", letters("x²")),
            switch("editor.format.subscript", letters("x₂")),
            switch("editor.format.allCaps", letters("AA")),
            switch("editor.format.smallCaps", letters("Aᴀ")),
            button("editor.format.clear", "clearFormat"),
        ],
    },
    ToolGroup {
        name: "inkTools",
        rank: 3,
        tools: &[
            Tool::Colors(ColorTool {
                letter: "A",
                title: "Text colour",
                no_color: "Automatic",
                contents: Contents::TextColors,
            }),
            Tool::Colors(ColorTool {
                letter: "H",
                title: "Highlight",
                no_color: "No highlight",
                contents: Contents::Highlights,
            }),
        ],
    },
    ToolGroup {
        name: "alignTools",
        rank: 2,
        tools: &[
            switch("editor.align.start", Face::Icon("alignStart")),
            switch("editor.align.center", Face::Icon("alignCenter")),
            switch("editor.align.end", Face::Icon("alignEnd")),
            switch("editor.align.justify", Face::Icon("alignJustify")),
        ],
    },
    ToolGroup {
        name: "listTools",
        rank: 4,
        tools: &[
            switch("editor.list.bullet", Face::Icon("listBullet")),
            switch("editor.list.number", Face::Icon("listNumber")),
            switch("editor.list.task", Face::Icon("listTask")),
            button("editor.list.outdent", "outdent"),
            button("editor.list.indent", "indent"),
        ],
    },
    ToolGroup {
        name: "insertTools",
        rank: 5,
        tools: &[
            switch("editor.style.apply.quote", Face::Icon("quote")),
            switch("editor.callout.choose", Face::Icon("note")),
            Tool::Button(ToolButton {
                command: "editor.extensionBlock.insert",
                face: Face::Icon("block"),
                is_switch: true,
                shown: Some(Shown::When(Condition::HasExtensionBlocks)),
            }),
            button("editor.table.insertSized", "table"),
            button("editor.image.insert", "image"),
            button("editor.break.page", "pageBreak"),
        ],
    },
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolbarRoom {
    pub between_sides: f32,
    pub centred: f32,
    pub fixed_without_pickers: f32,
    pub arrow: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolbarRows {
    pub first: Vec<&'static ToolGroup>,
    pub second: Vec<&'static ToolGroup>,
}

impl ToolbarRoom {
    pub fn rows(&self, width_of: impl Fn(&ToolGroup) -> f32) -> ToolbarRows {
        let all: f32 = TOOL_GROUPS.iter().map(&width_of).sum();
        if self.fixed_without_pickers + 2.0 * COMFORTABLE_PICKER + all <= self.centred {
            return ToolbarRows {
                first: TOOL_GROUPS.iter().collect(),
                second: Vec::new(),
            };
        }
        let last_rank = self.last_rank_that_fits(&width_of);
        let (first, second) = TOOL_GROUPS
            .iter()
            .partition(|group| group.rank <= last_rank);
        ToolbarRows { first, second }
    }

    fn last_rank_that_fits(&self, width_of: &impl Fn(&ToolGroup) -> f32) -> u8 {
        let mut by_rank: Vec<_> = TOOL_GROUPS.iter().collect();
        by_rank.sort_by_key(|group| group.rank);
        let mut taken = self.fixed_without_pickers + self.arrow;
        let mut last_rank = 0;
        for group in by_rank {
            taken += width_of(group);
            let picker = if group.rank <= SQUEEZES_PICKERS {
                NARROWEST_PICKER
            } else {
                COMFORTABLE_PICKER
            };
            let room = if group.rank <= MAY_LEAVE_THE_CENTRE {
                self.between_sides
            } else {
                self.centred
            };
            if taken + 2.0 * picker > room {
                break;
            }
            last_rank = group.rank;
        }
        last_rank
    }
}
