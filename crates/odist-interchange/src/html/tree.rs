use crate::ImportError;
use crate::budget::Budget;
use html5ever::interface::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::tree_builder::{TreeBuilder, TreeBuilderOpts};
use html5ever::{Attribute, LocalName, QualName, TokenizerResult};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const DEEPEST_TAGS: usize = 128;

const MOST_NODES: usize = 3_000_000;
const BYTES_AT_ONCE: usize = 4096;
const ROOT: usize = 0;
const HOLDS_NO_TAGS: [&str; 10] = [
    "br", "col", "hr", "iframe", "img", "input", "script", "style", "textarea", "title",
];

pub enum Content {
    Root,
    Element(Element),
    Text(String),
    Ignored,
}

pub struct Element {
    name: Rc<QualName>,
    attributes: Vec<Attribute>,
}

impl Element {
    pub fn name(&self) -> &str {
        &self.name.local
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        let mut attributes = self.attributes.iter();
        let found = attributes.find(|attribute| &*attribute.name.local == name);
        found.map(|attribute| &*attribute.value)
    }
}

struct TreeNode {
    content: Content,
    parent: Option<usize>,
    previous: Option<usize>,
    next: Option<usize>,
    first: Option<usize>,
    last: Option<usize>,
}

pub struct Tree(Vec<TreeNode>);

impl Tree {
    pub fn read(html: &str, budget: &Budget) -> Result<Self, ImportError> {
        let builder = TreeBuilder::new(Growing::new(), TreeBuilderOpts::default());
        let sink = Pruned {
            builder,
            left_out: RefCell::default(),
        };
        let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
        let input = BufferQueue::default();
        let mut rest = html;
        while !rest.is_empty() {
            budget.check()?;
            let (part, after) = rest.split_at(rest.floor_char_boundary(BYTES_AT_ONCE));
            rest = after;
            input.push_back(StrTendril::from_slice(part));
            while !matches!(tokenizer.feed(&input), TokenizerResult::Done) {}
            if tokenizer.sink.builder.sink.len() > MOST_NODES {
                return Err(ImportError::TooComplex);
            }
        }
        tokenizer.end();
        Ok(tokenizer.sink.builder.sink.finish())
    }

    pub fn content(&self, index: usize) -> &Content {
        self.0
            .get(index)
            .map_or(&Content::Ignored, |node| &node.content)
    }

    pub fn element(&self, index: usize) -> Option<&Element> {
        match self.content(index) {
            Content::Element(element) => Some(element),
            _ => None,
        }
    }

    pub fn children(&self, index: usize) -> impl Iterator<Item = usize> {
        let first = self.0.get(index).and_then(|node| node.first);
        std::iter::successors(first, |index| self.0.get(*index)?.next)
    }

    pub fn next_element(&self, index: usize) -> Option<usize> {
        let next = |index: &usize| self.0.get(*index)?.next;
        std::iter::successors(next(&index), next).find(|index| self.element(*index).is_some())
    }

    pub fn style_sheets(&self) -> impl Iterator<Item = String> {
        let is_sheet = |index: &usize| {
            let element = self.element(*index);
            element.is_some_and(|element| element.name() == "style")
        };
        (0..self.0.len()).filter(is_sheet).map(|index| {
            let texts = self.children(index).map(|child| match self.content(child) {
                Content::Text(text) => text.as_str(),
                _ => "",
            });
            texts.collect()
        })
    }

    pub const fn root() -> usize {
        ROOT
    }

    fn unlink(&mut self, index: usize) {
        let Some(node) = self.0.get_mut(index) else {
            return;
        };
        let parent = node.parent.take();
        let (previous, next) = (node.previous.take(), node.next.take());
        match previous.and_then(|previous| self.0.get_mut(previous)) {
            Some(previous) => previous.next = next,
            None => {
                if let Some(parent) = parent.and_then(|parent| self.0.get_mut(parent)) {
                    parent.first = next;
                }
            }
        }
        match next.and_then(|next| self.0.get_mut(next)) {
            Some(next) => next.previous = previous,
            None => {
                if let Some(parent) = parent.and_then(|parent| self.0.get_mut(parent)) {
                    parent.last = previous;
                }
            }
        }
    }

    fn insert(&mut self, parent: usize, before: Option<usize>, child: usize) {
        self.unlink(child);
        let previous = match before {
            Some(before) => self.0.get(before).and_then(|node| node.previous),
            None => self.0.get(parent).and_then(|node| node.last),
        };
        if let Some(node) = self.0.get_mut(child) {
            node.parent = Some(parent);
            node.previous = previous;
            node.next = before;
        }
        match previous.and_then(|previous| self.0.get_mut(previous)) {
            Some(previous) => previous.next = Some(child),
            None => self.0[parent].first = Some(child),
        }
        match before.and_then(|before| self.0.get_mut(before)) {
            Some(before) => before.previous = Some(child),
            None => self.0[parent].last = Some(child),
        }
    }

    fn insert_text(&mut self, parent: usize, before: Option<usize>, text: &str) {
        let previous = match before {
            Some(before) => self.0.get(before).and_then(|node| node.previous),
            None => self.0.get(parent).and_then(|node| node.last),
        };
        let previous = previous.and_then(|previous| self.0.get_mut(previous));
        if let Some(Content::Text(before)) = previous.map(|node| &mut node.content) {
            before.push_str(text);
            return;
        }
        let node = self.add(Content::Text(text.to_owned()));
        self.insert(parent, before, node);
    }

    fn add(&mut self, content: Content) -> usize {
        self.0.push(TreeNode {
            content,
            parent: None,
            previous: None,
            next: None,
            first: None,
            last: None,
        });
        self.0.len() - 1
    }
}

struct Pruned {
    builder: TreeBuilder<Handle, Growing>,
    left_out: RefCell<Vec<LocalName>>,
}

impl Pruned {
    fn leaves_out(&self, token: &Token) -> bool {
        let Token::TagToken(tag) = token else {
            return false;
        };
        let mut left_out = self.left_out.borrow_mut();
        if tag.kind == TagKind::EndTag {
            let is_left_out = left_out.last() == Some(&tag.name);
            if is_left_out {
                left_out.pop();
            }
            return is_left_out;
        }
        let is_too_deep = self.builder.sink.open.get() >= DEEPEST_TAGS;
        let is_left_out = is_too_deep && !HOLDS_NO_TAGS.contains(&&*tag.name);
        if is_left_out {
            left_out.push(tag.name.clone());
        }
        is_left_out
    }
}

impl TokenSink for Pruned {
    type Handle = Handle;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<Handle> {
        if self.leaves_out(&token) {
            return TokenSinkResult::Continue;
        }
        self.builder.process_token(token, line)
    }

    fn end(&self) {
        self.builder.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.builder
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

#[derive(Clone)]
struct Handle {
    index: usize,
    name: Rc<QualName>,
}

struct Growing {
    tree: RefCell<Tree>,
    open: Cell<usize>,
    nameless: Rc<QualName>,
}

impl Growing {
    fn new() -> Self {
        let mut tree = Tree(Vec::new());
        tree.add(Content::Root);
        Self {
            tree: RefCell::new(tree),
            open: Cell::new(0),
            nameless: Rc::new(QualName::new(None, "".into(), "".into())),
        }
    }

    fn len(&self) -> usize {
        self.tree.borrow().0.len()
    }

    fn handle(&self, index: usize) -> Handle {
        Handle {
            index,
            name: Rc::clone(&self.nameless),
        }
    }

    fn place(&self, parent: usize, before: Option<usize>, child: NodeOrText<Handle>) {
        let mut tree = self.tree.borrow_mut();
        match child {
            NodeOrText::AppendNode(child) => {
                tree.insert(parent, before, child.index);
                self.open.set(depth_of(&tree, child.index));
            }
            NodeOrText::AppendText(text) => tree.insert_text(parent, before, &text),
        }
    }
}

fn depth_of(tree: &Tree, index: usize) -> usize {
    let parent = |index: &usize| tree.0.get(*index)?.parent;
    std::iter::successors(Some(index), parent).count()
}

impl TreeSink for Growing {
    type Handle = Handle;
    type Output = Tree;
    type ElemName<'a> = &'a QualName;

    fn finish(self) -> Tree {
        self.tree.into_inner()
    }

    fn parse_error(&self, _: Cow<'static, str>) {}

    fn get_document(&self) -> Handle {
        self.handle(ROOT)
    }

    fn elem_name<'a>(&'a self, target: &'a Handle) -> &'a QualName {
        &target.name
    }

    fn create_element(
        &self,
        name: QualName,
        attributes: Vec<Attribute>,
        _: ElementFlags,
    ) -> Handle {
        let name = Rc::new(name);
        let element = Element {
            name: Rc::clone(&name),
            attributes,
        };
        let index = self.tree.borrow_mut().add(Content::Element(element));
        Handle { index, name }
    }

    fn create_comment(&self, _: StrTendril) -> Handle {
        self.handle(self.tree.borrow_mut().add(Content::Ignored))
    }

    fn create_pi(&self, _: StrTendril, _: StrTendril) -> Handle {
        self.handle(self.tree.borrow_mut().add(Content::Ignored))
    }

    fn append(&self, parent: &Handle, child: NodeOrText<Handle>) {
        self.place(parent.index, None, child);
    }

    fn append_based_on_parent_node(
        &self,
        element: &Handle,
        previous: &Handle,
        child: NodeOrText<Handle>,
    ) {
        let parent = self.tree.borrow().0[element.index].parent;
        match parent {
            Some(parent) => self.place(parent, Some(element.index), child),
            None => self.place(previous.index, None, child),
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn pop(&self, node: &Handle) {
        let depth = depth_of(&self.tree.borrow(), node.index);
        self.open.set(depth.saturating_sub(1));
    }

    fn get_template_contents(&self, target: &Handle) -> Handle {
        target.clone()
    }

    fn same_node(&self, one: &Handle, other: &Handle) -> bool {
        one.index == other.index
    }

    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Handle, new: NodeOrText<Handle>) {
        let parent = self.tree.borrow().0[sibling.index].parent;
        if let Some(parent) = parent {
            self.place(parent, Some(sibling.index), new);
        }
    }

    fn add_attrs_if_missing(&self, _: &Handle, _: Vec<Attribute>) {}

    fn remove_from_parent(&self, target: &Handle) {
        self.tree.borrow_mut().unlink(target.index);
    }

    fn reparent_children(&self, node: &Handle, new_parent: &Handle) {
        let mut tree = self.tree.borrow_mut();
        while let Some(child) = tree.0[node.index].first {
            tree.insert(new_parent.index, None, child);
        }
    }
}
