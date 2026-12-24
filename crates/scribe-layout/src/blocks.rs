use crate::boxes::{Area, BOX_MARGIN, BOX_PADDING, Framing, Labels};
use crate::changes::{Changes, Extent};
use crate::flow::{Content, Edge, Flow, Key, Leaf, Lines, Part, Unit, on_grid};
use crate::sheet::Columns;
use crate::stack::Stack;
use crate::written::{Insertion, Room, Shape, WrittenParagraph};
use scribe_core::{Document, Id, Marks, Node, NodeKind, ParagraphBreak, ResolvedStyles};
use scribe_text::Typesetter;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub(crate) styles: Arc<ResolvedStyles>,
    pub(crate) columns: Columns,
    pub(crate) break_height: f32,
    pub(crate) epoch: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct LaidOut {
    pub(crate) node: Arc<Node>,
    pub(crate) epoch: u64,
    pub(crate) room: Room,
    pub(crate) written: Arc<WrittenParagraph>,
}

#[derive(Debug)]
enum Body {
    Text(Option<LaidOut>),
    Stack(Stack),
}

#[derive(Debug)]
struct Block {
    node: Arc<Node>,
    parent: Option<Id>,
    depth: u32,
    shape: Shape,
    area: Area,
    framing: Option<Box<Framing>>,
    break_before: Option<ParagraphBreak>,
    above: f32,
    below: f32,
    height: f32,
    body: Body,
}

#[derive(Clone, Copy, Debug, Default)]
struct Neighbours {
    hides_space_before: bool,
    hides_space_after: bool,
    is_first_item: bool,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    parent: Option<Id>,
    index: usize,
    base: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Path(Vec<Step>);

pub(crate) struct Blocks {
    blocks: HashMap<Id, Block>,
    root: Stack,
    unsettled: BTreeSet<(Reverse<u32>, Option<Id>)>,
    stale: HashSet<Id>,
    flow: Option<Flow>,
    restructured: BTreeSet<Id>,
    touched: Vec<Id>,
    labels: Labels,
    plain: Arc<Marks>,
}

impl Blocks {
    pub(crate) fn new(typesetter: Typesetter) -> Self {
        Self {
            blocks: HashMap::new(),
            root: Stack::default(),
            unsettled: BTreeSet::new(),
            stale: HashSet::new(),
            flow: None,
            restructured: BTreeSet::new(),
            touched: Vec::new(),
            labels: Labels::new(typesetter),
            plain: Arc::default(),
        }
    }

    pub(crate) fn update(&mut self, document: &Document, changes: &Changes, settings: &Settings) {
        match &changes.0 {
            Extent::Known { nodes, parents } => {
                for parent in parents {
                    self.read_children(document, *parent, settings);
                }
                for id in nodes.iter().chain(parents.iter().flatten()) {
                    self.refresh(document, *id, settings);
                }
            }
            Extent::Unknown => {
                self.blocks.reserve(document.block_count());
                self.stale.reserve(document.block_count());
                self.read_everything(document, None, settings);
            }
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
            self.replace_items(
                document,
                &replaced.removed,
                &children[first..],
                after - first,
            );
        }
        for index in replaced.added {
            let place = (parent, depth, index);
            let height = self.adopt(document, children[index], place, settings);
            if let Some(stack) = self.stack_mut(parent) {
                stack.set_height(index, height);
            }
        }
        for id in replaced.removed {
            self.forget(document, id);
        }
        if let Some(parent) = parent {
            self.restructured.insert(parent);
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

    fn adopt(
        &mut self,
        document: &Document,
        id: Id,
        (parent, depth, index): (Option<Id>, u32, usize),
        settings: &Settings,
    ) -> f32 {
        let Some(node) = document.node(id) else {
            return 0.0;
        };
        if let Some(block) = self.blocks.get_mut(&id) {
            block.parent = parent;
            block.depth = depth;
        } else {
            let body = if node.is_container() {
                Body::Stack(Stack::default())
            } else {
                Body::Text(None)
            };
            let block = Block {
                node: node.clone(),
                parent,
                depth,
                shape: Shape::default(),
                area: self.item_area(1, settings),
                framing: None,
                break_before: None,
                above: 0.0,
                below: 0.0,
                height: 0.0,
                body,
            };
            self.blocks.insert(id, block);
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
        if let Some(Block {
            body: Body::Stack(stack),
            ..
        }) = self.blocks.remove(&id)
        {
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
        block.node = node.clone();
        self.measure(id, usize::MAX, settings);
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
                width: settings.columns.width(columns),
                text: self.plain.clone(),
            },
        }
    }

    fn neighbours(&self, id: Id, parent: Option<&Block>) -> Neighbours {
        let is_first = |stack: &Stack| stack.children().first() == Some(&id);
        match parent.map(|parent| (parent, &parent.body)) {
            None => Neighbours {
                is_first_item: is_first(&self.root),
                ..Neighbours::default()
            },
            Some((parent, Body::Stack(stack))) if parent.framing.is_some() => Neighbours {
                hides_space_before: is_first(stack),
                hides_space_after: stack.children().last() == Some(&id),
                is_first_item: false,
            },
            Some(_) => Neighbours::default(),
        }
    }

    fn measure(&mut self, id: Id, likely_index: usize, settings: &Settings) {
        self.measure_tree(id, likely_index, settings, false);
    }

    fn measure_tree(&mut self, id: Id, likely_index: usize, settings: &Settings, everything: bool) {
        let Some(block) = self.blocks.get(&id) else {
            return;
        };
        let parent = block.parent.and_then(|parent| self.blocks.get(&parent));
        let neighbours = self.neighbours(id, parent);
        let styles = &settings.styles;
        let node = block.node.clone();
        let look = (!node.is_container()).then(|| styles.paragraph_of(&node));
        let outer = if let Some(parent) = parent {
            parent.area.clone()
        } else {
            let own = match &look {
                Some(look) => Some(look.columns).filter(|&columns| columns > 0),
                None => node.columns(),
            };
            self.item_area(own.unwrap_or(settings.columns.usual), settings)
        };
        let mut shape = look.map_or_else(Shape::default, |look| {
            Shape::of(styles, &look, &node, &outer.room)
        });
        if neighbours.hides_space_before {
            shape.space_before = 0.0;
        }
        if neighbours.hides_space_after {
            shape.space_after = 0.0;
        }
        let (framing, area) = if node.kind == NodeKind::Callout {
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
                break_height + BOX_MARGIN + framing.height_above_text(),
                BOX_PADDING + BOX_MARGIN,
            ),
            None => (break_height, 0.0),
        };
        let has_new_area = !block.area.is_same(&area);
        block.shape = shape;
        block.area = area;
        block.framing = framing;
        let mut children = Vec::new();
        let height = match &block.body {
            Body::Text(laid_out) => {
                let is_current = laid_out.as_ref().is_some_and(|laid_out| {
                    Arc::ptr_eq(&laid_out.node, &block.node)
                        && laid_out.room.lays_out_like(&block.area.room)
                });
                if everything || !is_current {
                    self.stale.insert(id);
                }
                text_height(&shape, laid_out.as_ref())
            }
            Body::Stack(stack) => {
                if everything || has_new_area {
                    children = stack.children().to_vec();
                }
                stack.height() as f32
            }
        };
        let height = block.above + height + block.below;
        self.set_height(id, height, likely_index);
        self.touch(id);
        for (index, child) in children.into_iter().enumerate() {
            self.measure_tree(child, index, settings, everything);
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
        let is_container = self.stack(Some(id)).is_some();
        self.flow()?.position(start_key(id, is_container))
    }

    pub(crate) fn mark_stale(&mut self, id: Id) {
        if self.is_text(id) {
            self.stale.insert(id);
        }
    }

    pub(crate) fn mark_all_stale(&mut self, settings: &Settings) {
        self.labels.forget();
        let items = self.root.children().to_vec();
        for (index, id) in items.into_iter().enumerate() {
            self.measure_tree(id, index, settings, true);
        }
    }

    pub(crate) fn flow_in_pages(&mut self, in_pages: bool) {
        self.flow = in_pages.then(|| {
            let mut flow = Flow::default();
            let mut keys = Vec::with_capacity(self.root.len());
            for id in self.root.children() {
                self.collect_keys(*id, &mut keys);
            }
            flow.splice(0..0, &keys);
            flow
        });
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
        for changed in std::mem::take(&mut self.restructured) {
            self.restructure(&mut flow, changed);
        }
        for id in std::mem::take(&mut self.touched) {
            let is_container = self.stack(Some(id)).is_some();
            let end = is_container.then_some(Key {
                id,
                part: Part::End,
            });
            for key in [Some(start_key(id, is_container)), end]
                .into_iter()
                .flatten()
            {
                if let Some(index) = flow.position(key) {
                    flow.touch(index);
                }
            }
        }
        let touched: Vec<usize> = flow.touched().collect();
        for index in touched {
            if let Some(unit) = flow.key(index).and_then(|key| self.unit(key)) {
                flow.describe(index, unit);
            }
        }
        flow.settle(page_height);
        self.flow = Some(flow);
    }

    fn restructure(&self, flow: &mut Flow, changed: Id) {
        let Some(item) = self.item_holding(changed) else {
            return;
        };
        let range = flow
            .position(start_key(item, true))
            .and_then(|start| Some(start..flow.end_of(start)?));
        if let Some(range) = range {
            let mut keys = Vec::with_capacity(range.len());
            self.collect_keys(item, &mut keys);
            flow.replace(range, &keys);
        }
    }

    fn collect_keys(&self, id: Id, keys: &mut Vec<Key>) {
        let Some(stack) = self.stack(Some(id)) else {
            keys.push(start_key(id, false));
            return;
        };
        keys.push(start_key(id, true));
        for child in stack.children() {
            self.collect_keys(*child, keys);
        }
        keys.push(Key {
            id,
            part: Part::End,
        });
    }

    fn unit(&self, key: Key) -> Option<Unit> {
        let block = self.blocks.get(&key.id)?;
        let edge = |inside: f32| Edge {
            outside: block.framing.as_ref().map_or(0.0, |_| BOX_MARGIN),
            inside: on_grid(inside),
            kept_below: block.framing.as_ref().map(|_| BOX_PADDING),
        };
        let content = match key.part {
            Part::Text => Content::Text(leaf_of(key.id, block)),
            Part::Start => {
                let above = block.framing.as_ref();
                Content::Start(edge(
                    above.map_or(0.0, |framing| framing.height_above_text()),
                ))
            }
            Part::End => {
                let below = block.framing.as_ref();
                Content::End(edge(below.map_or(0.0, |_| BOX_PADDING)))
            }
        };
        let break_before = block.break_before.filter(|_| key.part != Part::End);
        Some(Unit::new(content, block.area.columns, break_before))
    }

    pub(crate) fn is_stale(&self, id: Id) -> bool {
        self.stale.contains(&id)
    }

    pub(crate) fn stale_count(&self) -> usize {
        self.stale.len()
    }

    pub(crate) fn lay_out(
        &mut self,
        id: Id,
        likely_index: usize,
        settings: &Settings,
        write: impl FnOnce(&Node, &Room) -> WrittenParagraph,
    ) {
        if let Some(block) = self.blocks.get(&id) {
            let laid_out = LaidOut {
                node: block.node.clone(),
                epoch: settings.epoch,
                room: block.area.room.clone(),
                written: Arc::new(write(&block.node, &block.area.room)),
            };
            self.accept(id, likely_index, laid_out, settings);
        }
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
        let fits = laid_out.epoch == settings.epoch
            && laid_out.room.lays_out_like(&block.area.room)
            && Arc::ptr_eq(&laid_out.node, &block.node);
        if !fits || !matches!(block.body, Body::Text(_)) {
            return false;
        }
        let height = block.above + text_height(&block.shape, Some(&laid_out));
        block.body = Body::Text(Some(laid_out));
        self.stale.remove(&id);
        self.set_height(id, height, likely_index);
        self.touch(id);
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
        if let Some(stack) = self.stack_mut(parent)
            && let Some(index) = stack.index_of(id, likely_index)
        {
            stack.set_height(index, height);
            self.unsettled.insert((Reverse(depth), parent));
        }
    }

    pub(crate) fn settle(&mut self) {
        while let Some((_, id)) = self.unsettled.pop_first() {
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
        let parent_of = |id: Id| self.blocks.get(&id)?.parent;
        std::iter::successors(parent_of(id), move |id| parent_of(*id))
    }

    pub(crate) fn first_leaf(&self, id: Id) -> Option<Id> {
        let mut leaf = id;
        while let Some(stack) = self.stack(Some(leaf)) {
            leaf = *stack.children().first()?;
        }
        Some(leaf)
    }

    pub(crate) fn items(&self) -> &Stack {
        &self.root
    }

    fn stack(&self, id: Option<Id>) -> Option<&Stack> {
        let Some(id) = id else {
            return Some(&self.root);
        };
        match &self.blocks.get(&id)?.body {
            Body::Stack(stack) => Some(stack),
            Body::Text(_) => None,
        }
    }

    fn stack_mut(&mut self, id: Option<Id>) -> Option<&mut Stack> {
        let Some(id) = id else {
            return Some(&mut self.root);
        };
        match &mut self.blocks.get_mut(&id)?.body {
            Body::Stack(stack) => Some(stack),
            Body::Text(_) => None,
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
            Body::Stack(_) => None,
        }
    }

    pub(crate) fn top_of(&self, id: Id) -> Option<f64> {
        let mut top = 0.0;
        let mut current = id;
        loop {
            let parent = self.blocks.get(&current)?.parent;
            let stack = self.stack(parent)?;
            top += stack.top(stack.index_of(current, usize::MAX)?);
            match parent {
                Some(parent) => {
                    top += f64::from(self.above(parent));
                    current = parent;
                }
                None => return Some(top),
            }
        }
    }

    pub(crate) fn path_at(&self, y: f64) -> Option<Path> {
        self.descend(Vec::new(), None, 0.0, |stack, base| {
            stack.index_at(y - base)
        })
        .and_then(|path| match self.leaf(&path) {
            Some(_) => Some(path),
            None => self.following(path),
        })
    }

    fn descend(
        &self,
        mut steps: Vec<Step>,
        mut parent: Option<Id>,
        mut base: f64,
        index_in: impl Fn(&Stack, f64) -> Option<usize>,
    ) -> Option<Path> {
        while let Some(stack) = self.stack(parent) {
            let Some(index) = index_in(stack, base) else {
                break;
            };
            steps.push(Step {
                parent,
                index,
                base,
            });
            let child = stack.children()[index];
            base += stack.top(index) + f64::from(self.above(child));
            parent = Some(child);
        }
        (!steps.is_empty()).then_some(Path(steps))
    }

    pub(crate) fn leaf(&self, path: &Path) -> Option<Id> {
        let step = path.0.last()?;
        let id = *self.stack(step.parent)?.children().get(step.index)?;
        self.is_text(id).then_some(id)
    }

    pub(crate) fn top_at(&self, path: &Path) -> f64 {
        path.0
            .last()
            .and_then(|step| Some(step.base + self.stack(step.parent)?.top(step.index)))
            .unwrap_or(0.0)
    }

    pub(crate) fn following(&self, path: Path) -> Option<Path> {
        let mut steps = path.0;
        loop {
            let step = steps.pop()?;
            let stack = self.stack(step.parent)?;
            let index = step.index + 1;
            if index >= stack.len() {
                continue;
            }
            steps.push(Step { index, ..step });
            let child = stack.children()[index];
            let base = step.base + stack.top(index) + f64::from(self.above(child));
            let below = Some(child);
            let found = self.descend(steps, below, base, |stack, _| {
                (stack.len() > 0).then_some(0)
            })?;
            if self.leaf(&found).is_some() {
                return Some(found);
            }
            steps = found.0;
        }
    }

    pub(crate) fn stale_leaves(&self) -> impl Iterator<Item = (usize, Id, &Arc<Node>)> + '_ {
        std::iter::successors(self.path_at(f64::NEG_INFINITY), |path| {
            self.following(path.clone())
        })
        .filter_map(|path| {
            let id = self.leaf(&path).filter(|id| self.is_stale(*id))?;
            Some((path.index(), id, self.node(id)?))
        })
    }
}

impl Path {
    pub(crate) fn index(&self) -> usize {
        self.0.last().map_or(0, |step| step.index)
    }
}

pub(crate) fn written_by(
    typesetter: &mut scribe_text::Typesetter,
    settings: &Settings,
    (node, room): (&Node, &Room),
    insertion: Option<Insertion>,
) -> WrittenParagraph {
    WrittenParagraph::new(typesetter, &settings.styles, node, room, insertion)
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
    laid_out.map_or_else(
        || shape.estimated_height(),
        |laid_out| shape.height_with(laid_out.written.layout().height()),
    )
}

fn leaf_of(id: Id, block: &Block) -> Leaf {
    let shape = &block.shape;
    let lines = match &block.body {
        Body::Text(Some(laid_out)) => {
            let layout = laid_out.written.layout();
            let tops = layout.lines().iter().map(|line| line.top);
            Lines::of(tops, layout.height())
        }
        _ => Lines::even(shape.lines, shape.line_height),
    };
    Leaf {
        id,
        before: on_grid(shape.space_before),
        after: on_grid(shape.space_after),
        lines,
        keeps_with_next: shape.keeps_with_next,
        fragments: Vec::new(),
    }
}
