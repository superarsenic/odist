use odist_core::edit::{
    ChapterDetails, language_of_text, set_chapter_language, set_details, set_text_language,
    with_language_in_text,
};
use odist_core::{Document, DocumentParts, Id, Node, Position, Selection, Text, Transaction};

fn document(texts: &[&str]) -> Document {
    let nodes = texts.iter().map(|text| Node::paragraph(Text::plain(text)));
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes.collect())).unwrap()
}

fn node(document: &Document, index: usize) -> Id {
    document.block_at(index).unwrap().id
}

fn languages(document: &Document) -> Vec<(String, Option<String>)> {
    let texts = document.blocks().filter_map(|block| block.text());
    let runs = texts.flat_map(|text| {
        let mut letters = text.as_str().chars();
        let runs = text.runs().iter().map(move |run| {
            let part = letters.by_ref().take(run.length as usize).collect();
            (part, run.marks.language.as_deref().map(ToOwned::to_owned))
        });
        runs.collect::<Vec<_>>()
    });
    runs.collect()
}

fn run(text: &str, language: Option<&str>) -> (String, Option<String>) {
    (text.to_owned(), language.map(ToOwned::to_owned))
}

fn applied(document: &Document, edit: &Transaction) -> Document {
    document.apply(edit).unwrap()
}

#[test]
fn selected_words_get_a_language_and_lose_it_again() {
    let start = document(&["She said bonjour twice"]);
    let id = node(&start, 0);
    let word = Selection {
        anchor: Position::new(id, 9),
        caret: Position::new(id, 16),
    };
    let french = applied(&start, &set_text_language(&start, word, Some("fr")));
    let wanted = [
        run("She said ", None),
        run("bonjour", Some("fr")),
        run(" twice", None),
    ];
    assert_eq!(languages(&french), wanted);
    assert_eq!(language_of_text(&french, word).as_deref(), Some("fr"));
    let plain = applied(&french, &set_text_language(&french, word, None));
    assert_eq!(languages(&plain), languages(&start));
}

#[test]
fn without_a_selection_the_whole_paragraph_changes() {
    let start = document(&["Mae govannen", "Welcome"]);
    let caret = Selection::at(Position::new(node(&start, 0), 4));
    let changed = applied(&start, &set_text_language(&start, caret, Some("zxx")));
    let wanted = [run("Mae govannen", Some("zxx")), run("Welcome", None)];
    assert_eq!(languages(&changed), wanted);
}

#[test]
fn a_chapter_keeps_its_language_when_its_details_change() {
    let start = document(&["Guten Tag"]);
    let caret = Selection::at(Position::new(node(&start, 0), 0));
    let german = applied(&start, &set_chapter_language(&start, caret, Some("de")));
    assert_eq!(german.language(), Some("de"));
    let details = ChapterDetails {
        title: "Anfang".to_owned(),
        ..ChapterDetails::default()
    };
    let titled = applied(&german, &set_details(&german, caret, &details).unwrap());
    assert_eq!(titled.language(), Some("de"));
    let plain = applied(&titled, &set_chapter_language(&titled, caret, None));
    assert_eq!(plain.language(), None);
}

#[test]
fn text_without_a_language_takes_that_of_the_chapter() {
    let start = document(&["Sie sagte bonjour"]);
    let id = node(&start, 0);
    let word = Selection {
        anchor: Position::new(id, 10),
        caret: Position::new(id, 17),
    };
    let mixed = applied(&start, &set_text_language(&start, word, Some("fr")));
    assert_eq!(with_language_in_text(&mixed), mixed);
    let german = applied(&mixed, &set_chapter_language(&mixed, word, Some("de")));
    assert_eq!(
        languages(&with_language_in_text(&german)),
        [run("Sie sagte ", Some("de")), run("bonjour", Some("fr"))]
    );
}
