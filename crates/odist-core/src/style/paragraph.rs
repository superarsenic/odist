use super::family::{Step, StyleFamily, StyleKind, cascading};
use super::tabs::TabStops;
use crate::{Alignment, MAX_TEXT_COLUMNS, Node, StyleRef, attribute};
use serde_json::Value;
use std::sync::Arc;

pub const MAX_PARAGRAPH_SPACE: f64 = 144.0;
pub const MAX_INDENT: f64 = 288.0;

const FONT_SIZES: [f64; 2] = [6.0, 96.0];
pub(super) const LETTER_SPACINGS: [f64; 2] = [-5.0, 20.0];
const PROPORTIONS: [f64; 2] = [0.5, 4.0];
const LINE_HEIGHTS: [f64; 2] = [1.0, 200.0];
const LEADINGS: [f64; 2] = [0.0, 100.0];
const STARTING_PROPORTION: f64 = 1.15;
const STARTING_LEADING: f64 = 2.0;
const STARTING_LINE_TO_FONT_SIZE: f64 = 1.5;
const SPACES: [f64; 2] = [0.0, MAX_PARAGRAPH_SPACE];
const INDENTS: [f64; 2] = [0.0, MAX_INDENT];
const FIRST_LINE_INDENTS: [f64; 2] = [-MAX_INDENT, MAX_INDENT];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineSpacingRule {
    Proportional,
    AtLeast,
    Exactly,
    Leading,
}

impl LineSpacingRule {
    pub const ALL: [Self; 4] = [
        Self::Proportional,
        Self::AtLeast,
        Self::Exactly,
        Self::Leading,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Proportional => "proportional",
            Self::AtLeast => "atLeast",
            Self::Exactly => "exactly",
            Self::Leading => "leading",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|rule| rule.name() == name)
    }

    pub const fn limits(self) -> [f64; 2] {
        match self {
            Self::Proportional => PROPORTIONS,
            Self::AtLeast | Self::Exactly => LINE_HEIGHTS,
            Self::Leading => LEADINGS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineSpacing {
    pub rule: LineSpacingRule,
    pub value: f64,
}

cascading!(ParagraphLook, ParagraphChanges {
    font_family: Arc<str>,
    font_size: f64,
    bold: bool,
    italic: bool,
    underline: bool,
    all_caps: bool,
    small_caps: bool,
    letter_spacing: f64,
    line_spacing: LineSpacing,
    space_before: f64,
    space_after: f64,
    indent_start: f64,
    indent_end: f64,
    first_line_indent: f64,
    tab_stops: TabStops,
    alignment: Alignment,
    columns: u8,
    starts_page: bool,
    keep_with_next: bool,
});

impl Default for ParagraphLook {
    fn default() -> Self {
        Self {
            font_family: "Noto Serif".into(),
            font_size: 12.0,
            bold: false,
            italic: false,
            underline: false,
            all_caps: false,
            small_caps: false,
            letter_spacing: 0.0,
            line_spacing: LineSpacing {
                rule: LineSpacingRule::Proportional,
                value: STARTING_PROPORTION,
            },
            space_before: 0.0,
            space_after: 6.0,
            indent_start: 0.0,
            indent_end: 0.0,
            first_line_indent: 0.0,
            tab_stops: TabStops::default(),
            alignment: Alignment::Start,
            columns: 0,
            starts_page: false,
            keep_with_next: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParagraphStyleKind {}

pub type ParagraphStyles = StyleFamily<ParagraphStyleKind>;

impl StyleKind for ParagraphStyleKind {
    type Key = StyleRef;
    type Look = ParagraphLook;
    type Changes = ParagraphChanges;

    const BUILT_IN: &'static [StyleRef] = &[
        StyleRef::Body,
        StyleRef::Title,
        StyleRef::Subtitle,
        StyleRef::Heading(1),
        StyleRef::Heading(2),
        StyleRef::Heading(3),
        StyleRef::Heading(4),
        StyleRef::Heading(5),
        StyleRef::Heading(6),
        StyleRef::Quote,
        StyleRef::Caption,
        StyleRef::Footnote,
        StyleRef::Contents(1),
        StyleRef::Contents(2),
        StyleRef::Contents(3),
        StyleRef::Contents(4),
        StyleRef::Contents(5),
        StyleRef::Contents(6),
    ];
    const FALLBACK: Option<StyleRef> = Some(StyleRef::Body);

    fn is_own(key: StyleRef) -> bool {
        matches!(key, StyleRef::Custom(_))
    }

    fn built_in_name(key: StyleRef) -> String {
        key.name().into_owned()
    }

    fn within_limits(changes: ParagraphChanges) -> ParagraphChanges {
        let family = changes.font_family.as_deref().map(str::trim);
        ParagraphChanges {
            font_family: family.filter(|name| !name.is_empty()).map(Arc::from),
            font_size: limited(changes.font_size, FONT_SIZES),
            letter_spacing: limited(changes.letter_spacing, LETTER_SPACINGS),
            line_spacing: changes.line_spacing.and_then(|spacing| {
                let value = limited(Some(spacing.value), spacing.rule.limits())?;
                Some(LineSpacing { value, ..spacing })
            }),
            space_before: limited(changes.space_before, SPACES),
            space_after: limited(changes.space_after, SPACES),
            indent_start: limited(changes.indent_start, INDENTS),
            indent_end: limited(changes.indent_end, INDENTS),
            first_line_indent: limited(changes.first_line_indent, FIRST_LINE_INDENTS),
            alignment: changes.alignment.map(Alignment::shown),
            columns: changes.columns.map(|columns| columns.min(MAX_TEXT_COLUMNS)),
            ..changes
        }
    }

    fn layered(above: ParagraphChanges, below: &ParagraphChanges) -> ParagraphChanges {
        above.over(below)
    }

    fn resolved(
        styles: &ParagraphStyles,
        base: Option<StyleRef>,
        chain: &[&ParagraphChanges],
    ) -> ParagraphLook {
        let base = base.unwrap_or_default();
        let mut look = ParagraphLook::default();
        if let Some(body) = styles
            .changes(StyleRef::Body)
            .filter(|_| base != StyleRef::Body)
        {
            look = followed(look, body);
        }
        look = shape_of(base).map_or(look.clone(), |shape| shape.beside(&look));
        look.keep_with_next = matches!(
            base,
            StyleRef::Title | StyleRef::Subtitle | StyleRef::Heading(_)
        );
        chain
            .iter()
            .fold(look, |look, changes| followed(look, changes))
    }

    fn matched(changes: ParagraphChanges, step: &Step<ParagraphLook>) -> ParagraphChanges {
        changes.matched(step, false)
    }
}

pub(super) fn limited(value: Option<f64>, [lowest, highest]: [f64; 2]) -> Option<f64> {
    value
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(lowest, highest))
}

fn followed(below: ParagraphLook, changes: &ParagraphChanges) -> ParagraphLook {
    let former_size = below.font_size;
    let mut look = changes.applied_to(below);
    if changes.line_spacing.is_none() {
        look.line_spacing = look.line_spacing.scaled(look.font_size / former_size);
    }
    look
}

impl LineSpacing {
    pub fn starting(rule: LineSpacingRule, font_size: f64) -> Self {
        let value = match rule {
            LineSpacingRule::Proportional => STARTING_PROPORTION,
            LineSpacingRule::Leading => STARTING_LEADING,
            LineSpacingRule::AtLeast | LineSpacingRule::Exactly => {
                (font_size * STARTING_LINE_TO_FONT_SIZE * 2.0).round() / 2.0
            }
        };
        Self { rule, value }
    }

    #[must_use]
    pub fn under(self, rule: LineSpacingRule, styled: &ParagraphLook) -> Self {
        if rule == self.rule {
            self
        } else if rule == styled.line_spacing.rule {
            styled.line_spacing
        } else {
            Self::starting(rule, styled.font_size)
        }
    }

    fn scaled(self, factor: f64) -> Self {
        match self.rule {
            LineSpacingRule::Proportional => self,
            _ => Self {
                value: self.value * factor,
                ..self
            },
        }
    }
}

struct Shape {
    font_size: f64,
    bold: bool,
    italic: bool,
    space_before: f64,
    space_after: f64,
    indents: [f64; 2],
}

const UNITS_PER_BODY_SIZE: f64 = 18.0;
const CONTENTS_INDENT: f64 = 1.5;

impl Shape {
    const fn new(font_size: f64, bold: bool, space_before: f64, space_after: f64) -> Self {
        Self {
            font_size: font_size / UNITS_PER_BODY_SIZE,
            bold,
            italic: false,
            space_before: space_before / UNITS_PER_BODY_SIZE,
            space_after: space_after / UNITS_PER_BODY_SIZE,
            indents: [0.0; 2],
        }
    }

    fn beside(&self, body: &ParagraphLook) -> ParagraphLook {
        ParagraphLook {
            font_family: Arc::clone(&body.font_family),
            font_size: body.font_size * self.font_size,
            bold: self.bold,
            italic: self.italic,
            line_spacing: body.line_spacing.scaled(self.font_size),
            space_before: body.font_size * self.space_before,
            space_after: body.font_size * self.space_after,
            indent_start: body.font_size * self.indents[0],
            indent_end: body.font_size * self.indents[1],
            ..ParagraphLook::default()
        }
    }
}

fn shape_of(style: StyleRef) -> Option<Shape> {
    Some(match style {
        StyleRef::Body | StyleRef::Custom(_) => return None,
        StyleRef::Heading(1) => Shape::new(32.0, true, 28.0, 12.0),
        StyleRef::Heading(2) => Shape::new(26.0, true, 24.0, 10.0),
        StyleRef::Heading(3) => Shape::new(22.0, true, 20.0, 8.0),
        StyleRef::Heading(4) => Shape::new(20.0, true, 16.0, 8.0),
        StyleRef::Heading(5) => Shape::new(18.0, true, 14.0, 6.0),
        StyleRef::Heading(_) => Shape::new(16.0, true, 14.0, 6.0),
        StyleRef::Title => Shape::new(40.0, true, 8.0, 6.0),
        StyleRef::Subtitle => Shape::new(22.0, false, 0.0, 22.0),
        StyleRef::Caption => Shape::new(15.0, true, 12.0, 6.0),
        StyleRef::Footnote => Shape::new(15.0, false, 0.0, 3.0),
        StyleRef::Contents(level) => Shape {
            indents: [f64::from(level.saturating_sub(1)) * CONTENTS_INDENT, 0.0],
            ..Shape::new(18.0, false, 0.0, 4.0)
        },
        StyleRef::Quote => Shape {
            italic: true,
            indents: [2.0; 2],
            ..Shape::new(18.0, false, 6.0, 6.0)
        },
    })
}

impl Node {
    pub(crate) fn own_paragraph_changes(&self) -> ParagraphChanges {
        let get = |name| self.attributes.get(name);
        let number = |name| get(name).and_then(Value::as_f64);
        let rule = get(attribute::LINE_SPACING_MODE).and_then(Value::as_str);
        let line_spacing = rule
            .and_then(LineSpacingRule::from_name)
            .zip(number(attribute::LINE_SPACING))
            .map(|(rule, value)| LineSpacing { rule, value });
        let alignment = self.alignment();
        ParagraphStyleKind::within_limits(ParagraphChanges {
            space_before: number(attribute::SPACE_BEFORE),
            space_after: number(attribute::SPACE_AFTER),
            indent_start: number(attribute::INDENT_START),
            indent_end: number(attribute::INDENT_END),
            first_line_indent: number(attribute::FIRST_LINE_INDENT),
            tab_stops: get(attribute::TAB_STOPS).and_then(TabStops::from_value),
            line_spacing,
            keep_with_next: get(attribute::KEEP_WITH_NEXT).and_then(Value::as_bool),
            alignment: (alignment != Alignment::Start).then_some(alignment),
            columns: self.columns(),
            ..ParagraphChanges::default()
        })
    }
}
