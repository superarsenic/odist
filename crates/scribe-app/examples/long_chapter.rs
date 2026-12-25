use gpui::TaskExt;
use scribe_app::{start, trial};
use scribe_core::{Document, DocumentParts, Id, Node, StructureError, StyleRef, Text};
use std::process::ExitCode;

const PARAGRAPHS: usize = 2000;
const PARAGRAPHS_IN_SECTION: usize = 50;
const SENTENCE: &str =
    "The river ran straight through the city, and the bridge keepers were paid in salt. ";
const MOST_SENTENCES: usize = 6;

fn main() -> ExitCode {
    let count = std::env::args().nth(1).and_then(|count| count.parse().ok());
    let chapter = long_chapter(count.unwrap_or(PARAGRAPHS));
    start::run(gpui_platform::application(), |cx| match chapter {
        Ok(chapter) => trial::open(chapter, cx).detach_and_log_err(cx),
        Err(error) => start::give_up(format!("The long chapter is broken: {error}"), cx),
    })
}

fn long_chapter(count: usize) -> Result<Document, StructureError> {
    let nodes = (1..=count).map(paragraph).collect();
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))
}

fn paragraph(number: usize) -> Node {
    if number % PARAGRAPHS_IN_SECTION == 1 {
        let name = format!("{number}. Section");
        return Node::paragraph(Text::plain(&name)).styled(StyleRef::Heading(1));
    }
    let sentences = SENTENCE.repeat(1 + number % MOST_SENTENCES);
    Node::paragraph(Text::plain(&format!("{number}. {}", sentences.trim_end())))
}
