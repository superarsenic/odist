use super::box_choices::name_of_box;
use super::toolbar::name_of_style;
use crate::files::Project;
use scribe_core::style::{BoxChanges, BoxStyleRef, ParagraphChanges, Styles};
use scribe_core::{Id, StyleRef};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleTab {
    Paragraph,
    Box,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleKey {
    Paragraph(StyleRef),
    Box(BoxStyleRef),
}

impl StyleTab {
    pub const ALL: [Self; 2] = [Self::Paragraph, Self::Box];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Paragraph => "Paragraph",
            Self::Box => "Box",
        }
    }

    pub const fn hint(self) -> &'static str {
        match self {
            Self::Paragraph => "Styles for whole paragraphs",
            Self::Box => "Styles for boxes such as notes and sidebars",
        }
    }

    pub const fn name_of_list(self) -> &'static str {
        match self {
            Self::Paragraph => "Paragraph styles",
            Self::Box => "Box styles",
        }
    }

    pub const fn usual(self) -> StyleKey {
        match self {
            Self::Paragraph => StyleKey::Paragraph(StyleRef::Body),
            Self::Box => StyleKey::Box(BoxStyleRef::Note),
        }
    }

    pub const fn own(self, id: Id) -> StyleKey {
        match self {
            Self::Paragraph => StyleKey::Paragraph(StyleRef::Custom(id)),
            Self::Box => StyleKey::Box(BoxStyleRef::Custom(id)),
        }
    }

    pub fn keys(self, styles: &Styles) -> Vec<StyleKey> {
        match self {
            Self::Paragraph => styles.paragraphs.keys().map(StyleKey::Paragraph).collect(),
            Self::Box => styles.boxes.keys().map(StyleKey::Box).collect(),
        }
    }

    pub fn removed(self, styles: &Styles) -> Vec<StyleKey> {
        match self {
            Self::Paragraph => {
                let removed = styles.paragraphs.removed_built_ins();
                removed.map(StyleKey::Paragraph).collect()
            }
            Self::Box => {
                let removed = styles.boxes.removed_built_ins();
                removed.map(StyleKey::Box).collect()
            }
        }
    }
}

impl StyleKey {
    pub const fn tab(self) -> StyleTab {
        match self {
            Self::Paragraph(_) => StyleTab::Paragraph,
            Self::Box(_) => StyleTab::Box,
        }
    }

    pub const fn is_own(self) -> bool {
        matches!(
            self,
            Self::Paragraph(StyleRef::Custom(_)) | Self::Box(BoxStyleRef::Custom(_))
        )
    }

    pub fn is_in(self, styles: &Styles) -> bool {
        match self {
            Self::Paragraph(key) => styles.paragraphs.contains(key),
            Self::Box(key) => styles.boxes.contains(key),
        }
    }

    pub fn title(self, project: &Project) -> String {
        match self {
            Self::Paragraph(key) => name_of_style(project, key),
            Self::Box(key) => name_of_box(project, key),
        }
    }

    pub fn name(self, styles: &Styles) -> String {
        let name = match self {
            Self::Paragraph(key) => styles.paragraphs.name(key),
            Self::Box(key) => styles.boxes.name(key),
        };
        name.unwrap_or_default()
    }

    pub fn base(self, styles: &Styles) -> Option<Self> {
        match self {
            Self::Paragraph(key) => styles.paragraphs.based_on(key).map(Self::Paragraph),
            Self::Box(key) => styles.boxes.based_on(key).map(Self::Box),
        }
    }

    pub fn can_base_on(self, styles: &Styles, base: Self) -> bool {
        match (self, base) {
            (Self::Paragraph(key), Self::Paragraph(base)) => {
                styles.paragraphs.can_base_on(key, Some(base))
            }
            (Self::Box(key), Self::Box(base)) => styles.boxes.can_base_on(key, Some(base)),
            _ => false,
        }
    }

    pub fn set_base(self, styles: &mut Styles, base: Self) -> bool {
        match (self, base) {
            (Self::Paragraph(key), Self::Paragraph(base)) => {
                styles.paragraphs.set_based_on(key, Some(base))
            }
            (Self::Box(key), Self::Box(base)) => styles.boxes.set_based_on(key, Some(base)),
            _ => false,
        }
    }

    pub fn is_changed(self, styles: &Styles) -> bool {
        match self {
            Self::Paragraph(key) => {
                let changes = styles.paragraphs.changes(key);
                changes.is_some_and(|changes| !changes.is_empty())
            }
            Self::Box(key) => {
                let changes = styles.boxes.changes(key);
                changes.is_some_and(|changes| !changes.is_empty())
            }
        }
    }

    pub fn revert(self, styles: &mut Styles) -> bool {
        match self {
            Self::Paragraph(key) => {
                let usual = ParagraphChanges::default();
                styles.paragraphs.set_changes(key, usual)
            }
            Self::Box(key) => styles.boxes.set_changes(key, BoxChanges::default()),
        }
    }

    pub fn rename(self, styles: &mut Styles, name: &str) -> bool {
        match self {
            Self::Paragraph(key) => styles.paragraphs.rename(key, name),
            Self::Box(key) => styles.boxes.rename(key, name),
        }
    }

    pub fn add(self, styles: &mut Styles, name: &str, base: Self) -> bool {
        match (self, base) {
            (Self::Paragraph(key), Self::Paragraph(base)) => {
                styles.paragraphs.add(key, name, Some(base))
            }
            (Self::Box(key), Self::Box(base)) => styles.boxes.add(key, name, Some(base)),
            _ => false,
        }
    }

    pub fn remove(self, styles: &mut Styles) -> bool {
        match self {
            Self::Paragraph(key) => styles.paragraphs.remove(key),
            Self::Box(key) => styles.boxes.remove(key),
        }
    }

    pub fn restore(self, styles: &mut Styles) -> bool {
        match self {
            Self::Paragraph(key) => styles.paragraphs.restore(key),
            Self::Box(key) => styles.boxes.restore(key),
        }
    }
}
