use super::Engine;
use crate::case::changed;
use crate::command::Operator;
use crate::steps::Steps;
use crate::view::{Line, View};
use odist_core::edit::{self, TextReplacement};
use odist_core::{
    Alignment, CharOffset, Marks, Node, NodeKind, Origin, Position, Selection, Text, Transaction,
    attribute,
};
use std::sync::Arc;

impl Engine {
    pub(super) fn commit(
        &mut self,
        view: &mut View<'_>,
        transaction: Transaction,
    ) -> Option<Arc<Transaction>> {
        self.replaced.clear();
        self.commit_step(view, transaction)
    }

    pub(super) fn commit_step(
        &mut self,
        view: &mut View<'_>,
        transaction: Transaction,
    ) -> Option<Arc<Transaction>> {
        let before = transaction.selection_before.map(|selection| {
            let (start, _) = view.page.in_order(selection.anchor, selection.caret);
            Selection::at(start)
        });
        let applied = view.host.commit(Transaction {
            origin: Origin::Vim,
            selection_before: before,
            ..transaction
        })?;
        self.places().follow(&applied);
        view.reload();
        Some(applied)
    }

    pub(super) fn land(&self, view: &mut View<'_>, position: Position) {
        if self.keeps_selection {
            return;
        }
        if view.page.holds(position.node) {
            view.place_cursor(position);
        }
        self.clamp(view);
    }

    pub(super) fn delete(&mut self, view: &mut View<'_>, start: Position, end: Position) {
        let range = Selection {
            anchor: start,
            caret: end,
        };
        let deletion = edit::delete_selection(view.page.document(), range);
        self.commit(view, deletion);
    }

    pub(super) fn open_below(&mut self, view: &mut View<'_>) {
        let node = view.cursor().node;
        let end = Position::new(node, view.page.length(view.page.index_of(node)));
        let opening = edit::split_paragraph(view.page.document(), Selection::at(end), &|style| {
            view.host.is_followed_by_body(style)
        });
        self.commit(view, opening);
        let position = view.cursor();
        self.enter_insert(view, position);
    }

    pub(super) fn open_above(&mut self, view: &mut View<'_>) {
        let from = view.cursor();
        let document = view.page.document();
        let list = document
            .node(from.node)
            .and_then(|node| node.list())
            .map(|item| item.following().to_attribute());
        let mut opened = Node::paragraph(Text::default());
        opened.attributes = opened.attributes.with(attribute::LIST, list);
        let position = Position::new(opened.id, 0);
        let above = document.previous_block(from.node).map(|node| node.id);
        let opening = edit::insert_blocks(document, Selection::at(from), above, vec![opened]);
        if self.commit(view, opening).is_some() {
            self.enter_insert(view, position);
        }
    }

    pub(super) fn join(&mut self, view: &mut View<'_>, count: u32) {
        let from = view.cursor();
        let mut steps = Steps::from(view.page.document());
        let mut joined_at = from;
        for _ in 1..count.max(2) {
            let Some(at) = join_following(&mut steps, from) else {
                break;
            };
            joined_at = at;
        }
        let joining = steps.selecting(Selection::at(from), Selection::at(joined_at));
        if let Some(joining) = joining {
            self.commit(view, joining);
            self.land(view, joined_at);
        }
    }

    pub(super) fn replace_characters(
        &mut self,
        view: &mut View<'_>,
        replacement: char,
        count: u32,
    ) {
        let from = view.cursor();
        let length = view.page.length(view.page.index_of(from.node));
        let mut end = from;
        for _ in 0..count {
            if end.offset.0 >= length {
                return;
            }
            end = view.after(end);
        }
        if replacement < ' ' {
            return;
        }
        let range = Selection {
            anchor: from,
            caret: end,
        };
        let written: String = std::iter::repeat_n(replacement, count as usize).collect();
        let replacing = edit::insert_text(view.page.document(), range, &written);
        self.commit(view, replacing);
        let last = Position::new(from.node, from.offset.0 + count.saturating_sub(1));
        self.land(view, last);
    }

    pub(super) fn switch_case(&mut self, view: &mut View<'_>, count: u32) {
        let from = view.cursor();
        let length = view.page.length(view.page.index_of(from.node));
        let end = Position::new(from.node, from.offset.0.saturating_add(count).min(length));
        self.change_case(view, Operator::SwitchCase, from, end);
        self.land(view, end);
    }

    pub(super) fn change_case(
        &mut self,
        view: &mut View<'_>,
        operator: Operator,
        start: Position,
        end: Position,
    ) {
        let document = view.page.document();
        let range = Selection {
            anchor: start,
            caret: end,
        };
        let replacements: Vec<TextReplacement> = document
            .selected_spans(range)
            .into_iter()
            .filter_map(|span| Some((span, document.node(span.node)?.text()?)))
            .flat_map(|(span, text)| {
                case_changes(text, span.from, span.to, operator).map(move |(from, to, text)| {
                    TextReplacement {
                        node: span.node,
                        from,
                        to,
                        text,
                    }
                })
            })
            .collect();
        let caret = Selection::at(view.cursor());
        let change = edit::replace_text(document, caret, &replacements);
        self.commit(view, change);
    }

    pub(super) fn clear_formatting(
        &mut self,
        view: &mut View<'_>,
        start: Position,
        end: Position,
        whole_paragraphs: bool,
    ) {
        let selection = Selection {
            anchor: start,
            caret: end,
        };
        let mut steps = Steps::from(view.page.document());
        steps.take(|document| {
            edit::change_formatting(document, selection, &|_, _| Marks::default())
        });
        if whole_paragraphs {
            steps.take(|document| edit::set_alignment(document, selection, Alignment::Start));
        }
        let shown = view.host.selection();
        if let Some(clearing) = steps.selecting(shown, shown) {
            self.commit(view, clearing);
        }
    }

    pub(super) fn remove_lines(&mut self, view: &mut View<'_>, first: Line, last: Line) {
        let selection = view.host.selection();
        let length = |block| view.page.length(block);
        let keeps_head = first.start > 0;
        let keeps_tail = last.end < length(last.block);
        if first.block == last.block {
            let (start, end) = (view.start_of(first), view.page.at(last.block, last.end));
            self.delete(view, start, end);
            return;
        }
        let between = |block, from, to| Selection {
            anchor: view.page.at(block, from),
            caret: view.page.at(block, to),
        };
        let mut steps = Steps::from(view.page.document());
        if keeps_tail {
            let head = between(last.block, 0, last.end);
            steps.take(|document| edit::delete_selection(document, head));
        }
        let first_whole = first.block + usize::from(keeps_head);
        let after_whole = last.block + usize::from(!keeps_tail);
        if first_whole < after_whole {
            let (from, to) = (
                view.page.at(first_whole, 0).node,
                view.page.at(after_whole - 1, 0).node,
            );
            steps.take(|document| edit::remove_blocks(document, selection, from, to));
        }
        if keeps_head {
            let tail = between(first.block, first.start, length(first.block));
            steps.take(|document| edit::delete_selection(document, tail));
        }
        let landing = Selection::at(view.start_of(first));
        if let Some(removal) = steps.selecting(selection, landing) {
            self.commit(view, removal);
        }
    }
}

fn join_following(steps: &mut Steps, from: Position) -> Option<Position> {
    let document = steps.document();
    let current = document.node(from.node)?;
    let following = document.next_block(from.node)?;
    let is_paragraph = |node: &Node| node.kind == NodeKind::Paragraph;
    if following.parent != current.parent || !is_paragraph(current) || !is_paragraph(following) {
        return None;
    }
    let text = |node: &Node| node.text().map(|text| text.as_str().to_owned());
    let (before, after) = (text(current)?, text(following)?);
    let rest = after.trim_start_matches([' ', '\t']);
    let blanks = after.chars().count() - rest.chars().count();
    let joined_at = Position::new(current.id, current.text_length());
    let gap = Selection {
        anchor: joined_at,
        caret: Position::new(following.id, u32::try_from(blanks).ok()?),
    };
    let needs_space = !before.is_empty()
        && !before.ends_with([' ', '\t'])
        && !rest.is_empty()
        && !rest.starts_with(')');
    let is_joined = steps.take(|document| edit::delete_selection(document, gap));
    if is_joined && needs_space {
        steps.take(|document| edit::insert_text(document, Selection::at(joined_at), " "));
    }
    is_joined.then_some(joined_at)
}

fn case_changes(
    text: &Text,
    from: CharOffset,
    to: CharOffset,
    operator: Operator,
) -> impl Iterator<Item = (CharOffset, CharOffset, String)> {
    let mut start = from.0;
    text.runs_between(from, to)
        .into_iter()
        .filter_map(move |run| {
            let (from, to) = (CharOffset(start), CharOffset(start + run.length));
            start = to.0;
            let before = text.slice(from, to)?;
            let after = before
                .as_str()
                .chars()
                .map(|character| changed(character, operator))
                .collect::<String>();
            (after != before.as_str()).then_some((from, to, after))
        })
}
