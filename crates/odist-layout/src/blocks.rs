use crate::background::Finished;
use crate::boxes::{Area, BOX_MARGIN, Framing, Labels};
use crate::changes::{Changes, Extent};
use crate::contents_block::is_contents;
use crate::flow::{Content, Edge, Flow, Key, Leaf, LineMark, Lines, Part, Unit, on_grid};
use crate::footnotes::{Counted, NOTES_GAP, holds_marks};
use crate::grid::{CellFrame, Grid, share_above};
use crate::picture::{Surroundings, has_pictures_in_text, is_picture, tallest_in_text};
use crate::sheet::Columns;
use crate::stack::{Count, Stack};
use crate::turned::{TurnedText, Turning, write_turned};
use crate::units::layout_units;
use crate::written::{Room, Shape, Source, WrittenParagraph, is_caption};
use odist_core::style::ParagraphLook;
use odist_core::{
    CharOffset, Document, Headings, Id, IdMap, Look, Marks, Node, NodeKind, NotePlace, Numbers,
    ParagraphBreak, ResolvedStyles, TextDirection,
};
use odist_text::Typesetter;
use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const FEW_ITEMS: usize = 8;

#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub(crate) styles: Arc<ResolvedStyles>,
    pub(crate) columns: Columns,
    pub(crate) break_height: f32,
    pub(crate) gap_above_notes: f32,
    pub(crate) longest_turned_line: f32,
    pub(crate) column_height: Option<f32>,
    pub(crate) epoch: u64,
    pub(crate) entries: Arc<Headings>,
}

#[derive(Clone, Debug)]
pub(crate) struct LaidOut {
    pub(crate) node: Arc<Node>,
    pub(crate) counted: Counted,
    pub(crate) epoch: u64,
    pub(crate) room: Room,
    pub(crate) written: Arc<WrittenParagraph>,
}

#[derive(Debug)]
enum Body {
    Text(Option<LaidOut>),
    Stack(Stack),
    Row(Stack),
    Table(Box<Grid>),
}

impl Body {
    fn empty(kind: &NodeKind, is_container: bool) -> Self {
        match kind {
            NodeKind::Table => Self::Table(Box::default()),
            NodeKind::Row => Self::Row(Stack::default()),
            _ if is_container => Self::Stack(Stack::default()),
            _ => Self::Text(None),
        }
    }

    fn children(&self) -> Option<&Stack> {
        match self {
            Self::Text(_) => None,
            Self::Stack(children) | Self::Row(children) => Some(children),
            Self::Table(grid) => Some(&grid.rows),
        }
    }

    fn children_mut(&mut self) -> Option<&mut Stack> {
        match self {
            Self::Text(_) => None,
            Self::Stack(children) | Self::Row(children) => Some(children),
            Self::Table(grid) => Some(&mut grid.rows),
        }
    }
}

#[derive(Debug)]
struct Block {
    node: Arc<Node>,
    counted: Counted,
    parent: Option<Id>,
    depth: u32,
    shape: Shape,
    area: Area,
    framing: Option<Box<Framing>>,
    cell: Option<Box<CellFrame>>,
    break_before: Option<ParagraphBreak>,
    above: f32,
    below: f32,
    height: f32,
    count: Count,
    body: Body,
}

impl Block {
    fn fits(&self, laid_out: &LaidOut, settings: &Settings) -> bool {
        laid_out.epoch == settings.epoch
            && laid_out.room.lays_out_like(&self.area.room)
            && Arc::ptr_eq(&laid_out.node, &self.node)
            && laid_out.counted == self.counted
            && laid_out.written.lists(&settings.entries)
            && matches!(self.body, Body::Text(_))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Neighbours {
    hides_space_before: bool,
    hides_space_after: bool,
    is_first_item: bool,
    caption: Option<Id>,
    is_below_picture: bool,
}

pub(crate) struct Blocks {
    blocks: IdMap<Block>,
    root: Stack,
    unsettled: BTreeSet<(Reverse<u32>, Option<Id>)>,
    contents: BTreeSet<Id>,
    stale: IdMap<()>,
    with_pictures: IdMap<()>,
    flow: Option<Flow>,
    restructured: BTreeSet<Id>,
    touched: Vec<Id>,
    regridded: BTreeSet<Id>,
    cells_read: Cell<u64>,
    cells_placed: Cell<u64>,
    cells_seen: Cell<u64>,
    labels: Labels,
    plain: Arc<Marks>,
    rows_measured: u64,
    has_notes_at_foot: bool,
    marked: IdMap<()>,
    marks_in_rows: IdMap<BTreeMap<usize, Vec<Id>>>,
    most_columns: Cell<Option<u8>>,
    has_new_stale: bool,
}

impl Blocks {
    pub(crate) fn new(typesetter: Typesetter) -> Self {
        Self {
            blocks: IdMap::default(),
            root: Stack::default(),
            unsettled: BTreeSet::new(),
            contents: BTreeSet::new(),
            stale: IdMap::default(),
            with_pictures: IdMap::default(),
            flow: None,
            restructured: BTreeSet::new(),
            touched: Vec::new(),
            regridded: BTreeSet::new(),
            cells_read: Cell::new(0),
            cells_placed: Cell::new(0),
            cells_seen: Cell::new(0),
            labels: Labels::new(typesetter),
            plain: Arc::default(),
            rows_measured: 0,
            has_notes_at_foot: false,
            marked: IdMap::default(),
            marks_in_rows: IdMap::default(),
            most_columns: Cell::new(None),
            has_new_stale: false,
        }
    }

    pub(crate) fn update(&mut self, document: &Document, changes: &Changes, settings: &Settings) {
        match &changes.0 {
            Extent::Known { nodes, parents, .. } => {
                for parent in parents {
                    self.read_children(document, *parent, settings);
                }
                for id in nodes.iter().chain(parents.iter().flatten()) {
                    self.refresh(document, *id, settings);
                }
                self.read_changed_tables(document, nodes, parents, settings);
            }
            Extent::Unknown => {
                let is_new = self.blocks.is_empty();
                self.blocks.reserve(document.block_count());
                self.stale.reserve(document.block_count());
                if is_new {
                    self.read_children(document, None, settings);
                } else {
                    self.read_everything(document, None, settings);
                    self.read_tables(document, settings);
                }
            }
        }
    }

    fn read_changed_tables(
        &mut self,
        document: &Document,
        nodes: &BTreeSet<Id>,
        parents: &BTreeSet<Option<Id>>,
        settings: &Settings,
    ) {
        let mut tables = BTreeSet::new();
        for id in nodes.iter().chain(parents.iter().flatten()) {
            match self.blocks.get(id).map(|block| &block.body) {
                Some(Body::Table(_)) => {
                    tables.insert(*id);
                }
                Some(Body::Row(_)) => tables.extend(self.parent_of(*id)),
                Some(Body::Stack(_)) if self.cell_frame(*id).is_some() => {
                    let table = self.parent_of(*id).and_then(|row| self.parent_of(row));
                    let table = table.filter(|table| !self.is_grid_current(document, *table));
                    tables.extend(table);
                }
                _ => {}
            }
        }
        for table in tables {
            self.read_table(document, table, settings);
        }
        for id in nodes {
            if let Some(frame) = self.new_frame(document, *id, settings) {
                self.set_frame(*id, frame, false, settings);
            }
        }
    }

    pub(crate) fn read_tables(&mut self, document: &Document, settings: &Settings) {
        let is_table = |(id, block): (&Id, &Block)| match block.body {
            Body::Table(_) => Some((block.depth, *id)),
            _ => None,
        };
        let mut tables: Vec<(u32, Id)> = self.blocks.iter().filter_map(is_table).collect();
        tables.sort_unstable();
        for (_, table) in tables {
            self.read_table(document, table, settings);
        }
    }

    fn is_grid_current(&self, document: &Document, table: Id) -> bool {
        let known = document.table(table);
        self.grid(table)
            .zip(known)
            .is_some_and(|(grid, known)| grid.is_of(&known))
    }

    fn read_table(&mut self, document: &Document, id: Id, settings: &Settings) {
        let Some(has_new_columns) = self.read_grid(document, id) else {
            return;
        };
        let Some(table) = document.table(id) else {
            return;
        };
        let look = document.table_look(&table, settings.styles.tables());
        for cell in table.cells() {
            let frame = CellFrame::of(&look, cell);
            let is_turned = self.is_turned_cell(cell.id);
            self.set_frame(cell.id, frame, has_new_columns || is_turned, settings);
        }
    }

    fn has_no_grid(&self, table: Id) -> bool {
        self.grid(table).is_some_and(|grid| grid.table.is_none())
    }

    fn read_grid(&mut self, document: &Document, id: Id) -> Option<bool> {
        let (table, node) = (document.table(id)?, document.node(id)?);
        let block = self.blocks.get_mut(&id)?;
        let Body::Table(grid) = &mut block.body else {
            return None;
        };
        let has_new_columns = grid.read(document, node, table);
        self.unsettled.insert((Reverse(block.depth + 1), Some(id)));
        if self.flow.is_some() {
            self.restructured.insert(id);
            self.regridded.insert(id);
        }
        Some(has_new_columns)
    }

    fn new_frame(&self, document: &Document, id: Id, settings: &Settings) -> Option<CellFrame> {
        self.cell_frame(id)?;
        self.frame_of(document, id, settings)
    }

    fn frame_of(&self, document: &Document, id: Id, settings: &Settings) -> Option<CellFrame> {
        let table = document.table(self.parent_of(self.parent_of(id)?)?)?;
        let look = document.table_look(&table, settings.styles.tables());
        Some(CellFrame::of(&look, table.cell(id)?))
    }

    fn set_frame(&mut self, id: Id, frame: CellFrame, is_moved: bool, settings: &Settings) {
        let Some(block) = self.blocks.get_mut(&id) else {
            return;
        };
        if is_moved || block.cell.as_deref() != Some(&frame) {
            block.cell = Some(Box::new(frame));
            self.measure(id, 0, settings);
        }
    }

    fn read_everything(&mut self, document: &Document, parent: Option<Id>, settings: &Settings) {
        self.read_children(document, parent, settings);
        for id in document.siblings(parent) {
            self.refresh(document, *id, settings);
            if self.stack(Some(*id)).is_some() {
                self.read_everything(document, Some(*id), settings);
            }
        }
    }

    pub(crate) fn first_missed_change(
        &self,
        document: &Document,
        parent: Option<Id>,
    ) -> Option<Id> {
        let children = document.siblings(parent);
        let known = self.stack(parent).map_or(&[][..], Stack::children);
        if known != children {
            return Some(parent.unwrap_or(Id::NIL));
        }
        children.iter().copied().find_map(|id| {
            let node = document.node(id)?;
            let is_same = self.blocks.get(&id).is_some_and(|block| {
                block.parent == parent && (Arc::ptr_eq(&block.node, node) || *block.node == **node)
            });
            if is_same {
                self.first_missed_change(document, Some(id))
            } else {
                Some(id)
            }
        })
    }

    fn read_children(&mut self, document: &Document, parent: Option<Id>, settings: &Settings) {
        let depth = match parent {
            Some(id) => match self.blocks.get(&id) {
                Some(block) => block.depth + 1,
                None => return,
            },
            None => 0,
        };
        if let Some(table) = parent.filter(|parent| self.has_no_grid(*parent)) {
            self.read_grid(document, table);
        }
        let children = document.siblings(parent);
        let Some(stack) = self.stack_mut(parent) else {
            return;
        };
        if stack.children() == children {
            return;
        }
        let replaced = stack.replace(children);
        let first = replaced.added.start;
        let after = replaced.added.end;
        if parent.is_none() {
            self.most_columns.set(None);
            self.replace_items(
                document,
                &replaced.removed,
                &children[first..],
                after - first,
            );
        }
        for child in &children[replaced.added.clone()] {
            self.introduce(document, *child, (parent, depth), settings);
        }
        for index in replaced.added {
            let height = self.read_added(document, children[index], (depth, index), settings);
            let count = self.count_of(children[index]);
            if let Some(stack) = self.stack_mut(parent) {
                stack.set_height(index, height);
                stack.set_count(index, count);
            }
        }
        for id in replaced.removed {
            self.forget(document, id);
        }
        if let Some(parent) = parent {
            self.restructured.insert(parent);
            if self.is_turned_cell(parent) || self.may_turn(parent) {
                self.measure(parent, 0, settings);
                self.mark_cell_stale(parent);
            }
        }
        let last = children.len().saturating_sub(1);
        let mut beside = [0, first.saturating_sub(1), after, last];
        beside.sort_unstable();
        for (place, index) in beside.into_iter().enumerate() {
            let is_known = place > 0 && beside[place - 1] == index;
            if let Some(&id) = children.get(index).filter(|_| !is_known) {
                self.measure(id, index, settings);
            }
        }
        self.unsettled.insert((Reverse(depth), parent));
    }

    fn introduce(
        &mut self,
        document: &Document,
        id: Id,
        (parent, depth): (Option<Id>, u32),
        settings: &Settings,
    ) {
        let Some(node) = document.node(id) else {
            return;
        };
        if let Some(block) = self.blocks.get_mut(&id) {
            block.parent = parent;
            block.depth = depth;
        } else {
            let body = Body::empty(&node.kind, node.is_container());
            let block = Block {
                node: node.clone(),
                counted: Counted::default(),
                parent,
                depth,
                shape: Shape::default(),
                area: self.item_area(1, settings),
                framing: None,
                cell: None,
                break_before: None,
                above: 0.0,
                below: 0.0,
                height: 0.0,
                count: Count::default(),
                body,
            };
            if is_contents(&block.node) {
                self.contents.insert(id);
            }
            self.blocks.insert(id, block);
        }
    }

    fn read_added(
        &mut self,
        document: &Document,
        id: Id,
        (depth, index): (u32, usize),
        settings: &Settings,
    ) -> f32 {
        let Some(node) = document.node(id) else {
            return 0.0;
        };
        let frame = (node.kind == NodeKind::Cell)
            .then(|| self.frame_of(document, id, settings))
            .flatten();
        if let Some(block) = self.blocks.get_mut(&id) {
            block.cell = frame.map(Box::new);
        }
        self.measure(id, index, settings);
        if node.is_container() {
            self.read_children(document, Some(id), settings);
            self.lower_descendants(id, depth);
        }
        self.blocks.get(&id).map_or(0.0, |block| block.height)
    }

    fn lower_descendants(&mut self, id: Id, depth: u32) {
        let children: Vec<Id> = self
            .stack(Some(id))
            .map_or(&[][..], Stack::children)
            .to_vec();
        for child in children {
            let moved = self.blocks.get_mut(&child).is_some_and(|block| {
                let moved = block.depth != depth + 1;
                block.depth = depth + 1;
                moved
            });
            if moved {
                self.lower_descendants(child, depth + 1);
            }
        }
        self.unsettled.insert((Reverse(depth + 1), Some(id)));
    }

    fn forget(&mut self, document: &Document, id: Id) {
        if document.node(id).is_some() {
            return;
        }
        self.stale.remove(&id);
        self.with_pictures.remove(&id);
        self.marked.remove(&id);
        self.contents.remove(&id);
        let removed = self.blocks.remove(&id);
        if let Some(stack) = removed.as_ref().and_then(|block| block.body.children()) {
            for child in stack.children() {
                self.forget(document, *child);
            }
        }
    }

    fn refresh(&mut self, document: &Document, id: Id, settings: &Settings) {
        let (Some(node), Some(block)) = (document.node(id), self.blocks.get_mut(&id)) else {
            return;
        };
        if Arc::ptr_eq(&block.node, node) {
            return;
        }
        let was_in_list = block.node.list().is_some();
        let was_picture = is_picture(&block.node);
        let parent = block.parent;
        block.node = node.clone();
        self.measure(id, usize::MAX, settings);
        if was_in_list != node.list().is_some() || was_picture != is_picture(node) {
            for (index, beside) in self.beside(id, parent, usize::MAX) {
                self.measure(beside, index, settings);
            }
        }
    }

    fn beside(&self, id: Id, parent: Option<Id>, likely_index: usize) -> Vec<(usize, Id)> {
        let Some(stack) = self.stack(parent) else {
            return Vec::new();
        };
        let index = stack.index_of(id, likely_index);
        let indexes = index.map(|index| [index.checked_sub(1), Some(index + 1)]);
        let indexes = indexes.into_iter().flatten().flatten();
        indexes
            .filter_map(|index| Some((index, *stack.children().get(index)?)))
            .collect()
    }

    fn is_in_list(&self, id: Id) -> bool {
        self.is_text(id) && self.node(id).is_some_and(|node| node.list().is_some())
    }

    pub(crate) fn counted(&self, id: Id) -> Counted {
        let block = self.blocks.get(&id);
        block.map_or_else(Counted::default, |block| block.counted.clone())
    }

    pub(crate) fn with_other_number(
        &self,
        id: Id,
        settings: &Settings,
    ) -> Option<Arc<WrittenParagraph>> {
        let block = self.blocks.get(&id)?;
        let Body::Text(Some(laid_out)) = &block.body else {
            return None;
        };
        let numbered = LaidOut {
            counted: block.counted.clone(),
            ..laid_out.clone()
        };
        let is_usable = laid_out.counted != block.counted
            && laid_out.counted.marks == block.counted.marks
            && block.area.room.turned.is_none()
            && laid_out.written.insertion().is_none()
            && block.fits(&numbered, settings);
        is_usable.then_some(numbered.written)
    }

    pub(crate) fn is_marked(&self, id: Id) -> bool {
        self.marked.contains_key(&id)
    }

    pub(crate) fn renumber(&mut self, changed: Vec<Id>, document: &Document, numbers: &Numbers) {
        for id in changed {
            let Some(node) = document.node(id) else {
                continue;
            };
            let counted = Counted::of(document, numbers, node);
            let Some(block) = self.blocks.get_mut(&id) else {
                continue;
            };
            if block.counted != counted {
                if counted.marks.is_empty() {
                    self.marked.remove(&id);
                } else {
                    self.marked.insert(id, ());
                }
                block.counted = counted;
                self.mark_stale(id);
                self.touch(id);
            }
        }
    }

    pub(crate) fn renumber_everything(&mut self, document: &Document, numbers: &Numbers) {
        let mut changed = Vec::new();
        for (id, block) in &self.blocks {
            let node = &block.node;
            if node.kind == NodeKind::Footnote {
                changed.extend(document.first_block_within(*id).map(|first| first.id));
            }
            let is_numbered = node.list().is_some() || holds_marks(node);
            if is_numbered || block.counted != Counted::default() {
                changed.push(*id);
            }
        }
        self.renumber(changed, document, numbers);
    }

    fn replace_items(
        &mut self,
        document: &Document,
        removed: &[Id],
        from_first: &[Id],
        added: usize,
    ) {
        let Some(mut flow) = self.flow.take() else {
            return;
        };
        let start_of = |id: Id| {
            if self.flow_leaves_out(document, id) {
                return None;
            }
            let is_container = self.stack(Some(id)).is_some();
            flow.position(start_key(id, is_container))
        };
        let end = from_first
            .get(added)
            .and_then(|id| start_of(*id))
            .unwrap_or(flow.len());
        let start = removed.first().and_then(|id| start_of(*id)).unwrap_or(end);
        let mut keys = Vec::with_capacity(added);
        for &id in &from_first[..added] {
            if self.flow_leaves_out(document, id) {
                self.restructured.insert(id);
                continue;
            }
            let is_container = document.node(id).is_some_and(|node| node.is_container());
            keys.push(start_key(id, is_container));
            if is_container {
                keys.push(Key {
                    id,
                    part: Part::End,
                });
                self.restructured.insert(id);
            }
        }
        flow.splice(start..end, &keys);
        self.flow = Some(flow);
    }

    fn item_area(&self, columns: u8, settings: &Settings) -> Area {
        Area {
            left: 0.0,
            columns,
            room: Room {
                turned: None,
                tallest_picture: None,
                is_in_note: false,
                width: settings.columns.width(columns),
                text: self.plain.clone(),
            },
            boxed: self.plain.clone(),
            emphasis: Look::default(),
        }
    }

    fn neighbours(
        &self,
        id: Id,
        likely_index: usize,
        parent: Option<&Block>,
        styles: &ResolvedStyles,
    ) -> Neighbours {
        let is_first = |stack: &Stack| stack.children().first() == Some(&id);
        let mut neighbours = match parent.map(|parent| (parent, &parent.body)) {
            None => Neighbours {
                is_first_item: is_first(&self.root),
                ..Neighbours::default()
            },
            Some((parent, Body::Stack(stack)))
                if parent.framing.is_some() || parent.cell.is_some() =>
            {
                Neighbours {
                    hides_space_before: is_first(stack),
                    hides_space_after: stack.children().last() == Some(&id),
                    ..Neighbours::default()
                }
            }
            Some(_) => Neighbours::default(),
        };
        if self.is_in_list(id) {
            let holder = self.parent_of(id);
            let index = self
                .stack(holder)
                .and_then(|stack| stack.index_of(id, likely_index));
            for (beside_index, beside) in self.beside(id, holder, index.unwrap_or(usize::MAX)) {
                if !self.is_in_list(beside) {
                    continue;
                }
                if Some(beside_index) < index {
                    neighbours.hides_space_before = true;
                } else {
                    neighbours.hides_space_after = true;
                }
            }
        }
        let is_shown_picture = self.is_picture(id);
        if is_shown_picture || self.is_joined_caption(id, styles) {
            let holder = self.parent_of(id);
            let index = self
                .stack(holder)
                .and_then(|stack| stack.index_of(id, likely_index));
            for (beside_index, beside) in self.beside(id, holder, index.unwrap_or(usize::MAX)) {
                let is_above = Some(beside_index) < index;
                if is_shown_picture && !is_above && self.is_joined_caption(beside, styles) {
                    neighbours.caption = Some(beside);
                }
                neighbours.is_below_picture |=
                    !is_shown_picture && is_above && self.is_picture(beside);
            }
        }
        neighbours
    }

    fn measure(&mut self, id: Id, likely_index: usize, settings: &Settings) {
        self.measure_tree(id, likely_index, settings, false);
    }

    fn measure_tree(&mut self, id: Id, likely_index: usize, settings: &Settings, everything: bool) {
        let Some(block) = self.blocks.get(&id) else {
            return;
        };
        let parent = block.parent.and_then(|parent| self.blocks.get(&parent));
        let neighbours = self.neighbours(id, likely_index, parent, &settings.styles);
        let styles = &settings.styles;
        let node = block.node.clone();
        let look = (!node.is_container()).then(|| styles.paragraph_of(&node));
        let outer = if let Some(cell) = &block.cell {
            self.cell_area(id, block, cell, settings)
        } else if let Some(parent) = parent {
            parent.area.clone()
        } else {
            let own = match &look {
                Some(look) => Some(look.columns).filter(|&columns| columns > 0),
                None if self.has_notes_at_foot && node.kind == NodeKind::Notes => Some(1),
                None => node.columns(),
            };
            self.item_area(own.unwrap_or(settings.columns.usual), settings)
        };
        let mut outer = outer;
        let has_pictures = is_picture(&node) || has_pictures_in_text(&node);
        if has_pictures {
            self.with_pictures.insert(id, ());
        } else {
            self.with_pictures.remove(&id);
        }
        if let Some(look) = look.as_deref().filter(|_| has_pictures) {
            outer.room.tallest_picture =
                self.tallest_picture(look, neighbours, (&outer, parent.is_some()), settings);
            if !is_picture(&node) {
                let tallest = outer.room.tallest_picture;
                outer.room.tallest_picture =
                    tallest.map(|tallest| tallest_in_text(styles, tallest));
            }
        }
        let mut shape = look.map_or_else(Shape::default, |look| {
            Shape::of(styles, &look, &node, &outer.room)
        });
        shape.has_caption = neighbours.caption.is_some();
        shape.is_below_picture = neighbours.is_below_picture;
        if neighbours.hides_space_before {
            shape.space_before = 0.0;
        }
        if neighbours.hides_space_after {
            shape.space_after = 0.0;
        }
        outer.room.is_in_note |= node.kind == NodeKind::Footnote;
        let (framing, area) = if node.is_framed() {
            let (framing, inside) = Framing::around(styles, &node, &outer, &mut self.labels);
            (Some(Box::new(framing)), inside)
        } else {
            (None, outer)
        };
        let Some(block) = self.blocks.get_mut(&id) else {
            return;
        };
        let is_item = block.parent.is_none() && !neighbours.is_first_item;
        block.break_before = is_item
            .then(|| break_of(&node, shape.starts_page))
            .flatten();
        let break_height = block.break_before.map_or(0.0, |_| settings.break_height);
        (block.above, block.below) = match &framing {
            Some(framing) => (
                break_height + framing.spacing.margin + framing.height_above_text(),
                framing.spacing.padding + framing.spacing.margin,
            ),
            None => match (&block.body, &block.cell) {
                (Body::Table(_), _) => (break_height + BOX_MARGIN, BOX_MARGIN),
                (_, Some(cell)) => (cell.padding.top, cell.padding.bottom),
                _ if node.kind == NodeKind::Notes => (settings.gap_above_notes, 0.0),
                _ => (break_height, 0.0),
            },
        };
        let has_new_area = !block.area.is_same(&area);
        if block.cell.is_some()
            && let Body::Stack(stack) = &mut block.body
        {
            let is_turned = area.room.turned.is_some();
            if stack.is_beside() != is_turned {
                stack.lay_beside(is_turned);
                self.unsettled.insert((Reverse(block.depth + 1), Some(id)));
            }
        }
        if block.area.columns != area.columns {
            self.most_columns.set(None);
        }
        let was_below_picture = block.shape.is_below_picture;
        let former_height = block.height;
        block.shape = shape;
        block.area = area;
        block.framing = framing;
        let mut children = Vec::new();
        let mut stale = false;
        let height = match &block.body {
            Body::Text(laid_out) => {
                let is_current = laid_out.as_ref().is_some_and(|laid_out| {
                    Arc::ptr_eq(&laid_out.node, &block.node)
                        && laid_out.counted == block.counted
                        && laid_out.room.lays_out_like(&block.area.room)
                });
                if everything || !is_current {
                    stale = true;
                }
                text_height(&shape, laid_out.as_ref())
            }
            Body::Stack(stack) | Body::Row(stack) => {
                if everything || has_new_area {
                    children = stack.children().to_vec();
                }
                stack.height() as f32
            }
            Body::Table(grid) => {
                if everything || has_new_area {
                    children = grid.rows.children().to_vec();
                }
                grid.rows.height() as f32
            }
        };
        let height = block.above + height + block.below;
        if stale {
            self.go_stale(id);
        }
        if !self.is_row(Some(id)) {
            self.set_height(id, height, likely_index);
            self.touch(id);
        }
        self.count_lines(id, likely_index);
        for (index, child) in children.into_iter().enumerate() {
            self.measure_tree(child, index, settings, everything);
        }
        let has_changed = height != former_height || was_below_picture != shape.is_below_picture;
        if has_changed && (was_below_picture || shape.is_below_picture) {
            self.measure_picture_above(id, likely_index, settings);
        }
    }

    fn is_picture(&self, id: Id) -> bool {
        self.node(id).is_some_and(|node| is_picture(node))
    }

    fn is_joined_caption(&self, id: Id, styles: &ResolvedStyles) -> bool {
        let Some(block) = self.blocks.get(&id) else {
            return false;
        };
        let node = &block.node;
        let starts_part = || {
            block.parent.is_none()
                && (node.own_break().is_some() || styles.paragraph_of(node).starts_page)
        };
        matches!(block.body, Body::Text(_))
            && is_caption(styles, node)
            && !is_picture(node)
            && !starts_part()
    }

    fn measure_picture_above(&mut self, caption: Id, likely_index: usize, settings: &Settings) {
        let beside = self.beside(caption, self.parent_of(caption), likely_index);
        let above = beside.first().copied();
        let above = above.filter(|(_, id)| self.is_picture(*id));
        if let Some((index, id)) = above {
            self.measure(id, index, settings);
        }
    }

    fn tallest_picture(
        &self,
        look: &ParagraphLook,
        neighbours: Neighbours,
        (area, is_inside_a_frame): (&Area, bool),
        settings: &Settings,
    ) -> Option<f32> {
        let column_height = settings
            .column_height
            .filter(|_| area.room.turned.is_none())?;
        let space = |length: f64, is_hidden: bool| {
            if is_hidden { 0.0 } else { layout_units(length) }
        };
        let surroundings = Surroundings {
            spaces: space(look.space_before, neighbours.hides_space_before)
                + space(look.space_after, neighbours.hides_space_after),
            caption: neighbours.caption.map_or(0.0, |id| self.height_of(id)),
            is_inside_a_frame,
        };
        Some(surroundings.tallest_picture(&settings.styles, column_height))
    }

    pub(crate) fn holds_pictures(&self) -> bool {
        !self.with_pictures.is_empty()
    }

    pub(crate) fn stale_pictures_with_captions(&self) -> Vec<Id> {
        let has_caption = |id: &Id| {
            let block = self.blocks.get(id);
            self.is_stale(*id) && block.is_some_and(|block| block.shape.has_caption)
        };
        let pictures = self.with_pictures.keys().copied();
        pictures.filter(has_caption).collect()
    }

    pub(crate) fn measure_pictures(&mut self, settings: &Settings) {
        let pictures: Vec<Id> = self.with_pictures.keys().copied().collect();
        for picture in pictures {
            self.measure(picture, usize::MAX, settings);
        }
    }

    pub(crate) fn break_before(&self, item: Id) -> Option<ParagraphBreak> {
        self.blocks.get(&item)?.break_before
    }

    fn touch(&mut self, id: Id) {
        if self.flow.is_some() {
            self.touched.push(id);
        }
    }

    fn item_holding(&self, id: Id) -> Option<Id> {
        let mut item = id;
        while let Some(parent) = self.blocks.get(&item)?.parent {
            item = parent;
        }
        Some(item)
    }

    pub(crate) fn unit_index(&self, id: Id) -> Option<usize> {
        self.flow()?.position(self.first_key_of(id)?)
    }

    pub(crate) fn has_contents(&self) -> bool {
        !self.contents.is_empty()
    }

    pub(crate) fn lists_project(&self) -> bool {
        let mut contents = self.contents.iter().filter_map(|id| self.blocks.get(id));
        contents.any(|block| block.node.lists_project())
    }

    pub(crate) fn numbers_project(&self) -> bool {
        let mut contents = self.contents.iter().filter_map(|id| self.blocks.get(id));
        contents.any(|block| block.node.lists_project() && block.node.shows_page_numbers())
    }

    pub(crate) fn mark_contents_stale(&mut self) {
        let contents: Vec<Id> = self.contents.iter().copied().collect();
        for id in contents {
            self.mark_stale(id);
        }
    }

    pub(crate) fn mark_stale(&mut self, id: Id) {
        if self.is_text(id) {
            self.go_stale(id);
        }
    }

    fn go_stale(&mut self, id: Id) {
        self.stale.insert(id, ());
        self.has_new_stale = true;
        if let Some(cell) = self.turned_cell_of(id) {
            self.mark_cell_stale(cell);
        }
    }

    fn mark_cell_stale(&mut self, cell: Id) {
        let children = self.stack(Some(cell)).map_or(&[][..], Stack::children);
        let texts = children.iter().filter(|child| self.is_text(**child));
        let texts: Vec<Id> = texts.copied().collect();
        self.stale.extend(texts.into_iter().map(|id| (id, ())));
        self.has_new_stale = true;
    }

    fn may_turn(&self, cell: Id) -> bool {
        let block = self.blocks.get(&cell);
        block.is_some_and(|block| {
            block.cell.is_some() && block.node.text_direction() != TextDirection::Across
        })
    }

    pub(crate) fn measure_turned_cells(&mut self, settings: &Settings) {
        let is_turned = |id: &Id| self.is_turned_cell(*id);
        let cells: Vec<Id> = self.blocks.keys().copied().filter(is_turned).collect();
        for cell in cells {
            self.measure(cell, 0, settings);
        }
    }

    pub(crate) fn mark_all_stale(&mut self, settings: &Settings) {
        self.labels.forget();
        let items = self.root.children().to_vec();
        for (index, id) in items.into_iter().enumerate() {
            self.measure_tree(id, index, settings, true);
        }
    }

    pub(crate) fn flow_in_pages(&mut self, in_pages: bool, place: NotePlace) {
        self.has_notes_at_foot = in_pages && place == NotePlace::FootOfPage;
        self.marks_in_rows.clear();
        self.flow = in_pages.then(|| {
            let mut flow = Flow::default();
            flow.splice(0..0, &self.keys_of_everything());
            flow
        });
        if self.has_notes_at_foot {
            let last = self.root.children().last();
            let notes = last.filter(|id| self.is_kind(**id, &NodeKind::Notes));
            self.restructured.extend(notes.copied());
        }
    }

    fn keys_of_everything(&self) -> Vec<Key> {
        let mut keys = Vec::with_capacity(self.root.len());
        for id in self.root.children() {
            if !self.has_notes_at_foot || !self.is_kind(*id, &NodeKind::Notes) {
                self.collect_keys(*id, &mut keys);
            }
        }
        keys
    }

    pub(crate) fn flow(&self) -> Option<&Flow> {
        self.flow.as_ref()
    }

    pub(crate) fn touch_all_items(&mut self) {
        if let Some(flow) = &mut self.flow {
            flow.touch_everything();
        }
    }

    pub(crate) fn settle_flow(&mut self, page_height: f32) {
        let Some(mut flow) = self.flow.take() else {
            return;
        };
        self.settle_notes(&mut flow);
        let changed = std::mem::take(&mut self.restructured).into_iter();
        let items: BTreeSet<Id> = changed.filter_map(|id| self.item_holding(id)).collect();
        if items.len() > FEW_ITEMS {
            let keys = self.keys_of_everything();
            flow.replace(0..flow.len(), &keys);
        } else {
            for item in items {
                self.restructure(&mut flow, item);
            }
        }
        let regridded = std::mem::take(&mut self.regridded);
        for table in regridded {
            self.touch_table(&mut flow, table);
        }
        let touched = std::mem::take(&mut self.touched);
        if touched.len() > flow.len() / 2 {
            flow.touch_everything();
        } else {
            for id in touched {
                self.touch_units(&mut flow, id);
            }
        }
        let touched: Vec<usize> = flow.touched().collect();
        let mut likely_row = 0;
        for index in touched {
            let Some(unit) = flow.key(index).and_then(|key| self.unit(key, likely_row)) else {
                continue;
            };
            if let Content::Rows(group) = &unit.content {
                likely_row = group.rows.end;
            }
            flow.describe(index, unit);
            flow.head_rows(index);
        }
        flow.settle(page_height, self);
        self.flow = Some(flow);
    }

    fn settle_notes(&mut self, flow: &mut Flow) {
        if !self.has_notes_at_foot {
            return;
        }
        let last = self.root.children().last();
        let notes = last.filter(|id| self.is_kind(**id, &NodeKind::Notes));
        let Some(notes) = notes.copied() else {
            self.marks_in_rows.clear();
            flow.keep_notes(|_| false);
            flow.number_notes(IdMap::default());
            flow.set_unmarked_notes(Vec::new());
            return;
        };
        if self.touched.is_empty() && self.restructured.is_empty() && self.regridded.is_empty() {
            return;
        }
        let mut changed: BTreeSet<Id> = BTreeSet::new();
        for id in [&self.restructured, &self.regridded]
            .into_iter()
            .flatten()
            .chain(&self.touched)
        {
            changed.extend(self.note_at_foot(*id));
        }
        let all = self.stack(Some(notes)).map_or(&[][..], Stack::children);
        if self.restructured.contains(&notes) {
            changed.extend(all.iter().copied());
            flow.keep_notes(|id| self.parent_of(id) == Some(notes));
        }
        let mut holders: IdMap<Id> = IdMap::default();
        let mut numbers: IdMap<u32> = IdMap::default();
        let mut marks_in_rows: IdMap<BTreeMap<usize, Vec<Id>>> = IdMap::default();
        for id in self.marked.keys() {
            let marks = self.blocks.get(id).map(|block| &block.counted.marks);
            for mark in marks.into_iter().flatten() {
                holders.insert(mark.note, *id);
                numbers.insert(mark.note, mark.number);
                for cell in self.ancestors(*id) {
                    let row = self.cell_frame(cell).map(|frame| frame.cell.place.row);
                    let table = self.parent_of(cell).and_then(|row| self.parent_of(row));
                    if let (Some(row), Some(table)) = (row, table) {
                        let rows = marks_in_rows.entry(table).or_default();
                        rows.entry(row).or_default().push(mark.note);
                    }
                }
            }
        }
        let unmarked = all.iter().filter(|id| !holders.contains_key(id));
        let unmarked: Vec<Id> = unmarked.copied().collect();
        self.marks_in_rows = marks_in_rows;
        flow.number_notes(numbers);
        for note in changed {
            if !self.blocks.contains_key(&note) {
                continue;
            }
            let (keys, units) = self.units_of_note(note);
            flow.set_note(note, keys, units);
            match holders.get(&note) {
                Some(holder) => self.touch_units(flow, *holder),
                None => flow.touch(flow.len().saturating_sub(1)),
            }
        }
        flow.set_unmarked_notes(unmarked);
    }

    fn flow_leaves_out(&self, document: &Document, item: Id) -> bool {
        let node = document.node(item).filter(|_| self.has_notes_at_foot);
        node.is_some_and(|node| node.kind == NodeKind::Notes)
    }

    pub(crate) fn is_kind(&self, id: Id, kind: &NodeKind) -> bool {
        self.node(id).is_some_and(|node| node.kind == *kind)
    }

    pub(crate) fn note_at_foot(&self, id: Id) -> Option<Id> {
        if !self.has_notes_at_foot {
            return None;
        }
        let mut around = std::iter::once(id).chain(self.ancestors(id));
        around.find(|id| self.is_kind(*id, &NodeKind::Footnote))
    }

    pub(crate) fn marks_in_rows(&self, table: Id, rows: std::ops::Range<usize>) -> Vec<Id> {
        let marks = self.marks_in_rows.get(&table);
        let marks = marks
            .into_iter()
            .flat_map(|marks| marks.range(rows.clone()));
        marks.flat_map(|(_, marks)| marks).copied().collect()
    }

    pub(crate) fn marks_of(&self, id: Id) -> Vec<LineMark> {
        let block = self.blocks.get(&id).filter(|_| self.has_notes_at_foot);
        block.map_or_else(Vec::new, marks_in_lines)
    }

    fn touch_units(&self, flow: &mut Flow, id: Id) {
        if self.blocks.contains_key(&id) {
            let Some(first) = self.first_key_of(id) else {
                return;
            };
            let row = self.outermost_row(id);
            let end = (first.part == Part::Start).then_some(Key {
                id,
                part: Part::End,
            });
            for key in [Some(first), end].into_iter().flatten() {
                match (flow.position(key), &row) {
                    (Some(index), Some(place)) => flow.touch_row(index, place.row),
                    (Some(index), None) => flow.touch(index),
                    (None, _) => {}
                }
            }
        }
    }

    fn touch_table(&self, flow: &mut Flow, table: Id) {
        self.touch_units(flow, table);
        let start = flow.position(start_key(table, true));
        if let Some((start, end)) = start.and_then(|start| Some((start, flow.end_of(start)?))) {
            for index in start..end {
                flow.touch(index);
            }
        }
    }

    fn restructure(&self, flow: &mut Flow, item: Id) {
        let range = flow
            .position(start_key(item, true))
            .and_then(|start| Some(start..flow.end_of(start)?));
        if let Some(range) = range {
            let mut keys = Vec::with_capacity(range.len());
            self.collect_keys(item, &mut keys);
            flow.replace(range, &keys);
        }
    }

    pub(crate) fn unit(&self, key: Key, likely_row: usize) -> Option<Unit> {
        if key.part == Part::Rows {
            return self.unit_of_rows(key.id, likely_row);
        }
        let block = self.blocks.get(&key.id)?;
        let spacing = block.framing.as_ref().map(|framing| framing.spacing);
        let is_table = matches!(block.body, Body::Table(_));
        let margin = spacing.map_or(if is_table { BOX_MARGIN } else { 0.0 }, |own| own.margin);
        let edge = |inside: f32| Edge {
            outside: margin,
            inside: on_grid(inside),
            kept_below: spacing.map(|spacing| spacing.padding),
        };
        let content = match key.part {
            Part::Text | Part::Rows | Part::Turned => {
                let marks = self.marks_of(key.id);
                Content::Text(leaf_of(key.id, block, marks))
            }
            Part::Start if block.node.kind == NodeKind::Notes => Content::Start(Edge {
                outside: 0.0,
                inside: on_grid(NOTES_GAP),
                kept_below: Some(0.0),
            }),
            Part::Start => {
                let above = block.framing.as_ref();
                Content::Start(edge(
                    above.map_or(0.0, |framing| framing.height_above_text()),
                ))
            }
            Part::End => Content::End(edge(spacing.map_or(0.0, |spacing| spacing.padding))),
        };
        let break_before = block.break_before.filter(|_| key.part != Part::End);
        Some(Unit::new(content, block.area.columns, break_before))
    }

    pub(crate) fn is_stale(&self, id: Id) -> bool {
        self.stale.contains_key(&id)
    }

    pub(crate) fn take_new_stale(&mut self) -> bool {
        std::mem::take(&mut self.has_new_stale)
    }

    pub(crate) fn stale_count(&self) -> usize {
        self.stale.len()
    }

    pub(crate) fn written_with(&self, id: Id, likely_index: usize) -> Vec<(Id, usize)> {
        match self
            .turned_cell_of(id)
            .and_then(|cell| self.stack(Some(cell)))
        {
            Some(stack) => {
                let indexed = stack.children().iter().copied().enumerate();
                indexed.map(|(index, id)| (id, index)).collect()
            }
            None => vec![(id, likely_index)],
        }
    }

    pub(crate) fn accept_together(&mut self, finished: Vec<Finished>, settings: &Settings) -> bool {
        let is_wanted = |one: &Finished| {
            self.is_stale(one.id)
                && self
                    .blocks
                    .get(&one.id)
                    .is_some_and(|block| block.fits(&one.laid_out, settings))
        };
        if !finished.iter().all(is_wanted) {
            self.has_new_stale = true;
            return false;
        }
        for one in finished {
            self.accept(one.id, one.index, one.laid_out, settings);
        }
        true
    }

    pub(crate) fn accept(
        &mut self,
        id: Id,
        likely_index: usize,
        laid_out: LaidOut,
        settings: &Settings,
    ) -> bool {
        let Some(block) = self.blocks.get_mut(&id) else {
            return false;
        };
        if !block.fits(&laid_out, settings) {
            return false;
        }
        let height = block.above + text_height(&block.shape, Some(&laid_out));
        block.body = Body::Text(Some(laid_out));
        self.stale.remove(&id);
        let is_below_picture = block.shape.is_below_picture && block.height != height;
        self.set_height(id, height, likely_index);
        self.count_lines(id, likely_index);
        self.touch(id);
        if is_below_picture {
            self.measure_picture_above(id, likely_index, settings);
        }
        true
    }

    fn set_height(&mut self, id: Id, height: f32, likely_index: usize) {
        let Some(block) = self.blocks.get_mut(&id) else {
            return;
        };
        if block.height == height {
            return;
        }
        block.height = height;
        let (parent, depth) = (block.parent, block.depth);
        if let Some(cell) = &block.cell {
            let row = cell.last_row();
            self.unsettle_row(parent, row);
            return;
        }
        if let Some(stack) = self.stack_mut(parent)
            && let Some(index) = stack.index_of(id, likely_index)
        {
            stack.set_height(index, height);
            self.unsettled.insert((Reverse(depth), parent));
        }
    }

    fn count_lines(&mut self, id: Id, likely_index: usize) {
        let Some(block) = self.blocks.get(&id) else {
            return;
        };
        if matches!(block.body, Body::Text(_)) {
            let count = Count {
                paragraphs: 1,
                lines: line_count(block),
            };
            if count != block.count {
                self.set_count(id, count, likely_index);
            }
        }
    }

    fn set_count(&mut self, id: Id, count: Count, likely_index: usize) {
        let Some(block) = self.blocks.get_mut(&id) else {
            return;
        };
        if block.count == count {
            return;
        }
        block.count = count;
        let (parent, depth) = (block.parent, block.depth);
        if let Some(stack) = self.stack_mut(parent)
            && let Some(index) = stack.index_of(id, likely_index)
        {
            stack.set_count(index, count);
            self.unsettled.insert((Reverse(depth), parent));
        }
    }

    fn settle_count(&mut self, id: Option<Id>) {
        let is_row = self.is_row(id);
        let Some(stack) = self.stack_mut(id) else {
            return;
        };
        stack.settle_counts();
        let all = stack.count();
        let lines = if is_row {
            stack.count_of_first().lines
        } else if stack.is_beside() {
            all.lines.min(1)
        } else {
            all.lines
        };
        if let Some(id) = id {
            let likely_index = self.row_index(id).unwrap_or(0);
            self.set_count(id, Count { lines, ..all }, likely_index);
        }
    }

    pub(crate) fn row_index(&self, row: Id) -> Option<usize> {
        let cell = self.stack(Some(row))?.children().first()?;
        Some(self.cell_frame(*cell)?.cell.place.row)
    }

    pub(crate) fn count_of(&self, id: Id) -> Count {
        self.blocks
            .get(&id)
            .map_or_else(Count::default, |block| block.count)
    }

    fn unsettle_row(&mut self, holder: Option<Id>, row: usize) {
        let Some(table) = holder.and_then(|holder| self.parent_of(holder)) else {
            return;
        };
        if let Some(block) = self.blocks.get_mut(&table)
            && let Body::Table(grid) = &mut block.body
        {
            grid.unsettle(row);
            self.unsettled
                .insert((Reverse(block.depth + 1), Some(table)));
        }
    }

    fn settle_rows(&mut self, table: Id) {
        while let Some(row) = self.grid_mut(table).and_then(Grid::next_unsettled) {
            self.rows_measured += 1;
            let height = self.row_height(table, row);
            let Some(grid) = self.grid_mut(table).filter(|grid| row < grid.rows.len()) else {
                continue;
            };
            if grid.rows.set_height(row, height) {
                grid.unsettle_below(row);
                let id = grid.rows.children()[row];
                if let Some(block) = self.blocks.get_mut(&id) {
                    block.height = height;
                }
            }
        }
    }

    fn row_height(&self, table: Id, row: usize) -> f32 {
        let Some(grid) = self.grid(table) else {
            return 0.0;
        };
        let owners = grid.owners_in(row);
        self.count_cells(owners.len());
        let ending = owners.into_iter();
        let height = ending
            .filter(|cell| cell.end_row() == row + 1)
            .map(|cell| self.height_of(cell.id) - grid.rows.sum_of(cell.place.row..row))
            .fold(grid.least_height(row), f32::max);
        on_grid(height)
    }

    pub(crate) fn cells_read(&self) -> u64 {
        self.cells_read.get()
    }

    pub(crate) fn count_cells(&self, cells: usize) {
        self.cells_read.set(self.cells_read.get() + cells as u64);
    }

    pub(crate) fn cells_placed(&self) -> u64 {
        self.cells_placed.get()
    }

    pub(crate) fn cells_seen(&self) -> u64 {
        self.cells_seen.get()
    }

    pub(crate) fn count_placed_cells(&self, cells: usize) {
        self.cells_placed
            .set(self.cells_placed.get() + cells as u64);
    }

    pub(crate) fn count_seen_cells(&self, cells: usize) {
        self.cells_seen.set(self.cells_seen.get() + cells as u64);
    }

    pub(crate) fn rows_measured(&self) -> u64 {
        self.rows_measured
    }

    pub(crate) fn settle(&mut self) {
        while let Some((_, id)) = self.unsettled.pop_first() {
            self.settle_count(id);
            if self.is_row(id) {
                continue;
            }
            if let Some(table) = id.filter(|id| self.grid(*id).is_some()) {
                self.settle_rows(table);
            }
            let Some(stack) = self.stack_mut(id) else {
                continue;
            };
            stack.settle();
            let height = stack.height() as f32;
            if let Some(id) = id {
                let around = self.blocks.get(&id).map(|block| block.above + block.below);
                self.set_height(id, around.unwrap_or(0.0) + height, 0);
            }
        }
    }

    pub(crate) fn above(&self, id: Id) -> f32 {
        self.blocks.get(&id).map_or(0.0, |block| block.above)
    }

    pub(crate) fn above_text(&self, id: Id) -> f32 {
        let above = |block: &Block| block.above + block.shape.space_before;
        self.blocks.get(&id).map_or(0.0, above)
    }

    pub(crate) fn height_of_first_lines(&self, id: Id) -> f32 {
        let height =
            |block: &Block| block.shape.space_before + lines_of(block).first_lines_height();
        self.blocks.get(&id).map_or(0.0, height)
    }

    pub(crate) fn line_count(&self, id: Id) -> usize {
        self.blocks.get(&id).map_or(0, line_count)
    }

    pub(crate) fn lines_of(&self, id: Id) -> Option<Lines> {
        self.blocks.get(&id).map(lines_of)
    }

    pub(crate) fn area_of(&self, id: Id) -> Option<&Area> {
        self.blocks.get(&id).map(|block| &block.area)
    }

    pub(crate) fn left_of(&self, id: Id) -> f32 {
        self.area_of(id).map_or(0.0, |area| area.left)
    }

    pub(crate) fn framing(&self, id: Id) -> Option<&Framing> {
        self.blocks.get(&id)?.framing.as_deref()
    }

    pub(crate) fn depth_of(&self, id: Id) -> u32 {
        self.blocks.get(&id).map_or(0, |block| block.depth)
    }

    pub(crate) fn ancestors(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        std::iter::successors(self.parent_of(id), move |id| self.parent_of(*id))
    }

    pub(crate) fn first_leaf(&self, id: Id) -> Option<Id> {
        let mut leaf = id;
        while let Some(stack) = self.stack(Some(leaf)) {
            leaf = *stack.children().first()?;
        }
        Some(leaf)
    }

    pub(crate) fn most_columns(&self) -> u8 {
        if let Some(known) = self.most_columns.get() {
            return known;
        }
        let items = self.root.children().iter();
        let columns = items.filter_map(|id| Some(self.area_of(*id)?.columns));
        let most = columns.max().unwrap_or(1);
        self.most_columns.set(Some(most));
        most
    }

    pub(crate) fn items(&self) -> &Stack {
        &self.root
    }

    pub(crate) fn parent_of(&self, id: Id) -> Option<Id> {
        self.blocks.get(&id)?.parent
    }

    pub(crate) fn cell_frame(&self, id: Id) -> Option<&CellFrame> {
        self.blocks.get(&id)?.cell.as_deref()
    }

    pub(crate) fn grid(&self, id: Id) -> Option<&Grid> {
        match &self.blocks.get(&id)?.body {
            Body::Table(grid) => Some(grid),
            _ => None,
        }
    }

    fn grid_mut(&mut self, id: Id) -> Option<&mut Grid> {
        match &mut self.blocks.get_mut(&id)?.body {
            Body::Table(grid) => Some(grid),
            _ => None,
        }
    }

    pub(crate) fn width_of_table(&self, id: Id) -> f32 {
        let table = self.grid(id).zip(self.area_of(id));
        table.map_or(0.0, |(grid, area)| {
            let last = grid.table.as_ref().map_or(0, |table| table.column_count());
            grid.column_edge(last, area) - area.left
        })
    }

    fn is_row(&self, id: Option<Id>) -> bool {
        let block = id.and_then(|id| self.blocks.get(&id));
        block.is_some_and(|block| matches!(block.body, Body::Row(_)))
    }

    fn cell_area(&self, id: Id, block: &Block, cell: &CellFrame, settings: &Settings) -> Area {
        let table = block.parent.and_then(|row| self.parent_of(row));
        let around = table.and_then(|table| Some((self.grid(table)?, self.area_of(table)?)));
        around.map_or_else(
            || block.area.clone(),
            |(grid, area)| {
                let mut inside = cell.area(grid, area);
                if self.holds_only_text(id) {
                    let padding = cell.padding.top + cell.padding.bottom;
                    let chosen = grid.chosen_height(cell.rows());
                    let longest = settings.longest_turned_line;
                    inside.room.turned = Turning::of(&block.node, chosen, longest, padding);
                }
                inside
            },
        )
    }

    pub(crate) fn drop_of(&self, cell: Id) -> f64 {
        let share = self.share_above_text(cell);
        if share > 0.0 {
            self.spare_of(cell) * f64::from(share)
        } else {
            0.0
        }
    }

    pub(crate) fn share_above_text(&self, cell: Id) -> f32 {
        let alignment = self.node(cell).map(|node| node.vertical_alignment());
        alignment
            .filter(|_| !self.is_turned_cell(cell))
            .map_or(0.0, share_above)
    }

    pub(crate) fn spare_of(&self, cell: Id) -> f64 {
        let Some(block) = self.blocks.get(&cell) else {
            return 0.0;
        };
        let table = block.parent.and_then(|row| self.parent_of(row));
        let grid = table.and_then(|table| self.grid(table));
        block.cell.as_ref().zip(grid).map_or(0.0, |(cell, grid)| {
            (grid.height_of(cell.rows()) - f64::from(block.height)).max(0.0)
        })
    }

    pub(crate) fn stack(&self, id: Option<Id>) -> Option<&Stack> {
        match id {
            Some(id) => self.blocks.get(&id)?.body.children(),
            None => Some(&self.root),
        }
    }

    fn stack_mut(&mut self, id: Option<Id>) -> Option<&mut Stack> {
        match id {
            Some(id) => self.blocks.get_mut(&id)?.body.children_mut(),
            None => Some(&mut self.root),
        }
    }

    pub(crate) fn height(&self) -> f64 {
        self.root.height()
    }

    pub(crate) fn height_of(&self, id: Id) -> f32 {
        self.blocks.get(&id).map_or(0.0, |block| block.height)
    }

    pub(crate) fn is_text(&self, id: Id) -> bool {
        self.blocks
            .get(&id)
            .is_some_and(|block| matches!(block.body, Body::Text(_)))
    }

    pub(crate) fn node(&self, id: Id) -> Option<&Arc<Node>> {
        self.blocks.get(&id).map(|block| &block.node)
    }

    pub(crate) fn written(&self, id: Id) -> Option<&Arc<WrittenParagraph>> {
        match &self.blocks.get(&id)?.body {
            Body::Text(laid_out) => laid_out.as_ref().map(|laid_out| &laid_out.written),
            _ => None,
        }
    }
}

pub(crate) fn written_by(
    typesetter: &mut Typesetter,
    settings: &Settings,
    sources: &[Source<'_>],
    room: &Room,
) -> Vec<WrittenParagraph> {
    let styles = &settings.styles;
    if let Some(turning) = &room.turned {
        return write_turned(typesetter, styles, sources, (room, turning));
    }
    let written = sources
        .iter()
        .map(|source| WrittenParagraph::new(typesetter, styles, source.clone(), room));
    written.collect()
}

fn start_key(id: Id, is_container: bool) -> Key {
    let part = if is_container {
        Part::Start
    } else {
        Part::Text
    };
    Key { id, part }
}

fn break_of(node: &Node, style_starts_page: bool) -> Option<ParagraphBreak> {
    let own = node.own_break();
    if !style_starts_page || own.is_some_and(ParagraphBreak::starts_page) {
        return own;
    }
    Some(match own {
        Some(_) => ParagraphBreak::PageSection,
        None => ParagraphBreak::Page,
    })
}

fn text_height(shape: &Shape, laid_out: Option<&LaidOut>) -> f32 {
    if let Some(estimated) = shape.turned_length {
        let turned = laid_out.and_then(|laid_out| laid_out.written.turned());
        return turned.map_or(estimated, TurnedText::length);
    }
    laid_out.map_or_else(
        || shape.estimated_height(),
        |laid_out| shape.height_with(laid_out.written.layout().height()),
    )
}

fn line_count(block: &Block) -> usize {
    match &block.body {
        Body::Text(Some(laid_out)) => laid_out.written.layout().lines().len(),
        _ => block.shape.lines,
    }
}

fn lines_of(block: &Block) -> Lines {
    match &block.body {
        Body::Text(Some(laid_out)) => {
            let layout = laid_out.written.layout();
            let tops = layout.lines().iter().map(|line| line.top);
            Lines::of(tops, layout.height())
        }
        _ => Lines::even(block.shape.lines, block.shape.line_height),
    }
}

fn marks_in_lines(block: &Block) -> Vec<LineMark> {
    let written = match &block.body {
        Body::Text(Some(laid_out)) => Some(&laid_out.written),
        _ => None,
    };
    let line_of = |offset: CharOffset| match written {
        Some(written) => written.object_at(offset).map_or(0, |object| object.line),
        None => {
            let share = offset.0 as usize * block.shape.lines;
            share / (block.node.text_length() as usize).max(1)
        }
    };
    let marks = block.counted.marks.iter();
    let marks = marks.map(|mark| LineMark {
        line: line_of(mark.offset),
        note: mark.note,
    });
    marks.collect()
}

fn leaf_of(id: Id, block: &Block, marks: Vec<LineMark>) -> Leaf {
    let shape = &block.shape;
    let lines = lines_of(block);
    Leaf {
        id,
        before: on_grid(shape.space_before),
        after: on_grid(shape.space_after),
        lines,
        keeps_with_next: shape.keeps_with_next,
        is_caption: shape.is_caption && !shape.is_below_picture,
        has_caption: shape.has_caption,
        marks,
        fragments: Vec::new(),
    }
}
