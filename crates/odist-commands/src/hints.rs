use crate::command::Command;

pub const GROUPS_SECTION: &str = "Groups";
const PROJECT_SECTION: &str = "Project";
const SECTIONS_FIRST: [&str; 12] = [
    GROUPS_SECTION,
    "Navigation",
    "Chapters",
    "Projects",
    "Style",
    "Format",
    "Paragraph",
    "Edit",
    "Document",
    "Editor",
    "View",
    "Application",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    pub keys: String,
    pub label: String,
    pub section: &'static str,
    pub group: bool,
    pub command: Option<String>,
}

impl Hint {
    pub fn for_command(keys: String, id: &str) -> Self {
        let known = Command::find(id);
        Self {
            keys,
            label: known.map_or(id, |command| command.title).to_owned(),
            section: known.map_or(PROJECT_SECTION, |command| command.category.title()),
            group: false,
            command: Some(id.to_owned()),
        }
    }

    pub fn for_group(keys: String, label: &str) -> Self {
        Self {
            keys,
            label: label.to_owned(),
            section: GROUPS_SECTION,
            group: true,
            command: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HintSection {
    pub title: &'static str,
    pub hints: Vec<Hint>,
}

pub fn in_sections(hints: Vec<Hint>) -> Vec<HintSection> {
    let mut sections: Vec<HintSection> = Vec::new();
    for hint in hints {
        match sections
            .iter_mut()
            .find(|section| section.title == hint.section)
        {
            Some(section) => section.hints.push(hint),
            None => sections.push(HintSection {
                title: hint.section,
                hints: vec![hint],
            }),
        }
    }
    sections.sort_by_key(|section| {
        SECTIONS_FIRST
            .iter()
            .position(|title| *title == section.title)
            .unwrap_or(SECTIONS_FIRST.len())
    });
    sections
}
