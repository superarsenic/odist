use super::fields::NumberKind;
use super::toolbar::icon;
use crate::theme::{Theme, field_height};
use crate::theme::{px, row_height, space};
use gpui::{
    AnyElement, App, Div, FocusHandle, FontWeight, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Toggled, div, prelude::FluentBuilder,
};
use gpui_component::tooltip::Tooltip;
use odist_core::Alignment;
use odist_core::style::{
    LineSpacing, LineSpacingRule, MAX_INDENT, MAX_PARAGRAPH_SPACE, ParagraphChanges, ParagraphLook,
};
use odist_text::BUNDLED_SERIF;
use std::sync::Arc;

pub const BELOW_A_FIELD: f32 = 34.0;
pub const MIXED_FONTS: &str = "Mixed fonts";
const CHIP: f32 = 16.0;
const LETTER_BUTTON: f32 = 30.0;
const SMALL_ICON: f32 = 12.0;
const PERCENT: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Size,
    LetterSpacing,
    LineSpacing,
    SpaceBefore,
    SpaceAfter,
    IndentStart,
    IndentEnd,
    FirstLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trait {
    LineRule,
    NextParagraph,
    Alignment,
    Columns,
    StartsOn,
}

pub const ALIGNMENTS: [Alignment; 4] = [
    Alignment::Start,
    Alignment::Center,
    Alignment::End,
    Alignment::Justify,
];

pub type Flag = (
    &'static str,
    &'static str,
    fn(&ParagraphLook) -> bool,
    fn(&mut ParagraphChanges, bool),
);

pub const LETTERS_OF_STYLES: [Flag; 5] = [
    ("Bold", "B", |look| look.bold, |own, on| own.bold = Some(on)),
    (
        "Italic",
        "I",
        |look| look.italic,
        |own, on| own.italic = Some(on),
    ),
    (
        "Underline",
        "U",
        |look| look.underline,
        |own, on| own.underline = Some(on),
    ),
    (
        "All caps",
        "AA",
        |look| look.all_caps,
        |own, on| own.all_caps = Some(on),
    ),
    (
        "Small caps",
        "Aa",
        |look| look.small_caps,
        |own, on| own.small_caps = Some(on),
    ),
];

impl Measure {
    pub const OF_STYLES: [Self; 8] = [
        Self::Size,
        Self::LetterSpacing,
        Self::LineSpacing,
        Self::SpaceBefore,
        Self::SpaceAfter,
        Self::IndentStart,
        Self::IndentEnd,
        Self::FirstLine,
    ];

    pub fn is_changed(self, own: &ParagraphChanges) -> bool {
        match self {
            Self::Size => own.font_size.is_some(),
            Self::LetterSpacing => own.letter_spacing.is_some(),
            Self::LineSpacing => own.line_spacing.is_some(),
            Self::SpaceBefore => own.space_before.is_some(),
            Self::SpaceAfter => own.space_after.is_some(),
            Self::IndentStart => own.indent_start.is_some(),
            Self::IndentEnd => own.indent_end.is_some(),
            Self::FirstLine => own.first_line_indent.is_some(),
        }
    }

    pub fn kind(self, rule: LineSpacingRule) -> NumberKind {
        let points = |label, least, most| NumberKind {
            label,
            least,
            most,
            step: 1.0,
            decimals: 1,
            unit: "pt",
        };
        match self {
            Self::Size => points("Size", 6.0, 96.0),
            Self::LetterSpacing => NumberKind {
                step: 0.1,
                ..points("Letter spacing", -5.0, 20.0)
            },
            Self::SpaceBefore => points("Space before", 0.0, MAX_PARAGRAPH_SPACE),
            Self::SpaceAfter => points("Space after", 0.0, MAX_PARAGRAPH_SPACE),
            Self::IndentStart => points("Indent before", 0.0, MAX_INDENT),
            Self::IndentEnd => points("Indent after", 0.0, MAX_INDENT),
            Self::FirstLine => points("First line", -MAX_INDENT, MAX_INDENT),
            Self::LineSpacing => {
                let [least, most] = rule.limits();
                if rule == LineSpacingRule::Proportional {
                    NumberKind {
                        label: "Proportion",
                        least: least * PERCENT,
                        most: most * PERCENT,
                        step: 5.0,
                        decimals: 0,
                        unit: "%",
                    }
                } else {
                    NumberKind {
                        step: 0.5,
                        ..points("Spacing", least, most)
                    }
                }
            }
        }
    }

    pub fn shown(self, look: &ParagraphLook) -> f64 {
        match self {
            Self::Size => look.font_size,
            Self::LetterSpacing => look.letter_spacing,
            Self::LineSpacing => look.line_spacing.value * factor(look.line_spacing.rule),
            Self::SpaceBefore => look.space_before,
            Self::SpaceAfter => look.space_after,
            Self::IndentStart => look.indent_start,
            Self::IndentEnd => look.indent_end,
            Self::FirstLine => look.first_line_indent,
        }
    }

    pub fn set_in_style(self, number: f64, look: &ParagraphLook, own: &mut ParagraphChanges) {
        match self {
            Self::Size => own.font_size = Some(number),
            Self::LetterSpacing => own.letter_spacing = Some(number),
            Self::LineSpacing => {
                let rule = look.line_spacing.rule;
                let value = number / factor(rule);
                own.line_spacing = Some(LineSpacing { rule, value });
            }
            Self::SpaceBefore => own.space_before = Some(number),
            Self::SpaceAfter => own.space_after = Some(number),
            Self::IndentStart => own.indent_start = Some(number),
            Self::IndentEnd => own.indent_end = Some(number),
            Self::FirstLine => own.first_line_indent = Some(number),
        }
    }
}

pub fn factor(rule: LineSpacingRule) -> f64 {
    if rule == LineSpacingRule::Proportional {
        PERCENT
    } else {
        1.0
    }
}

impl Trait {
    pub const ALL: [Self; 5] = [
        Self::LineRule,
        Self::NextParagraph,
        Self::Alignment,
        Self::Columns,
        Self::StartsOn,
    ];

    pub fn is_changed(self, own: &ParagraphChanges) -> bool {
        match self {
            Self::LineRule => own.line_spacing.is_some(),
            Self::NextParagraph => own.keep_with_next.is_some(),
            Self::Alignment => own.alignment.is_some(),
            Self::Columns => own.columns.is_some(),
            Self::StartsOn => own.starts_page.is_some(),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::LineRule => "Line spacing",
            Self::NextParagraph => "Next paragraph",
            Self::Alignment => "Alignment",
            Self::Columns => "Columns",
            Self::StartsOn => "Starts on",
        }
    }

    pub const fn labels(self) -> &'static [&'static str] {
        match self {
            Self::LineRule => &["Proportional", "At least", "Exactly", "Leading"],
            Self::NextParagraph => &["On any page", "On the same page"],
            Self::Alignment => &["Left", "Centre", "Right", "Justified"],
            Self::Columns => &["As in the page setup", "One (full width)", "Two", "Three"],
            Self::StartsOn => &["The same page", "A new page"],
        }
    }

    pub fn chosen(self, look: &ParagraphLook) -> usize {
        match self {
            Self::LineRule => {
                let mut rules = LineSpacingRule::ALL.iter();
                rules.position(|rule| *rule == look.line_spacing.rule)
            }
            Self::Alignment => {
                let mut alignments = ALIGNMENTS.iter();
                alignments.position(|one| *one == look.alignment.shown())
            }
            Self::NextParagraph => Some(look.keep_with_next.into()),
            Self::Columns => Some(look.columns.into()),
            Self::StartsOn => Some(look.starts_page.into()),
        }
        .unwrap_or(0)
    }

    pub fn set_in_style(self, index: usize, look: &ParagraphLook, own: &mut ParagraphChanges) {
        match self {
            Self::LineRule => {
                let rule = LineSpacingRule::ALL[index];
                if rule != look.line_spacing.rule {
                    own.line_spacing = Some(LineSpacing::starting(rule, look.font_size));
                }
            }
            Self::NextParagraph => own.keep_with_next = Some(index == 1),
            Self::Alignment => own.alignment = Some(ALIGNMENTS[index]),
            Self::Columns => own.columns = u8::try_from(index).ok(),
            Self::StartsOn => own.starts_page = Some(index == 1),
        }
    }
}

pub fn in_a_row(content: Vec<AnyElement>) -> impl IntoElement {
    div().flex().flex_wrap().gap(px(4.0)).children(content)
}

pub fn letters(text: &'static str) -> AnyElement {
    div()
        .font_family(BUNDLED_SERIF)
        .text_size(px(15.0))
        .map(|face| match text {
            "B" => face.font_weight(FontWeight::BOLD),
            "I" => face.italic(),
            "U" => face.underline(),
            "S" => face.line_through(),
            _ => face,
        })
        .child(text)
        .into_any_element()
}

pub fn switch_button(id: String, hint: String, is_on: bool, cx: &App) -> Stateful<Div> {
    let theme = Theme::of(cx);
    let selector = id.clone();
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(hint.clone())
        .aria_toggled(Toggled::from(is_on))
        .tab_index(0)
        .min_w(px(row_height(LETTER_BUTTON)))
        .h(px(row_height(LETTER_BUTTON)))
        .px(px(4.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border.opacity(0.0))
        .focus(|style| style.border_color(theme.accent))
        .map(|button| {
            if is_on {
                button.bg(theme.accent_soft).text_color(theme.accent)
            } else {
                button.hover(|style| style.bg(theme.hover))
            }
        })
        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

pub fn color_field(
    label: &'static str,
    shown: Option<Hsla>,
    text: String,
    popup: Option<AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    let theme = Theme::of(cx);
    div()
        .id(label)
        .debug_selector(move || format!("field-{label}"))
        .role(Role::Button)
        .aria_label(format!("{label}: {text}"))
        .aria_expanded(popup.is_some())
        .tab_index(0)
        .relative()
        .w_full()
        .h(field_height())
        .px(px(9.0))
        .flex()
        .items_center()
        .gap(space(8.0))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.control)
        .focus(|style| style.border_color(theme.accent))
        .child(
            div()
                .size(px(CHIP))
                .rounded(theme.small_radius)
                .border_1()
                .border_color(theme.muted)
                .when_some(shown, Styled::bg),
        )
        .child(div().flex_1().child(text))
        .child(icon("chevronDown", SMALL_ICON, theme.muted))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .children(popup)
}

pub fn font_field(
    id: String,
    focus: &FocusHandle,
    (family, without): (Option<Arc<str>>, &'static str),
    popup: Option<AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    let theme = Theme::of(cx);
    let is_mixed = family.is_none();
    let text = family.clone().map_or(without.into(), SharedString::from);
    let selector = id.clone();
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(format!("Font: {text}"))
        .aria_expanded(popup.is_some())
        .track_focus(focus)
        .relative()
        .w_full()
        .h(field_height())
        .px(px(9.0))
        .flex()
        .items_center()
        .gap(px(4.0))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.control)
        .focus(|style| style.border_color(theme.accent))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(is_mixed, |shown| shown.text_color(theme.muted))
                .when_some(family, Styled::font_family)
                .child(text),
        )
        .child(icon("chevronDown", SMALL_ICON, theme.muted))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .children(popup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use odist_core::StyleRef;

    #[test]
    fn every_measure_and_trait_of_the_form_reaches_the_style() {
        for rule in LineSpacingRule::ALL {
            let look = ParagraphLook {
                line_spacing: LineSpacing::starting(rule, 12.0),
                ..ParagraphLook::default()
            };
            for measure in Measure::OF_STYLES {
                let most = measure.kind(rule).most;
                let mut own = ParagraphChanges::default();
                assert!(!measure.is_changed(&own));
                measure.set_in_style(most, &look, &mut own);
                assert!(measure.is_changed(&own));
                let mut styles = odist_core::style::Styles::default();
                let mut changes = own;
                changes.line_spacing = changes.line_spacing.or(Some(look.line_spacing));
                styles.paragraphs.set_changes(StyleRef::Body, changes);
                let shown = styles.paragraphs.look(StyleRef::Body).unwrap();
                assert_eq!(measure.shown(&shown), most, "{measure:?} {rule:?}");
            }
        }
        for one in Trait::ALL {
            for index in 0..one.labels().len() {
                let mut own = ParagraphChanges::default();
                let mut styles = odist_core::style::Styles::default();
                one.set_in_style(index, &ParagraphLook::default(), &mut own);
                styles.paragraphs.set_changes(StyleRef::Body, own);
                let shown = styles.paragraphs.look(StyleRef::Body).unwrap();
                assert_eq!(one.chosen(&shown), index, "{one:?}");
            }
        }
    }
}
