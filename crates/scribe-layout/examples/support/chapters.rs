use scribe_core::{
    Content, Document, DocumentParts, Id, InlineObject, MarkRun, Marks, Node, NodeKind, StyleRef,
    Text, attribute,
};
use scribe_text::synthetic_novel;
use std::error::Error;
use std::sync::Arc;

const NOVEL_SEED: u64 = 5;
const RULEBOOK_WORDS: usize = 20_000;
const RULEBOOK_SEED: u64 = 7;
const TABLE_ROWS: usize = 8;
pub const TABLE_COLUMNS: usize = 5;
const CELL_WORDS: usize = 3;
const NOTE_WORDS: usize = 15;
const PICTURE: (u32, u32) = (1200, 800);
const PICTURE_WIDTH: u32 = 60;
const MARK: &str = "\u{FFFC}";

pub struct Chapter {
    pub document: Document,
    pub words: usize,
    pub first: Id,
    pub middle: Id,
    pub last: Id,
    pub noted: Option<Id>,
    pub middle_cell: Option<Id>,
}

impl Chapter {
    fn of(
        nodes: Vec<Node>,
        body: &[Id],
        noted: &[Id],
        cells: &[Id],
    ) -> Result<Self, Box<dyn Error>> {
        let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
        let words = document.blocks().filter_map(|node| node.text());
        Ok(Self {
            words: words.map(|text| text.as_str().split(' ').count()).sum(),
            first: *body.first().ok_or("an empty chapter")?,
            middle: *body.get(body.len() / 2).ok_or("an empty chapter")?,
            last: *body.last().ok_or("an empty chapter")?,
            noted: noted.get(noted.len() / 2).copied(),
            middle_cell: cells.get(cells.len() / 2).copied(),
            document,
        })
    }
}

pub fn novel(words: usize) -> Result<Chapter, Box<dyn Error>> {
    let paragraphs = synthetic_novel(words, NOVEL_SEED);
    let nodes = paragraphs.iter().map(|text| plain(text));
    let nodes: Vec<Node> = nodes.collect();
    let body: Vec<Id> = nodes.iter().map(|node| node.id).collect();
    Chapter::of(nodes, &body, &[], &[])
}

pub fn rulebook(words: usize) -> Result<Chapter, Box<dyn Error>> {
    let mut writer = Writer::new();
    while writer.written < words {
        writer.add_section()?;
    }
    let holder = Node::container(NodeKind::Notes);
    let holder_id = holder.id;
    writer.nodes.push(holder);
    let notes = writer.notes.into_iter().map(|mut node| {
        if node.kind == NodeKind::Footnote {
            node.parent = Some(holder_id);
        }
        node
    });
    writer.nodes.extend(notes);
    Chapter::of(writer.nodes, &writer.body, &writer.noted, &writer.cells)
}

struct Writer {
    paragraphs: Vec<String>,
    words: Vec<String>,
    next_paragraph: usize,
    next_word: usize,
    written: usize,
    nodes: Vec<Node>,
    notes: Vec<Node>,
    body: Vec<Id>,
    noted: Vec<Id>,
    cells: Vec<Id>,
}

impl Writer {
    fn new() -> Self {
        let paragraphs = synthetic_novel(RULEBOOK_WORDS, RULEBOOK_SEED);
        let words = paragraphs.iter().flat_map(|text| text.split(' '));
        Self {
            words: words.map(ToOwned::to_owned).collect(),
            paragraphs,
            next_paragraph: 0,
            next_word: 0,
            written: 0,
            nodes: Vec::new(),
            notes: Vec::new(),
            body: Vec::new(),
            noted: Vec::new(),
            cells: Vec::new(),
        }
    }

    fn add_section(&mut self) -> Result<(), Box<dyn Error>> {
        let heading = self.take(CELL_WORDS);
        self.nodes
            .push(plain(&heading).styled(StyleRef::Heading(2)));
        self.add_noted_paragraph()?;
        self.add_table();
        self.add_paragraph(None);
        self.nodes.push(picture());
        let around = Node::container(NodeKind::Callout);
        let around = with(around, attribute::CALLOUT_KIND, "sidebar");
        let id = around.id;
        self.nodes.push(around);
        self.add_paragraph(Some(id));
        self.add_paragraph(Some(id));
        self.add_noted_paragraph()
    }

    fn take(&mut self, count: usize) -> String {
        let all = self.words.len();
        let words = (0..count).map(|index| self.words[(self.next_word + index) % all].as_str());
        let taken = words.collect::<Vec<_>>().join(" ");
        self.next_word += count;
        self.written += count;
        taken
    }

    fn next_paragraph(&mut self) -> String {
        let text = self.paragraphs[self.next_paragraph % self.paragraphs.len()].clone();
        self.next_paragraph += 1;
        self.written += text.split(' ').count();
        text
    }

    fn add_paragraph(&mut self, parent: Option<Id>) {
        let node = plain(&self.next_paragraph());
        self.body.push(node.id);
        self.nodes.push(match parent {
            Some(parent) => node.inside(parent),
            None => node,
        });
    }

    fn add_noted_paragraph(&mut self) -> Result<(), Box<dyn Error>> {
        let text = self.next_paragraph();
        let note = Node::container(NodeKind::Footnote);
        let words = plain(&self.take(NOTE_WORDS)).styled(StyleRef::Footnote);
        let marked = Node::paragraph(marked(&text, note.id)?);
        self.noted.push(marked.id);
        self.nodes.push(marked);
        let words = words.inside(note.id);
        self.notes.extend([note, words]);
        Ok(())
    }

    fn add_table(&mut self) {
        let table = Node::container(NodeKind::Table);
        let table_id = table.id;
        self.nodes.push(with(table, "style", "grey-lines"));
        for _ in 0..TABLE_ROWS {
            let row = Node::container(NodeKind::Row).inside(table_id);
            let row_id = row.id;
            self.nodes.push(row);
            for _ in 0..TABLE_COLUMNS {
                let cell = Node::container(NodeKind::Cell).inside(row_id);
                let text = plain(&self.take(CELL_WORDS)).inside(cell.id);
                self.cells.push(text.id);
                self.nodes.extend([cell, text]);
            }
        }
    }
}

fn plain(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

fn with(node: Node, name: &str, value: impl Into<serde_json::Value>) -> Node {
    Node {
        attributes: node.attributes.with(name, Some(value.into())),
        ..node
    }
}

fn picture() -> Node {
    let node = Node::new(NodeKind::Image, Content::Leaf);
    let node = with(node, "asset", "picture");
    let node = with(node, "pixelWidth", PICTURE.0);
    with(with(node, "pixelHeight", PICTURE.1), "width", PICTURE_WIDTH)
}

fn marked(text: &str, note: Id) -> Result<Text, Box<dyn Error>> {
    let mark = Marks {
        object: Some(Arc::new(InlineObject::footnote_mark(note))),
        ..Marks::default()
    };
    let length = u32::try_from(text.chars().count())?;
    let runs = [(length, Marks::default()), (1, mark)];
    let runs = runs.map(|(length, marks)| MarkRun { length, marks });
    Ok(Text::from_runs(&format!("{text}{MARK}"), runs.to_vec()).ok_or("the runs do not fit")?)
}
