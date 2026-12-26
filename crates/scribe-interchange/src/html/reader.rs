use super::HtmlImport;
use super::line::{Line, Spacing};
use super::lists::{CHECKED, Lists, OpenItem, UNCHECKED, WordLists};
use super::sheet::Sheet;
use super::style::{BoxStyle, ElementStyle, TextStyle};
use super::tree::{Content, Element, Tree};
use crate::ImportError;
use crate::budget::Budget;
use scribe_core::style::{LineSpacing, LineSpacingRule, MAX_PARAGRAPH_SPACE};
use scribe_core::{
    Alignment, CellSide, Document, DocumentParts, Id, ListItem, ListKind, MAX_INDENT, Marks, Node,
    NodeKind, ParagraphBreak, StyleRef, Text, attribute,
};
use serde_json::Value;

const DEEPEST_ELEMENT: usize = 150;
const LEAST_LENGTH: f64 = 0.75;
const PROPORTIONS: [f64; 2] = [0.5, 4.0];
const LINE_HEIGHTS: [f64; 2] = [1.0, 200.0];
const CHECKBOX_LENGTH: usize = 2;
const FOOTNOTE_ID: &str = "footnote-";
const WORD_NOTES: [&str; 2] = ["mso-element:footnote", "mso-element:endnote"];

pub struct Reader<'a> {
    pub(super) tree: &'a Tree,
    pub(super) budget: &'a Budget,
    pub(super) nodes: Vec<Node>,
    pub(super) around: Surroundings,
    pub(super) table_depth: usize,
    pub(super) cell_count: usize,
    sheet: &'a Sheet,
    line: Line,
    word_lists: WordLists,
    pictures_left_out: usize,
    depth: usize,
}

#[derive(Default)]
pub struct Surroundings {
    pub parent: Option<Id>,
    pub block: Block,
    pub starts_page: bool,
    lists: Lists,
    item: Option<OpenItem>,
    word_list: Option<String>,
}

impl Surroundings {
    pub fn of_cell(cell: Id, block: Block) -> Self {
        Self {
            parent: Some(cell),
            block,
            ..Self::default()
        }
    }
}

#[derive(Clone, Default)]
pub struct Block {
    pub style: StyleRef,
    alignment: Alignment,
    space_before: Option<f64>,
    space_after: Option<f64>,
    indent_start: Option<f64>,
    indent_end: Option<f64>,
    first_line_indent: Option<f64>,
    line_spacing: Option<LineSpacing>,
    holds_blocks: bool,
}

impl Block {
    pub fn of(style: StyleRef, text: &TextStyle, shape: &BoxStyle) -> Self {
        let (start, end) = if text.is_rtl {
            (CellSide::Right, CellSide::Left)
        } else {
            (CellSide::Left, CellSide::Right)
        };
        Self {
            style,
            alignment: text.alignment,
            space_before: shape.margin(CellSide::Top),
            space_after: shape.margin(CellSide::Bottom),
            indent_start: shape.margin(start),
            indent_end: shape.margin(end),
            first_line_indent: text.first_line_indent,
            line_spacing: text.line_spacing,
            holds_blocks: false,
        }
    }

    fn drops_bold(&self) -> bool {
        matches!(
            self.style,
            StyleRef::Title | StyleRef::Heading(_) | StyleRef::Caption
        )
    }

    fn write_to(&self, node: &mut Node, is_item: bool) {
        let mut attributes = node
            .attributes
            .with(attribute::ALIGNMENT, self.alignment.to_attribute());
        let mut set = |name, value: Option<f64>, least: f64, most: f64| {
            let value = value.filter(|value| value.abs() >= LEAST_LENGTH);
            let value = value.map(|value| Value::from(value.clamp(least, most)));
            attributes = attributes.with(name, value);
        };
        set(
            attribute::SPACE_BEFORE,
            self.space_before,
            0.0,
            MAX_PARAGRAPH_SPACE,
        );
        set(
            attribute::SPACE_AFTER,
            self.space_after,
            0.0,
            MAX_PARAGRAPH_SPACE,
        );
        if !is_item && self.style != StyleRef::Quote {
            set(attribute::INDENT_START, self.indent_start, 0.0, MAX_INDENT);
            set(attribute::INDENT_END, self.indent_end, 0.0, MAX_INDENT);
            let first = self.first_line_indent;
            set(attribute::FIRST_LINE_INDENT, first, -MAX_INDENT, MAX_INDENT);
        }
        if let Some(LineSpacing { rule, value }) = self.line_spacing {
            let [least, most] = match rule {
                LineSpacingRule::Proportional => PROPORTIONS,
                _ => LINE_HEIGHTS,
            };
            let value = value.clamp(least, most);
            attributes = attributes
                .with(attribute::LINE_SPACING, Some(value.into()))
                .with(attribute::LINE_SPACING_MODE, Some(rule.name().into()));
        }
        node.attributes = attributes;
    }
}

impl<'a> Reader<'a> {
    pub fn new(tree: &'a Tree, sheet: &'a Sheet, budget: &'a Budget) -> Self {
        Self {
            tree,
            budget,
            nodes: Vec::new(),
            around: Surroundings::default(),
            table_depth: 0,
            cell_count: 0,
            sheet,
            line: Line::default(),
            word_lists: WordLists::default(),
            pictures_left_out: 0,
            depth: 0,
        }
    }

    pub fn read(mut self) -> Result<HtmlImport, ImportError> {
        self.read_children(Tree::root(), &TextStyle::default())?;
        self.close_line(true);
        let holds_something = |node: &Node| node.kind == NodeKind::Table || node.text_length() > 0;
        if !self.nodes.iter().any(holds_something) {
            return Err(ImportError::NoContent);
        }
        let parts = DocumentParts::in_order(Id::generate(), self.nodes);
        Ok(HtmlImport {
            document: Document::from_parts(parts)?,
            pictures_left_out: self.pictures_left_out,
        })
    }

    pub(super) fn style_of(
        &self,
        element: &Element,
        around: &TextStyle,
    ) -> Result<ElementStyle, ImportError> {
        self.budget.step()?;
        let rules = self.sheet.of(element, self.budget)?;
        Ok(ElementStyle::of(element, around, &rules))
    }

    pub(super) fn read_children(
        &mut self,
        index: usize,
        around: &TextStyle,
    ) -> Result<(), ImportError> {
        self.depth += 1;
        if self.depth > DEEPEST_ELEMENT {
            return Err(ImportError::TooComplex);
        }
        let tree = self.tree;
        for child in tree.children(index) {
            match tree.content(child) {
                Content::Text(text) => {
                    self.budget.step()?;
                    let marks = self.marks(around);
                    self.line.append(text, &marks, spacing_of(around));
                }
                Content::Element(element) => self.read_element(child, element, around)?,
                Content::Root | Content::Ignored => {}
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn read_element(
        &mut self,
        index: usize,
        element: &Element,
        around: &TextStyle,
    ) -> Result<(), ImportError> {
        let name = element.name();
        if is_skipped(name) {
            return Ok(());
        }
        let style = Box::new(self.style_of(element, around)?);
        if style.shape.is_hidden {
            return Ok(());
        }
        if style.shape.is_list_marker {
            self.read_marker(index);
            return Ok(());
        }
        match name {
            "img" => {
                let is_checkbox = element.attribute("aria-roledescription") == Some("checkbox");
                self.pictures_left_out += usize::from(!is_checkbox);
            }
            "br" if element.attribute("class") == Some("Apple-interchange-newline") => {}
            "br" if style.shape.starts_page => {
                self.close_line(true);
                self.around.starts_page = true;
            }
            "br" => {
                let marks = self.marks(&style.text);
                self.line.break_line(&marks);
            }
            "input" => {
                let is_checkbox = element.attribute("type") == Some("checkbox");
                if let Some(item) = self.around.item.as_mut().filter(|_| is_checkbox) {
                    item.turn_into_task(element.attribute("checked").is_some());
                }
            }
            "hr" => {
                self.close_line(true);
                self.around.starts_page |= style.shape.starts_page;
                if !self.is_before_notes(index) {
                    let style = self.around.block.style;
                    self.add(horizontal_line(style));
                }
            }
            "table" => {
                self.close_line(true);
                self.read_table(index, &style)?;
                self.around.block.holds_blocks = true;
            }
            _ if is_block(name) => self.read_block(index, element, &style)?,
            _ => self.read_children(index, &style.text)?,
        }
        Ok(())
    }

    fn read_block(
        &mut self,
        index: usize,
        element: &Element,
        style: &ElementStyle,
    ) -> Result<(), ImportError> {
        self.close_line(true);
        self.around.starts_page |= style.shape.starts_page;
        let is_list = matches!(element.name(), "ul" | "ol" | "menu" | "dir");
        let inner = self.around.block.style;
        let named = style_named_by(element, inner);
        let named = if is_list && named == StyleRef::Quote {
            StyleRef::Body
        } else {
            named
        };
        let block = Block::of(named, &style.text, &style.shape);
        let outer = std::mem::replace(&mut self.around.block, block);
        let word_list = style.shape.word_list.as_deref();
        if is_list {
            self.around.lists.open(element);
            self.read_children(index, &style.text)?;
            self.close_line(self.around.block.holds_blocks);
            self.around.lists.close();
        } else if element.name() == "li" {
            let item = self.around.lists.item(element, &style.text);
            self.read_item(index, item, &style.text)?;
        } else if let Some(word_list) = word_list {
            let outer = self.around.word_list.replace(word_list.to_owned());
            self.read_item(index, WordLists::item(word_list), &style.text)?;
            self.around.word_list = outer;
        } else {
            self.read_children(index, &style.text)?;
            self.close_line(self.around.block.holds_blocks);
        }
        self.around.block = outer;
        self.around.block.holds_blocks = true;
        Ok(())
    }

    fn read_item(
        &mut self,
        index: usize,
        item: ListItem,
        style: &TextStyle,
    ) -> Result<(), ImportError> {
        let outer = self.around.item.replace(OpenItem::new(item));
        let before = self.nodes.len();
        self.read_children(index, style)?;
        self.close_line(self.around.block.holds_blocks);
        if self.nodes.len() == before {
            self.add_paragraph(Text::default());
        }
        self.around.item = outer;
        Ok(())
    }

    fn read_marker(&mut self, index: usize) {
        let marker = self.text_of(index);
        let list = self.around.word_list.as_deref();
        if let Some((list, open)) = list.zip(self.around.item.as_mut()) {
            open.item = self.word_lists.marked(open.item, list, &marker);
        }
    }

    fn text_of(&self, index: usize) -> String {
        let mut out = String::new();
        let mut open = vec![index];
        while let Some(index) = open.pop() {
            if let Content::Text(text) = self.tree.content(index) {
                out.push_str(text);
            }
            let children: Vec<usize> = self.tree.children(index).collect();
            open.extend(children.into_iter().rev());
        }
        out
    }

    fn is_before_notes(&self, index: usize) -> bool {
        let next = self.tree.next_element(index);
        let Some((next, element)) = next.and_then(|next| Some((next, self.tree.element(next)?)))
        else {
            return false;
        };
        let style = element.attribute("style").unwrap_or_default();
        let mut children = self.tree.children(next);
        let first = children.find_map(|child| self.tree.element(child));
        let id = first.and_then(|first| first.attribute("id"));
        WORD_NOTES.iter().any(|notes| style.contains(notes))
            || element.name() == "ol" && id.is_some_and(|id| id.starts_with(FOOTNOTE_ID))
    }

    fn marks(&self, style: &TextStyle) -> Marks {
        style.marks(self.around.block.drops_bold())
    }

    pub(super) fn close_line(&mut self, drops_space: bool) {
        let line = std::mem::take(&mut self.line);
        if line.is_empty() || drops_space && line.is_only_space() {
            return;
        }
        let mut dropped = 0;
        if let Some(open) = self.around.item.as_mut().filter(|open| !open.is_started) {
            let may_be_task = matches!(open.item.kind, ListKind::Bullet | ListKind::Task);
            let checkbox = line.starts_with(&[UNCHECKED, CHECKED]);
            if let Some(checkbox) = checkbox.filter(|_| may_be_task) {
                open.turn_into_task(checkbox == 1);
                dropped = CHECKBOX_LENGTH;
            }
        }
        self.add_paragraph(line.into_text(dropped));
    }

    pub(super) fn add_paragraph(&mut self, text: Text) {
        let item = self.around.item.as_mut().map(OpenItem::next);
        let mut node = Node::paragraph(text).styled(self.around.block.style);
        self.around.block.write_to(&mut node, item.is_some());
        node.attributes = node
            .attributes
            .with(attribute::LIST, item.map(ListItem::to_attribute));
        self.add(node);
    }

    pub(super) fn add(&mut self, node: Node) {
        let parent = self.around.parent;
        let mut node = node.inside(parent);
        if std::mem::take(&mut self.around.starts_page) && parent.is_none() {
            let page = ParagraphBreak::Page.name();
            node.attributes = node.attributes.with(attribute::BREAK, Some(page.into()));
        }
        self.nodes.push(node);
    }
}

fn horizontal_line(around: StyleRef) -> Node {
    let line = Node::horizontal_line();
    match around {
        StyleRef::Quote | StyleRef::Footnote => line.styled(around),
        _ => line,
    }
}

fn spacing_of(style: &TextStyle) -> Spacing {
    Spacing {
        keeps_spaces: style.keeps_spaces,
        keeps_lines: style.keeps_lines,
        is_spacer: style.is_spacer,
    }
}

fn style_named_by(element: &Element, around: StyleRef) -> StyleRef {
    match element.name() {
        "h1" => return StyleRef::Heading(1),
        "h2" => return StyleRef::Heading(2),
        "h3" => return StyleRef::Heading(3),
        "h4" => return StyleRef::Heading(4),
        "h5" => return StyleRef::Heading(5),
        "h6" => return StyleRef::Heading(6),
        "blockquote" => return StyleRef::Quote,
        "caption" | "figcaption" => return StyleRef::Caption,
        _ => {}
    }
    let classes = element.attribute("class").unwrap_or_default();
    let named = classes.split_ascii_whitespace().find_map(|class| {
        Some(match class {
            "MsoTitle" => StyleRef::Title,
            "MsoSubtitle" => StyleRef::Subtitle,
            "MsoQuote" | "MsoIntenseQuote" => StyleRef::Quote,
            "MsoCaption" => StyleRef::Caption,
            _ => return None,
        })
    });
    named.unwrap_or(around)
}

fn is_skipped(name: &str) -> bool {
    matches!(
        name,
        "head"
            | "script"
            | "style"
            | "title"
            | "template"
            | "noscript"
            | "svg"
            | "math"
            | "iframe"
            | "object"
            | "video"
            | "audio"
            | "canvas"
            | "select"
            | "textarea"
    )
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "body"
            | "caption"
            | "center"
            | "dd"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hgroup"
            | "html"
            | "legend"
            | "li"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "summary"
            | "ul"
    )
}
