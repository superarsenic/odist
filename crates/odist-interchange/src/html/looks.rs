use odist_core::style::{LineSpacing, LineSpacingRule, ParagraphLook, TabStops};
use odist_core::{
    Attributes, CharOffset, Content, Document, DocumentParts, MarkRun, Marks, Node, Selection,
    StyleRef, StyleSheet, Text, attribute,
};
use serde_json::Value;
use std::collections::HashMap;

pub fn has_own_look(fragment: &Document) -> bool {
    fragment.paragraphs().any(|node| {
        let runs = node.text().map_or(&[][..], Text::runs);
        has_format(&node.attributes) || runs.iter().any(|run| run.marks != plain(&run.marks))
    })
}

#[must_use]
pub fn without_own_look(fragment: &Document) -> Document {
    changed(fragment, |node| Node {
        attributes: attributes_without(&node.attributes, |_| true),
        ..with_marks(node, plain)
    })
}

#[must_use]
pub fn without_look_of_styles(
    fragment: &Document,
    sheet: &StyleSheet,
    target: &Document,
    selection: Selection,
) -> Document {
    let (start, end) = target.ordered(selection);
    let first_target = target.node(start.node);
    let last_target = target.node(end.node);
    let roots = fragment.body_roots();
    let joins_first = roots.len() == 1 || start.offset > CharOffset(0);
    let joins_last = last_target.is_some_and(|node| end.offset < CharOffset(node.text_length()));
    let mut joined: HashMap<_, StyleRef> = HashMap::new();
    if let Some(target) = first_target {
        let joining = [
            roots.first().filter(|_| joins_first),
            roots.last().filter(|_| joins_last),
        ];
        joined.extend(joining.into_iter().flatten().map(|id| (*id, target.style)));
    }
    let styles = sheet.resolved();
    changed(fragment, |node| {
        let style = joined.get(&node.id).copied().unwrap_or(node.style);
        let look = styles.paragraph(style);
        Node {
            attributes: attributes_without(&node.attributes, |name| {
                is_styled(&node.attributes, name, look)
            }),
            ..with_marks(node, |marks| without_styled(marks, look))
        }
    })
}

pub(crate) fn changed(fragment: &Document, change: impl Fn(&Node) -> Node) -> Document {
    let mut nodes = Vec::with_capacity(fragment.node_count());
    let mut open = fragment.roots().to_vec();
    while let Some(id) = open.pop() {
        if let Some(node) = fragment.node(id) {
            open.extend(node.children());
            nodes.push(match node.text() {
                Some(_) => change(node),
                None => Node::clone(node),
            });
        }
    }
    let parts = DocumentParts {
        id: fragment.id(),
        roots: fragment.roots().to_vec(),
        nodes,
        annotations: fragment
            .annotations()
            .map(|record| (**record).clone())
            .collect(),
        details: fragment.details().clone(),
    };
    Document::from_parts(parts).unwrap_or_else(|_| fragment.clone())
}

pub(crate) fn with_marks(node: &Node, change: impl Fn(&Marks) -> Marks) -> Node {
    let Some(text) = node.text() else {
        return node.clone();
    };
    let mut runs: Vec<MarkRun> = Vec::with_capacity(text.runs().len());
    for run in text.runs() {
        let marks = change(&run.marks);
        match runs.last_mut() {
            Some(last) if last.marks == marks => last.length += run.length,
            _ => runs.push(MarkRun {
                length: run.length,
                marks,
            }),
        }
    }
    let text = Text::from_runs(text.as_str(), runs).unwrap_or_else(|| text.clone());
    Node {
        content: Content::Text(text),
        ..node.clone()
    }
}

fn plain(marks: &Marks) -> Marks {
    Marks {
        font: None,
        size_tenths: None,
        color: None,
        highlight: None,
        ..marks.clone()
    }
}

fn without_styled(marks: &Marks, look: &ParagraphLook) -> Marks {
    if marks.style.is_some() {
        return marks.clone();
    }
    let size = (look.font_size * 10.0).round();
    let font = marks.font.clone();
    let sizes = marks.size_tenths;
    Marks {
        font: font.filter(|font| **font != *look.font_family),
        size_tenths: sizes.filter(|tenths| f64::from(*tenths) != size),
        ..marks.clone()
    }
}

fn has_format(attributes: &Attributes) -> bool {
    let mut names = attribute::PARAGRAPH_FORMAT.iter();
    names.any(|name| attributes.get(name).is_some())
}

fn attributes_without(attributes: &Attributes, is_dropped: impl Fn(&str) -> bool) -> Attributes {
    let dropped = attribute::PARAGRAPH_FORMAT
        .into_iter()
        .filter(|name| is_dropped(name));
    dropped.fold(attributes.clone(), |kept, name| kept.with(name, None))
}

fn is_styled(attributes: &Attributes, name: &str, look: &ParagraphLook) -> bool {
    let number = |name| attributes.get(name).and_then(Value::as_f64);
    let styled = match name {
        attribute::SPACE_BEFORE => look.space_before,
        attribute::SPACE_AFTER => look.space_after,
        attribute::INDENT_START => look.indent_start,
        attribute::INDENT_END => look.indent_end,
        attribute::FIRST_LINE_INDENT => look.first_line_indent,
        attribute::LINE_SPACING | attribute::LINE_SPACING_MODE => {
            let rule = attributes.get(attribute::LINE_SPACING_MODE);
            let rule = rule.and_then(Value::as_str);
            let rule = rule.and_then(LineSpacingRule::from_name);
            let own = rule.zip(number(attribute::LINE_SPACING));
            let own = own.map(|(rule, value)| LineSpacing { rule, value });
            return own == Some(look.line_spacing);
        }
        attribute::TAB_STOPS => {
            let own = attributes.get(name).and_then(TabStops::from_value);
            return own.as_ref() == Some(&look.tab_stops);
        }
        _ => return false,
    };
    number(name) == Some(styled)
}
