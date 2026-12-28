use crate::export::ContentOf;
use odist_core::{Node, NodeKind, ParagraphBreak};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub starts_page: bool,
    pub columns: u8,
    pub is_first: bool,
    pub opens_chapter: bool,
    pub ends_chapter: bool,
}

pub struct FlowItem<'a> {
    pub node: &'a Arc<Node>,
    pub starts_page: bool,
    pub ended_section: Option<Section>,
}

pub fn flow_of<'a>(
    content: &ContentOf<'a>,
    usual_columns: u8,
    is_first_chapter: bool,
) -> (Vec<FlowItem<'a>>, Section) {
    let mut items: Vec<FlowItem<'a>> = Vec::new();
    let mut section: Option<Section> = None;
    for node in content.body() {
        let columns = columns_of(content, node, usual_columns);
        let own = content.break_before(node);
        let starts_page = own.is_some_and(ParagraphBreak::starts_page);
        let current = section.get_or_insert(Section {
            starts_page: true,
            columns,
            is_first: is_first_chapter,
            opens_chapter: true,
            ends_chapter: false,
        });
        let Some(before) = items.last_mut() else {
            items.push(FlowItem {
                node,
                starts_page: false,
                ended_section: None,
            });
            continue;
        };
        let is_new = current.columns != columns || own.is_some_and(ParagraphBreak::starts_section);
        if is_new {
            before.ended_section = Some(*current);
            *current = Section {
                starts_page,
                columns,
                is_first: false,
                opens_chapter: false,
                ends_chapter: false,
            };
        }
        items.push(FlowItem {
            node,
            starts_page: starts_page && !is_new,
            ended_section: None,
        });
    }
    let last = section.unwrap_or(Section {
        starts_page: true,
        columns: usual_columns,
        is_first: is_first_chapter,
        opens_chapter: true,
        ends_chapter: true,
    });
    let last = Section {
        ends_chapter: true,
        ..last
    };
    (items, last)
}

fn columns_of(content: &ContentOf<'_>, node: &Node, usual: u8) -> u8 {
    let own = if node.is_container() || node.kind != NodeKind::Paragraph {
        node.columns()
    } else {
        Some(content.sheet.resolved().paragraph_of(node).columns)
    };
    own.filter(|columns| *columns > 0).unwrap_or(usual).max(1)
}
