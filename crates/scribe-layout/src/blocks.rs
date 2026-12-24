use crate::changes::{Changes, Extent};
use crate::stack::Stack;
use crate::written::{Insertion, WrittenParagraph, estimated_height};
use scribe_core::{Document, Id, Node, ResolvedStyles};
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub(crate) styles: Arc<ResolvedStyles>,
    pub(crate) width: f32,
    pub(crate) epoch: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct LaidOut {
    pub(crate) node: Arc<Node>,
    pub(crate) epoch: u64,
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
        for index in replaced.added {
            let height = self.adopt(document, children[index], parent, depth, settings);
            if let Some(stack) = self.stack_mut(parent) {
                stack.set_height(index, height);
            }
        }
        for id in replaced.removed {
            self.forget(document, id);
        }
        self.unsettled.insert((Reverse(depth), parent));
    }

    fn adopt(
        &mut self,
        document: &Document,
        id: Id,
        parent: Option<Id>,
        depth: u32,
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
                self.stale.insert(id);
                Body::Text(None)
            };
            let height = if node.is_container() {
                0.0
            } else {
                estimated_height(&settings.styles, node, settings.width)
            };
            let block = Block {
                node: node.clone(),
                parent,
                depth,
                height,
                body,
            };
            self.blocks.insert(id, block);
        }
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
        if let Body::Text(laid_out) = &block.body {
            self.stale.insert(id);
            if laid_out.is_none() {
                let height = estimated_height(&settings.styles, node, settings.width);
                self.set_height(id, height, usize::MAX);
            }
        }
    }

    pub(crate) fn mark_stale(&mut self, id: Id) {
        if self.is_text(id) {
            self.stale.insert(id);
        }
    }

    pub(crate) fn mark_all_stale(&mut self, settings: &Settings) {
        let texts: Vec<Id> = self.leaves().collect();
        for (index, id) in texts.into_iter().enumerate() {
            self.stale.insert(id);
            let estimate = self
                .blocks
                .get(&id)
                .filter(|block| matches!(block.body, Body::Text(None)))
                .map(|block| estimated_height(&settings.styles, &block.node, settings.width));
            if let Some(height) = estimate {
                self.set_height(id, height, index);
            }
        }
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
        write: impl FnOnce(&Node) -> WrittenParagraph,
    ) {
        if let Some(block) = self.blocks.get(&id) {
            let laid_out = LaidOut {
                node: block.node.clone(),
                epoch: settings.epoch,
                written: Arc::new(write(&block.node)),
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
        let fits = laid_out.epoch == settings.epoch && Arc::ptr_eq(&laid_out.node, &block.node);
        if !fits || !matches!(block.body, Body::Text(_)) {
            return false;
        }
        let height = laid_out.written.height();
        block.body = Body::Text(Some(laid_out));
        self.stale.remove(&id);
        self.set_height(id, height, likely_index);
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
                self.set_height(id, height, 0);
            }
        }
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
                Some(parent) => current = parent,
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
            base += stack.top(index);
            parent = Some(stack.children()[index]);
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
            let base = step.base + stack.top(index);
            let below = Some(stack.children()[index]);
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
    node: &Node,
    insertion: Option<Insertion>,
) -> WrittenParagraph {
    WrittenParagraph::new(
        typesetter,
        &settings.styles,
        node,
        settings.width,
        insertion,
    )
}
