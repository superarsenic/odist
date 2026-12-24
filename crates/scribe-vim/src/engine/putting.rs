use super::Engine;
use crate::Direction;
use crate::mode::Mode;
use crate::registers::{Register, Shape};
use crate::steps::Steps;
use crate::view::{View, is_line_space};
use scribe_core::edit::{self, Side};
use scribe_core::{
    AnnotationSet, Content, Document, Id, Node, NodeKind, Position, Selection, TableExtent, Text,
};

impl Engine {
    pub fn held_fragments(&self) -> impl Iterator<Item = &Document> {
        self.registers.fragments()
    }

    pub(super) fn keep(
        &mut self,
        view: &mut View<'_>,
        kept: Selection,
        shape: Shape,
        extent: Option<TableExtent>,
        is_deleted: bool,
    ) {
        let value = Register {
            fragment: edit::copy_fragment(view.page.document(), kept),
            shape,
            extent,
        };
        self.registers
            .store(view.host, self.register, value, is_deleted);
    }

    pub(super) fn keep_cells(
        &mut self,
        view: &mut View<'_>,
        chosen: Selection,
        extent: TableExtent,
        is_deleted: bool,
    ) {
        let value = Register {
            fragment: edit::copy_table_part(view.page.document(), chosen, extent),
            shape: Shape::Paragraphs,
            extent: Some(extent),
        };
        self.registers
            .store(view.host, self.register, value, is_deleted);
    }

    pub(super) fn put(&mut self, view: &mut View<'_>, direction: Direction, count: u32) {
        let Some(register) = self.registers.to_put(view.host, self.register) else {
            return;
        };
        let from = view.cursor();
        let is_in_table = view.page.document().table_at(from.node).is_some();
        if is_in_table {
            if let Some(extent @ (TableExtent::Row | TableExtent::Column)) = register.extent {
                self.put_table_part(view, &register, extent, direction, count);
                return;
            }
            if register.holds_one_cell() {
                self.put_characters(view, &register, direction, count);
                return;
            }
            if register.holds_only_a_table() {
                self.put_cells(view, &register);
                return;
            }
        }
        match register.shape {
            Shape::Lines => self.put_lines(view, &register, direction, count),
            Shape::Paragraphs => self.put_paragraphs(view, &register, direction, count),
            Shape::Characters => self.put_characters(view, &register, direction, count),
        }
    }

    pub(super) fn put_over_selection(&mut self, view: &mut View<'_>) {
        let name = self.register.take();
        let Some(register) = self.registers.to_put(view.host, name) else {
            return;
        };
        let over = view.host.selection();
        let replaces_cells = self.mode == Mode::VisualCells;
        self.enter(Mode::Normal);
        if replaces_cells {
            self.keep_cells(view, over, TableExtent::Cell, true);
        } else {
            self.keep(view, over, Shape::Characters, None, true);
        }
        let putting = edit::paste_fragment(view.page.document(), over, &register.fragment);
        self.commit(view, putting);
        let end = view.before(view.cursor());
        self.land(view, end);
    }

    fn put_table_part(
        &mut self,
        view: &mut View<'_>,
        register: &Register,
        extent: TableExtent,
        direction: Direction,
        count: u32,
    ) {
        let from = view.cursor();
        let mut steps = Steps::from(view.page.document());
        let mut end = from;
        for index in 0..count {
            let side = if direction.is_forward() || index > 0 {
                Side::After
            } else {
                Side::Before
            };
            steps.take(|document| {
                let at = Selection::at(end);
                edit::insert_table_part(document, at, &register.fragment, extent, side)
            });
            end = steps.caret().unwrap_or(end);
        }
        if let Some(putting) = steps.selecting(Selection::at(from), Selection::at(end)) {
            self.commit(view, putting);
            self.clamp(view);
        }
    }

    fn put_cells(&mut self, view: &mut View<'_>, register: &Register) {
        let at = Selection::at(view.cursor());
        let putting = edit::paste_fragment(view.page.document(), at, &register.fragment);
        self.commit(view, putting);
        self.clamp(view);
    }

    fn put_characters(
        &mut self,
        view: &mut View<'_>,
        register: &Register,
        direction: Direction,
        count: u32,
    ) {
        let from = view.cursor();
        let at = if direction.is_forward() {
            view.after(from)
        } else {
            from
        };
        let mut steps = Steps::from(view.page.document());
        let mut end = at;
        for _ in 0..count {
            end = pasted(&mut steps, end, register);
        }
        let Some(putting) = steps.selecting(Selection::at(from), Selection::at(end)) else {
            return;
        };
        if self.commit(view, putting).is_none() {
            return;
        }
        let holds_container = register.fragment.blocks().any(|node| node.parent.is_some());
        let landing = if end.node == at.node {
            view.before(end)
        } else if holds_container || !view.page.holds(at.node) {
            end
        } else {
            at
        };
        self.land(view, landing);
    }

    fn put_lines(
        &mut self,
        view: &mut View<'_>,
        register: &Register,
        direction: Direction,
        count: u32,
    ) {
        let from = view.cursor();
        let line = view.line_at(from);
        let offset = if direction.is_forward() {
            line.end
        } else {
            line.start
        };
        let around = view.page.characters(line.block);
        let before = (offset as usize)
            .checked_sub(1)
            .and_then(|at| around.get(at));
        let leads_with_space = before.is_some_and(|before| !is_line_space(*before));
        let is_followed = (offset as usize) < around.len();
        let mut end = Position::new(from.node, offset);
        let mut steps = Steps::from(view.page.document());
        if leads_with_space {
            end = spaced(&mut steps, end);
        }
        let landing = end;
        for index in 0..count {
            if index > 0 && !register.ends_with_space() {
                end = spaced(&mut steps, end);
            }
            end = pasted(&mut steps, end, register);
        }
        if is_followed && !register.ends_with_space() {
            end = spaced(&mut steps, end);
        }
        if let Some(putting) = steps.selecting(Selection::at(from), Selection::at(end)) {
            self.commit(view, putting);
            self.land(view, landing);
        }
    }

    fn put_paragraphs(
        &mut self,
        view: &mut View<'_>,
        register: &Register,
        direction: Direction,
        count: u32,
    ) {
        let from = view.cursor();
        let document = view.page.document();
        let index = view.page.index_of(from.node) + usize::from(direction.is_forward());
        let above = if direction.is_forward() {
            Some(from.node)
        } else {
            document.previous_block(from.node).map(|node| node.id)
        };
        let fragment = &register.fragment;
        let holds_only_paragraphs = fragment.roots().len() == fragment.node_count();
        let mut steps = Steps::from(document);
        for _ in 0..count {
            let blocks: Vec<Node> = if holds_only_paragraphs {
                fragment.blocks().map(|node| with_new_id(node)).collect()
            } else {
                vec![emptied(fragment)]
            };
            let first = blocks.first().map_or(from.node, |node| node.id);
            steps
                .take(|document| edit::insert_blocks(document, Selection::at(from), above, blocks));
            if !holds_only_paragraphs {
                pasted(&mut steps, Position::new(first, 0), register);
            }
        }
        if let Some(putting) = steps.selecting(Selection::at(from), Selection::at(from)) {
            self.commit(view, putting);
            let position = view.first_text_of_block(index);
            self.land(view, position);
        }
    }
}

fn with_new_id(node: &Node) -> Node {
    Node {
        id: Id::generate(),
        ..node.clone()
    }
}

fn emptied(fragment: &Document) -> Node {
    let first = fragment
        .first_block()
        .filter(|node| node.parent.is_none() && node.kind == NodeKind::Paragraph);
    match first {
        Some(first) => Node {
            content: Content::Text(Text::default()),
            annotations: AnnotationSet::default(),
            ..with_new_id(first)
        },
        None => Node::paragraph(Text::default()),
    }
}

fn pasted(steps: &mut Steps, at: Position, register: &Register) -> Position {
    steps.take(|document| edit::paste_fragment(document, Selection::at(at), &register.fragment));
    steps.caret().unwrap_or(at)
}

fn spaced(steps: &mut Steps, at: Position) -> Position {
    steps.take(|document| edit::insert_text(document, Selection::at(at), " "));
    steps.caret().unwrap_or(at)
}
