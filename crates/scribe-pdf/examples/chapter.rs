#![forbid(unsafe_code)]

#[path = "../tests/support/chapter.rs"]
mod chapter;

use chapter::Chapter;
use scribe_core::{
    Content, Document, DocumentParts, Id, InlineObject, MarkRun, Marks, Node, NodeKind, PageSetup,
    StyleRef, Text, attribute,
};
use scribe_layout::{NotePlace, Overlays};
use scribe_pdf::Details;
use scribe_scene::Bitmap;
use serde_json::{Value, json};
use std::error::Error;
use std::sync::Arc;

const PICTURE: &str = "picture";
const NOTES_AT_FOOT: &str = "foot";
const LOST: &str = "lost";
const PIXELS: (u32, u32) = (420, 240);
const ARROW_SLOPE: u32 = 2;
const OBJECT: &str = "\u{FFFC}";
const WORDS: &str = "The road goes on past the old mill, over the bridge and up to the gate. ";

fn with(node: Node, name: &str, value: impl Into<Value>) -> Node {
    Node {
        attributes: node.attributes.with(name, Some(value.into())),
        ..node
    }
}

fn plain(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

fn item(text: &str, kind: &str, level: u8, checked: bool) -> Node {
    let list = json!({"kind": kind, "level": level, "checked": checked});
    with(plain(text), attribute::LIST, list)
}

fn picture(asset: &str, width: u32) -> Node {
    let node = Node::new(NodeKind::Image, Content::Leaf);
    let node = with(with(node, "asset", asset), "width", width);
    with(with(node, "pixelWidth", PIXELS.0), "pixelHeight", PIXELS.1)
}

fn small_picture(height: u32, position: &str) -> Marks {
    let data = json!({
        "asset": PICTURE, "pixelWidth": PIXELS.0, "pixelHeight": PIXELS.1,
        "height": height, "position": position,
    });
    let kind = "scribe.core/image".into();
    Marks {
        object: Some(Arc::new(InlineObject { kind, data })),
        ..Marks::default()
    }
}

fn paragraph(parts: &[(&str, Marks)]) -> Result<Node, Box<dyn Error>> {
    let runs = parts.iter().map(|(text, marks)| {
        let length = u32::try_from(text.chars().count())?;
        let marks = marks.clone();
        Ok(MarkRun { length, marks })
    });
    let runs: Result<Vec<_>, Box<dyn Error>> = runs.collect();
    let text: String = parts.iter().map(|(text, _)| *text).collect();
    let text = Text::from_runs(&text, runs?).ok_or("the runs do not fit the text")?;
    Ok(Node::paragraph(text))
}

fn beside(words: &str, height: u32, position: &str) -> Result<Node, Box<dyn Error>> {
    paragraph(&[
        (words, Marks::default()),
        (OBJECT, small_picture(height, position)),
        (" ", Marks::default()),
        (words, Marks::default()),
    ])
}

#[derive(Default)]
struct Notes(Vec<(Id, Vec<Node>)>);

impl Notes {
    fn mark(&mut self, blocks: Vec<Node>) -> Marks {
        let id = Id::generate();
        self.0.push((id, blocks));
        Marks {
            object: Some(Arc::new(InlineObject::footnote_mark(id))),
            ..Marks::default()
        }
    }

    fn noted(&mut self, words: &str, note: &str) -> Result<Node, Box<dyn Error>> {
        let mark = self.mark(vec![note_text(note)]);
        paragraph(&[(words, Marks::default()), (OBJECT, mark)])
    }

    fn into_nodes(self) -> Vec<Node> {
        let holder = Node::container(NodeKind::Notes);
        let holder_id = holder.id;
        let mut nodes = vec![holder];
        for (id, blocks) in self.0 {
            nodes.push(Node {
                id,
                ..Node::container(NodeKind::Footnote).inside(holder_id)
            });
            nodes.extend(blocks.into_iter().map(|node| match node.parent {
                Some(_) => node,
                None => node.inside(id),
            }));
        }
        nodes
    }
}

fn note_text(words: &str) -> Node {
    plain(words).styled(StyleRef::Footnote)
}

fn boxed(text: &str) -> [Node; 2] {
    let around = Node::container(NodeKind::Callout);
    let inside = plain(text).inside(around.id);
    [around, inside]
}

fn table(notes: &mut Notes) -> Result<Vec<Node>, Box<dyn Error>> {
    let table = Node::container(NodeKind::Table);
    let mut nodes = Vec::new();
    let contents = [
        [
            (
                "across",
                vec![
                    picture(PICTURE, 100),
                    notes.noted("below it", "The note of a cell.")?,
                ],
            ),
            (
                "up",
                vec![
                    picture(PICTURE, 0),
                    notes.noted("beside it", "The note of a turned cell.")?,
                ],
            ),
            ("down", vec![beside("turned", 100, "")?]),
        ],
        [
            ("across", vec![beside("in a cell", 200, "")?]),
            ("across", vec![picture(LOST, 100)]),
            ("across", vec![custom_block()]),
        ],
    ];
    let table_id = table.id;
    nodes.push(table);
    for cells in contents {
        let row = Node::container(NodeKind::Row).inside(table_id);
        let row_id = row.id;
        nodes.push(row);
        for (direction, blocks) in cells {
            let cell = Node::container(NodeKind::Cell).inside(row_id);
            let cell = with(cell, attribute::TEXT_DIRECTION, direction);
            let cell_id = cell.id;
            nodes.push(cell);
            nodes.extend(blocks.into_iter().map(|node| node.inside(cell_id)));
        }
    }
    Ok(nodes)
}

fn custom_block() -> Node {
    let kind = NodeKind::Unknown("acme.ttrpg/portrait".into());
    with(
        with(Node::new(kind, Content::Leaf), "width", 40),
        "name",
        "The miller",
    )
}

fn nodes() -> Result<Vec<Node>, Box<dyn Error>> {
    let caption = |text: &str| plain(text).styled(StyleRef::Caption);
    let mut notes = Notes::default();
    let long = notes.mark(vec![
        note_text(&WORDS.repeat(9)),
        note_text("A second paragraph of the same note."),
    ]);
    let short = notes.mark(vec![note_text("The second of two marks side by side.")]);
    let mut with_a_box = vec![note_text("A note with a box:")];
    with_a_box.extend(boxed("The box in the note"));
    let with_a_box = notes.mark(with_a_box);
    let mut nodes = vec![
        plain("Pictures and signs").styled(StyleRef::Heading(1)),
        plain("Signs in the text: ◦ ✓ ★ ☐ ☑ → ⇒ ♠ ♥ and 😀."),
        plain("Mathematics: a → b ⇒ c ≤ d ≠ e, ∑ ∞ ∈ ⟨x⟩ ∀ε ∂f ∫ √2 ⇔ ↦ ⊆ ∅."),
        item("A bullet", "bullet", 0, false),
        item("A bullet below it", "bullet", 1, false),
        item("Another below that", "bullet", 2, false),
        item("Done", "task", 0, true),
        item("Not done", "task", 0, false),
        paragraph(&[
            (WORDS, Marks::default()),
            (OBJECT, long),
            (OBJECT, short),
            (" ", Marks::default()),
            (WORDS, Marks::default()),
            (OBJECT, with_a_box),
        ])?,
        picture(PICTURE, 0),
        caption("A picture of its own size"),
        with(picture(PICTURE, 35), attribute::ALIGNMENT, "center"),
        with(
            caption("A third of the width, in the middle"),
            attribute::ALIGNMENT,
            "center",
        ),
        beside(WORDS, 100, "")?,
        beside(WORDS, 400, "")?,
        beside(WORDS, 400, "center")?,
        beside("שלום עולם", 200, "")?,
        paragraph(&[(OBJECT, small_picture(600, ""))])?,
        custom_block(),
        picture(LOST, 50),
        caption("A picture that is lost"),
    ];
    let around = Node::container(NodeKind::Callout);
    let inside = [
        notes.noted("In a box", "The note of a box.")?,
        picture(PICTURE, 40),
        beside("in a box", 200, "")?,
    ];
    let around_id = around.id;
    nodes.push(around);
    nodes.extend(inside.into_iter().map(|node| node.inside(around_id)));
    nodes.push(plain("A table:"));
    nodes.extend(table(&mut notes)?);
    let last_words = WORDS.repeat(50);
    nodes.push(notes.noted(&WORDS.repeat(20), &last_words)?);
    nodes.push(picture(PICTURE, 100));
    nodes.push(caption(&WORDS.repeat(3)));
    nodes.push(notes.noted("The end.", "The last note.")?);
    nodes.extend(notes.into_nodes());
    Ok(nodes)
}

fn arrow_to_the_right() -> Bitmap {
    let (width, height) = PIXELS;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let from_middle = y.abs_diff(height / 2);
            let is_arrow = x + ARROW_SLOPE * from_middle < width * 3 / 4 && x > width / 4;
            let pixel = match (is_arrow, y < height / 4) {
                (true, _) => [200, 40, 40, 255],
                (false, true) => [90, 160, 220, 255],
                (false, false) => [210, 225, 190, 255],
            };
            rgba.extend(pixel);
        }
    }
    Bitmap {
        width,
        height,
        rgba,
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("name the file to write")?;
    let at_foot = std::env::args()
        .nth(2)
        .is_some_and(|word| word == NOTES_AT_FOOT);
    let notes = if at_foot {
        NotePlace::FootOfPage
    } else {
        NotePlace::EndOfChapter
    };
    let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes()?))
        .map_err(|error| format!("{error:?}"))?;
    let mut chapter =
        Chapter::new(document, &PageSetup::default(), notes).ok_or("the chapter has no pages")?;
    let bitmap = Arc::new(arrow_to_the_right());
    chapter.pictures.insert(PICTURE.to_owned(), bitmap);
    let mut pdf = scribe_pdf::Document::new(&Details::default());
    for page in 0..chapter.pages {
        chapter.write_page(&mut pdf, page, Overlays::default(), |_, _| {})?;
    }
    for bookmark in chapter.bookmarks(0) {
        pdf.add_bookmark(bookmark);
    }
    std::fs::write(path, pdf.finish()?.bytes)?;
    Ok(())
}
