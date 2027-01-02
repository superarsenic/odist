use super::builder::Builder;
use super::formatting::common_marks;
use crate::style::{LineSpacing, LineSpacingRule, ParagraphLook, TENTHS_OF_A_POINT, TabStops};
use crate::{
    Alignment, CharOffset, Document, Look, Marks, Node, Position, ResolvedStyles, Selection,
    StyleRef, Transaction, attribute,
};
use serde_json::Value;
use std::sync::Arc;

const HUNDREDTHS: f64 = 100.0;
const LOOKS_OF_STYLES: [Look; 5] = [
    Look::BOLD,
    Look::ITALIC,
    Look::UNDERLINE,
    Look::ALL_CAPS,
    Look::SMALL_CAPS,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParagraphValue {
    SpaceBefore(f64),
    SpaceAfter(f64),
    IndentStart(f64),
    IndentEnd(f64),
    FirstLineIndent(f64),
    LineSpacingRule(LineSpacingRule),
    LineSpacing(f64),
}

fn written(number: f64) -> Value {
    let rounded = (number * HUNDREDTHS).round() / HUNDREDTHS;
    if rounded.fract() == 0.0 {
        (rounded as i64).into()
    } else {
        rounded.into()
    }
}

pub fn set_paragraph_value(
    document: &Document,
    selection: Selection,
    value: ParagraphValue,
    styles: &ResolvedStyles,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    for span in document.selected_spans(selection) {
        let Some(node) = document.node(span.node) else {
            continue;
        };
        let styled = styles.paragraph(node.style);
        let (name, wanted, usual) = match value {
            ParagraphValue::SpaceBefore(points) => {
                (attribute::SPACE_BEFORE, points, styled.space_before)
            }
            ParagraphValue::SpaceAfter(points) => {
                (attribute::SPACE_AFTER, points, styled.space_after)
            }
            ParagraphValue::IndentStart(points) => {
                (attribute::INDENT_START, points, styled.indent_start)
            }
            ParagraphValue::IndentEnd(points) => (attribute::INDENT_END, points, styled.indent_end),
            ParagraphValue::FirstLineIndent(points) => (
                attribute::FIRST_LINE_INDENT,
                points,
                styled.first_line_indent,
            ),
            ParagraphValue::LineSpacingRule(rule) => {
                let spacing = styles.paragraph_of(node).line_spacing.under(rule, styled);
                set_line_spacing(&mut builder, node, spacing, styled);
                continue;
            }
            ParagraphValue::LineSpacing(value) => {
                let rule = styles.paragraph_of(node).line_spacing.rule;
                let spacing = LineSpacing { rule, value };
                set_line_spacing(&mut builder, node, spacing, styled);
                continue;
            }
        };
        let own = (wanted != usual).then(|| written(wanted));
        builder.set_attribute(node.id, name, own);
    }
    builder.finish_keeping_selection()
}

pub fn change_tab_stops(
    document: &Document,
    selection: Selection,
    styles: &ResolvedStyles,
    change: &dyn Fn(&TabStops) -> TabStops,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    for span in document.selected_spans(selection) {
        let Some(node) = document.node(span.node) else {
            continue;
        };
        let wanted = change(&styles.paragraph_of(node).tab_stops);
        let styled = &styles.paragraph(node.style).tab_stops;
        let own = (wanted != *styled).then(|| wanted.to_value());
        builder.set_attribute(node.id, attribute::TAB_STOPS, own);
    }
    builder.finish_keeping_selection()
}

fn set_line_spacing(
    builder: &mut Builder,
    node: &Node,
    spacing: LineSpacing,
    styled: &ParagraphLook,
) {
    let own = (spacing != styled.line_spacing).then_some(spacing);
    let rule = own.map(|spacing| spacing.rule.name().into());
    let value = own.map(|spacing| written(spacing.value));
    builder.set_attribute(node.id, attribute::LINE_SPACING_MODE, rule);
    builder.set_attribute(node.id, attribute::LINE_SPACING, value);
}

fn formatted_range(document: &Document, selection: Selection) -> Selection {
    let Some(node) = document.node(selection.caret.node) else {
        return selection;
    };
    if !selection.is_empty() {
        return selection;
    }
    let at = |offset| Position {
        node: node.id,
        offset,
    };
    Selection {
        anchor: at(CharOffset(0)),
        caret: at(CharOffset(node.text_length())),
    }
}

pub fn selected_look(
    document: &Document,
    selection: Selection,
    styles: &ResolvedStyles,
) -> Option<ParagraphLook> {
    let range = formatted_range(document, selection);
    let spans = document.selected_spans(range);
    let first = spans
        .iter()
        .find_map(|span| document.node(span.node))
        .or_else(|| document.node(range.caret.node))?;
    let mut look = styles.paragraph_of(first).into_owned();
    if range.is_empty() {
        return Some(look);
    }
    let common = common_marks(document, range).look;
    look.bold |= common.contains(Look::BOLD);
    look.italic |= common.contains(Look::ITALIC);
    look.underline |= common.contains(Look::UNDERLINE);
    look.all_caps |= common.contains(Look::ALL_CAPS);
    look.small_caps |= common.contains(Look::SMALL_CAPS);
    let mut runs = Vec::new();
    for span in &spans {
        let Some(node) = document.node(span.node) else {
            continue;
        };
        let styled = styles.paragraph(node.style);
        for run in node
            .text()
            .into_iter()
            .flat_map(|text| text.runs_between(span.from, span.to))
        {
            let font = run.marks.font.unwrap_or_else(|| styled.font_family.clone());
            let own_size = run.marks.size_tenths;
            let size = own_size.map_or(styled.font_size, |tenths| {
                f64::from(tenths) / TENTHS_OF_A_POINT
            });
            runs.push((font, size));
        }
    }
    if let Some((font, size)) = runs.first() {
        if runs.iter().all(|(other, _)| other == font) {
            look.font_family = Arc::clone(font);
        }
        if runs.iter().all(|(_, other)| other == size) {
            look.font_size = *size;
        }
    }
    Some(look)
}

pub fn adopt_style(
    document: &Document,
    selection: Selection,
    style: StyleRef,
    look: &ParagraphLook,
) -> Transaction {
    let range = formatted_range(document, selection);
    let mut builder = Builder::new(document, selection);
    for span in document.selected_spans(range) {
        let Some(node) = document.node(span.node) else {
            continue;
        };
        builder.change_marks(node.id, span.from, span.to, |marks| {
            without_what_the_style_says(marks, look)
        });
        builder.set_style(node.id, style);
        for name in redundant_attributes(node, look) {
            builder.set_attribute(node.id, name, None);
        }
    }
    builder.finish_keeping_selection()
}

fn without_what_the_style_says(marks: &Marks, look: &ParagraphLook) -> Marks {
    let says = [
        look.bold,
        look.italic,
        look.underline,
        look.all_caps,
        look.small_caps,
    ];
    let mut own = marks.clone();
    for (letters, _) in LOOKS_OF_STYLES.into_iter().zip(says).filter(|(_, on)| *on) {
        own.look = own.look.without(letters);
    }
    if own.style.is_some() {
        return own;
    }
    own.font = own.font.filter(|font| *font != look.font_family);
    own.size_tenths = own
        .size_tenths
        .filter(|tenths| f64::from(*tenths) / TENTHS_OF_A_POINT != look.font_size);
    own
}

fn redundant_attributes(node: &Node, look: &ParagraphLook) -> Vec<&'static str> {
    let own = node.own_paragraph_changes();
    let is_aligned_alike =
        node.alignment() != Alignment::Start && node.alignment().shown() == look.alignment;
    let has_same_spacing = own.line_spacing == Some(look.line_spacing);
    [
        (
            attribute::SPACE_BEFORE,
            own.space_before == Some(look.space_before),
        ),
        (
            attribute::SPACE_AFTER,
            own.space_after == Some(look.space_after),
        ),
        (
            attribute::INDENT_START,
            own.indent_start == Some(look.indent_start),
        ),
        (
            attribute::INDENT_END,
            own.indent_end == Some(look.indent_end),
        ),
        (
            attribute::FIRST_LINE_INDENT,
            own.first_line_indent == Some(look.first_line_indent),
        ),
        (
            attribute::TAB_STOPS,
            own.tab_stops.as_ref() == Some(&look.tab_stops),
        ),
        (attribute::LINE_SPACING, has_same_spacing),
        (attribute::LINE_SPACING_MODE, has_same_spacing),
        (
            attribute::KEEP_WITH_NEXT,
            own.keep_with_next == Some(look.keep_with_next),
        ),
        (attribute::ALIGNMENT, is_aligned_alike),
        (attribute::COLUMNS, own.columns == Some(look.columns)),
    ]
    .into_iter()
    .filter_map(|(name, is_redundant)| is_redundant.then_some(name))
    .collect()
}
