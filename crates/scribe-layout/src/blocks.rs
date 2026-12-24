use crate::changes::{Changes, Extent};
use crate::flow::{Flow, Item, Leaf, Lines, on_grid};
use crate::sheet::Columns;
use crate::stack::Stack;
use crate::written::{Insertion, Shape, WrittenParagraph};
use scribe_core::{Document, Id, Node, ParagraphBreak, ResolvedStyles};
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
    pub(crate) width: f32,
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
    columns: u8,
    above: f32,
    height: f32,
    body: Body,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    parent: Option<Id>,
    index: usize,
    base: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Path(Vec<Step>);

#[derive(Debug, Default)]
pub(crate) struct Blocks {
    blocks: HashMap<Id, Block>,
    root: Stack,
    unsettled: BTreeSet<(Reverse<u32>, Option<Id>)>,
    stale: HashSet<Id>,
    flow: Option<Flow>,
}

impl Blocks {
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
            Extent::Unknown => self.read_everything(document, None, settings),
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
        if parent.is_none()
            && let Some(flow) = &mut self.flow
        {
            flow.splice(first..first + replaced.removed.len(), after - first);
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
        match parent {
            Some(parent) => self.touch(parent, usize::MAX),
            None if first == 0 => {
                for index in [0, after] {
                    if let Some(&id) = children.get(index) {
                        self.measure(id, index, settings);
                    }
                }
            }
            None => {}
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
                columns: 1,
                above: 0.0,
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

    fn measure(&mut self, id: Id, likely_index: usize, settings: &Settings) {
        let Some(block) = self.blocks.get(&id) else {
            return;
        };
        let outer = block.parent.and_then(|parent| self.blocks.get(&parent));
        let usual = settings.columns.usual;
        let shape = Shape::of(&settings.styles, &block.node, |own| match outer {
            Some(outer) => outer.shape.width,
            None => settings.columns.width(own.unwrap_or(usual)),
        });
        let has_new_width = block.shape.width != shape.width;
        if let Some(block) = self.blocks.get_mut(&id) {
            block.shape = shape;
            block.columns = shape.own_columns.unwrap_or(usual);
        }
        let above = match self.break_before(id) {
            Some(_) => settings.break_height,
            None => 0.0,
        };
        let Some(block) = self.blocks.get_mut(&id) else {
            return;
        };
        block.above = above;
        let (height, children) = match &block.body {
            Body::Text(Some(laid_out)) => {
                if has_new_width || !Arc::ptr_eq(&laid_out.node, &block.node) {
                    self.stale.insert(id);
                }
                (laid_out.written.height(), Vec::new())
            }
            Body::Text(None) => {
                self.stale.insert(id);
                (shape.estimated_height(), Vec::new())
            }
            Body::Stack(stack) if has_new_width => {
                (stack.height() as f32, stack.children().to_vec())
            }
            Body::Stack(stack) => (stack.height() as f32, Vec::new()),
        };
        self.set_height(id, above + height, likely_index);
        self.touch(id, likely_index);
        for (index, child) in children.into_iter().enumerate() {
            self.measure(child, index, settings);
        }
    }

    pub(crate) fn break_before(&self, item: Id) -> Option<ParagraphBreak> {
        let block = self.blocks.get(&item)?;
        if block.parent.is_some() || self.root.children().first() == Some(&item) {
            return None;
        }
        let own = block.node.own_break();
        if !block.shape.starts_page || own.is_some_and(ParagraphBreak::starts_page) {
            return own;
        }
        Some(match own {
            Some(_) => ParagraphBreak::PageSection,
            None => ParagraphBreak::Page,
        })
    }

    fn touch(&mut self, id: Id, likely_index: usize) {
        if self.flow.is_none() {
            return;
        }
        let item = self.item_index(id, likely_index);
        if let (Some(flow), Some(index)) = (&mut self.flow, item) {
            flow.touch(index);
        }
    }

    pub(crate) fn item_index(&self, id: Id, likely_index: usize) -> Option<usize> {
        let mut item = id;
        while let Some(parent) = self.blocks.get(&item)?.parent {
            item = parent;
        }
        let likely_index = if item == id { likely_index } else { usize::MAX };
        self.root.index_of(item, likely_index)
    }

    pub(crate) fn mark_stale(&mut self, id: Id) {
        if self.is_text(id) {
            self.stale.insert(id);
        }
    }

    pub(crate) fn mark_all_stale(&mut self, settings: &Settings) {
        self.stale = self.leaves().collect();
        let items = self.root.children().to_vec();
        self.measure_all(&items, settings);
    }

    fn measure_all(&mut self, blocks: &[Id], settings: &Settings) {
        for (index, id) in blocks.iter().enumerate() {
            self.measure(*id, index, settings);
            let children = self.stack(Some(*id)).map(|stack| stack.children().to_vec());
            if let Some(children) = children {
                self.measure_all(&children, settings);
            }
        }
    }

    pub(crate) fn flow_in_pages(&mut self, in_pages: bool) {
        self.flow = in_pages.then(|| {
            let mut flow = Flow::default();
            flow.splice(0..0, self.root.len());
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
        let touched: Vec<usize> = flow.touched().collect();
        for index in touched {
            if let Some(item) = self.item(index) {
                flow.describe(index, item);
            }
        }
        flow.settle(page_height);
        self.flow = Some(flow);
    }

    fn item(&self, index: usize) -> Option<Item> {
        let id = *self.root.children().get(index)?;
        let block = self.blocks.get(&id)?;
        let mut leaves = Vec::with_capacity(1);
        self.collect_leaves(id, &mut leaves);
        let is_group = matches!(block.body, Body::Stack(_));
        Some(Item::new(
            leaves,
            block.columns,
            self.break_before(id),
            is_group,
        ))
    }

    fn collect_leaves(&self, id: Id, leaves: &mut Vec<Leaf>) {
        let Some(block) = self.blocks.get(&id) else {
            return;
        };
        let shape = &block.shape;
        let (before, after, lines) = match &block.body {
            Body::Stack(stack) => {
                for child in stack.children() {
                    self.collect_leaves(*child, leaves);
                }
                return;
            }
            Body::Text(Some(laid_out)) => {
                let written = &laid_out.written;
                let layout = written.layout();
                let tops = layout.lines().iter().map(|line| line.top);
                let lines = Lines::of(tops, layout.height());
                (written.space_before(), written.space_after(), lines)
            }
            Body::Text(None) => {
                let lines = Lines::even(shape.lines, shape.line_height);
                (shape.space_before, shape.space_after, lines)
            }
        };
        leaves.push(Leaf {
            id,
            before: on_grid(before),
            after: on_grid(after),
            lines,
            keeps_with_next: shape.keeps_with_next,
            fragments: Vec::new(),
        });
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
        write: impl FnOnce(&Node, f32) -> WrittenParagraph,
    ) {
        if let Some(block) = self.blocks.get(&id) {
            let laid_out = LaidOut {
                node: block.node.clone(),
                epoch: settings.epoch,
                width: block.shape.width,
                written: Arc::new(write(&block.node, block.shape.width)),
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
            && laid_out.width == block.shape.width
            && Arc::ptr_eq(&laid_out.node, &block.node);
        if !fits || !matches!(block.body, Body::Text(_)) {
            return false;
        }
        let height = block.above + laid_out.written.height();
        block.body = Body::Text(Some(laid_out));
        self.stale.remove(&id);
        self.set_height(id, height, likely_index);
        self.touch(id, likely_index);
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
                let above = self.above(id);
                self.set_height(id, above + height, 0);
            }
        }
    }

    pub(crate) fn above(&self, id: Id) -> f32 {
        self.blocks.get(&id).map_or(0.0, |block| block.above)
    }

    pub(crate) fn width_of(&self, id: Id) -> f32 {
        self.blocks.get(&id).map_or(0.0, |block| block.shape.width)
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

    pub(crate) fn leaves(&self) -> impl Iterator<Item = Id> + '_ {
        std::iter::successors(self.path_at(f64::NEG_INFINITY), |path| {
            self.following(path.clone())
        })
        .filter_map(|path| self.leaf(&path))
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
    (node, width): (&Node, f32),
    insertion: Option<Insertion>,
) -> WrittenParagraph {
    WrittenParagraph::new(typesetter, &settings.styles, node, width, insertion)
}
