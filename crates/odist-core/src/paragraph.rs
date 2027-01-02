use crate::Node;
use serde_json::{Map, Value};

pub const MAX_TEXT_COLUMNS: u8 = 3;
pub const LIST_LEVEL_COUNT: u8 = 9;

pub mod attribute {
    pub const ALIGNMENT: &str = "alignment";
    pub const CONTENTS_LEVELS: &str = "contentsLevels";
    pub const CONTENTS_OF_PROJECT: &str = "contentsOfProject";
    pub const CONTENTS_PAGE_NUMBERS: &str = "contentsPageNumbers";
    pub const CONTENTS_CHAPTER_TITLES: &str = "contentsChapterTitles";
    pub const COLUMNS: &str = "columns";
    pub const LIST: &str = "list";
    pub const BREAK: &str = "break";
    pub const SPACE_BEFORE: &str = "spaceBefore";
    pub const SPACE_AFTER: &str = "spaceAfter";
    pub const INDENT_START: &str = "indentStart";
    pub const INDENT_END: &str = "indentEnd";
    pub const FIRST_LINE_INDENT: &str = "firstLineIndent";
    pub const LINE_SPACING: &str = "lineSpacing";
    pub const LINE_SPACING_MODE: &str = "lineSpacingMode";
    pub const TAB_STOPS: &str = "tabStops";
    pub const KEEP_WITH_NEXT: &str = "keepWithNext";
    pub const TAGS: &str = "tags";
    pub const LANGUAGE: &str = "language";

    pub const CALLOUT_KIND: &str = "kind";
    pub const CALLOUT_TITLE: &str = "title";
    pub const CALLOUT_COLOR: &str = "color";
    pub const FIELD_NAME: &str = "name";

    pub const COLUMN_SPAN: &str = "colspan";
    pub const ROW_SPAN: &str = "rowspan";
    pub const COLUMN_WIDTHS: &str = "widths";
    pub const ROW_HEIGHT: &str = "height";
    pub const ROW_BREAKS: &str = "breaks";
    pub const HEADER: &str = "header";
    pub const FORMULA: &str = "formula";
    pub const SHADING: &str = "shading";
    pub const VERTICAL_ALIGNMENT: &str = "valign";
    pub const TEXT_DIRECTION: &str = "direction";
    pub const PADDING: &str = "padding";
    pub const TABLE_BORDERS: &str = "borders";
    pub const TABLE_ALIGNMENT: &str = "align";
    pub const TABLE_INDENT: &str = "indent";
    pub const TABLE_STYLE: &str = "style";
    pub const SHOWN_PARTS: &str = "parts";

    pub const PARAGRAPH_FORMAT: [&str; 9] = [
        SPACE_BEFORE,
        SPACE_AFTER,
        INDENT_START,
        INDENT_END,
        FIRST_LINE_INDENT,
        LINE_SPACING,
        LINE_SPACING_MODE,
        KEEP_WITH_NEXT,
        TAB_STOPS,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
    Justify,
    ExplicitStart,
}

impl Alignment {
    pub const ALL: [Self; 5] = [
        Self::Start,
        Self::Center,
        Self::End,
        Self::Justify,
        Self::ExplicitStart,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
            Self::Justify => "justify",
            Self::ExplicitStart => "explicit-start",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.name() == name)
    }

    #[must_use]
    pub const fn shown(self) -> Self {
        match self {
            Self::ExplicitStart => Self::Start,
            shown => shown,
        }
    }

    pub fn to_attribute(self) -> Option<Value> {
        (self != Self::Start).then(|| self.name().into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListKind {
    Bullet,
    Number,
    Task,
    Continuation,
}

impl ListKind {
    pub const ALL: [Self; 4] = [Self::Bullet, Self::Number, Self::Task, Self::Continuation];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Bullet => "bullet",
            Self::Number => "number",
            Self::Task => "task",
            Self::Continuation => "continuation",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ListItem {
    pub kind: ListKind,
    pub level: u8,
    pub checked: bool,
    pub start: Option<u16>,
}

impl ListItem {
    pub const fn new(kind: ListKind, level: u8) -> Self {
        Self {
            kind,
            level,
            checked: false,
            start: None,
        }
    }

    #[must_use]
    pub const fn following(self) -> Self {
        Self::new(self.kind, self.level)
    }

    #[must_use]
    pub fn one_level_out(self) -> Option<Self> {
        self.level
            .checked_sub(1)
            .map(|level| Self::new(self.kind, level))
    }

    #[must_use]
    pub fn moved_by(self, steps: i32) -> Self {
        let deepest = i32::from(LIST_LEVEL_COUNT - 1);
        let level = i32::from(self.level).saturating_add(steps);
        Self {
            level: u8::try_from(level.clamp(0, deepest)).unwrap_or(self.level),
            ..self
        }
    }

    pub fn from_attribute(value: &Value) -> Option<Self> {
        let entry = value.as_object()?;
        let kind = ListKind::from_name(entry.get("kind")?.as_str()?)?;
        let level = match entry.get("level") {
            Some(level) => u8::try_from(level.as_u64()?).ok()?,
            None => 0,
        };
        let checked = match entry.get("checked") {
            Some(checked) => checked.as_bool()?,
            None => false,
        };
        let start = match entry.get("start") {
            Some(start) => Some(u16::try_from(start.as_u64()?).ok()?).filter(|start| *start > 0),
            None => None,
        };
        let item = Self {
            kind,
            level,
            checked,
            start,
        };
        item.is_valid().then_some(item)
    }

    pub fn to_attribute(self) -> Value {
        let mut entry = Map::new();
        entry.insert("kind".to_owned(), self.kind.name().into());
        if self.level > 0 {
            entry.insert("level".to_owned(), self.level.into());
        }
        if self.checked {
            entry.insert("checked".to_owned(), true.into());
        }
        if let Some(start) = self.start {
            entry.insert("start".to_owned(), start.into());
        }
        Value::Object(entry)
    }

    fn is_valid(self) -> bool {
        self.level < LIST_LEVEL_COUNT
            && (self.kind == ListKind::Task || !self.checked)
            && (self.kind == ListKind::Number || self.start.is_none())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParagraphBreak {
    Page,
    Section,
    PageSection,
}

impl ParagraphBreak {
    pub const ALL: [Self; 3] = [Self::Page, Self::Section, Self::PageSection];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Section => "section",
            Self::PageSection => "page-section",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub const fn starts_page(self) -> bool {
        matches!(self, Self::Page | Self::PageSection)
    }

    pub const fn starts_section(self) -> bool {
        matches!(self, Self::Section | Self::PageSection)
    }
}

impl Node {
    pub fn alignment(&self) -> Alignment {
        self.attributes
            .get(attribute::ALIGNMENT)
            .and_then(Value::as_str)
            .and_then(Alignment::from_name)
            .unwrap_or_default()
    }

    pub fn columns(&self) -> Option<u8> {
        self.attributes
            .get(attribute::COLUMNS)
            .and_then(Value::as_u64)
            .and_then(|columns| u8::try_from(columns).ok())
            .filter(|columns| (1..=MAX_TEXT_COLUMNS).contains(columns))
    }

    pub fn list(&self) -> Option<ListItem> {
        self.attributes
            .get(attribute::LIST)
            .and_then(ListItem::from_attribute)
    }

    pub fn own_break(&self) -> Option<ParagraphBreak> {
        self.attributes
            .get(attribute::BREAK)
            .and_then(Value::as_str)
            .and_then(ParagraphBreak::from_name)
    }
}

#[cfg(test)]
mod tests {
    use super::{Alignment, ListItem, ListKind, ParagraphBreak, attribute};
    use crate::{Attributes, Node, Text};
    use serde_json::{Value, json};

    fn with(name: &str, value: Value) -> Node {
        let mut node = Node::paragraph(Text::default());
        node.attributes = Attributes::default().with(name, Some(value));
        node
    }

    #[test]
    fn names_give_back_the_same_value() {
        for alignment in Alignment::ALL {
            assert_eq!(Alignment::from_name(alignment.name()), Some(alignment));
        }
        for kind in ParagraphBreak::ALL {
            assert_eq!(ParagraphBreak::from_name(kind.name()), Some(kind));
        }
        for kind in ListKind::ALL {
            assert_eq!(ListKind::from_name(kind.name()), Some(kind));
        }
    }

    #[test]
    fn list_items_are_read_back() {
        for item in [
            ListItem::new(ListKind::Bullet, 0),
            ListItem {
                checked: true,
                ..ListItem::new(ListKind::Task, 8)
            },
            ListItem {
                start: Some(7),
                ..ListItem::new(ListKind::Number, 2)
            },
        ] {
            let node = with(attribute::LIST, item.to_attribute());
            assert_eq!(node.list(), Some(item));
        }
    }

    #[test]
    fn values_that_make_no_sense_count_as_missing() {
        assert_eq!(
            with(attribute::ALIGNMENT, json!("spiral")).alignment(),
            Alignment::Start
        );
        assert_eq!(with(attribute::COLUMNS, json!(4)).columns(), None);
        assert_eq!(with(attribute::COLUMNS, json!(2)).columns(), Some(2));
        assert_eq!(with(attribute::BREAK, json!(true)).own_break(), None);
        for list in [
            json!({"kind": "definition"}),
            json!({"kind": "bullet", "level": 9}),
            json!({"kind": "bullet", "checked": true}),
            json!({"kind": "task", "start": 3}),
            json!("bullet"),
        ] {
            assert_eq!(with(attribute::LIST, list).list(), None);
        }
    }
}
