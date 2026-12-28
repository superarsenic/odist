use crate::documents::{annotation, build, documents, marked, paragraph, runs};
use crate::export::{PICTURE, callout, listed, notes, object, picture, styled, table, with};
use odist_core::style::{BoxStyleRef, CharacterChanges, ParagraphChanges};
use odist_core::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, CharacterStyleRef, ColorChoice,
    Document, DocumentParts, Id, InlineObject, ListItem, ListKind, Look, Marks, NamedColor, Node,
    NodeKind, NotePlace, PageNumberPosition, PageSetup, ParagraphBreak, RunningText, RunningTexts,
    StyleRef, StyleSheet, attribute,
};
use odist_interchange::{
    Asset, Book, BookChapter, LinkTarget, PageNumbers, WriteError, write_word,
};
use proptest::prelude::*;
use quick_xml::events::Event;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::sync::Arc;

const SMALL: &[u8] = include_bytes!("samples/small.png");

type Parts = BTreeMap<String, String>;

fn place_of_link(address: &str) -> Option<LinkTarget> {
    let (document, paragraph) = address.strip_prefix("place:")?.split_once('#')?;
    Some((Id::parse(document)?, Id::parse(paragraph)))
}

type Find<'a> = &'a mut dyn FnMut(usize, &str) -> Option<Asset>;

pub fn with_book<T>(
    chapters: Vec<Document>,
    sheet: &StyleSheet,
    setup: PageSetup,
    write: impl FnOnce(&Book, Find) -> T,
) -> T {
    let chapters: Vec<BookChapter> = chapters
        .into_iter()
        .enumerate()
        .map(|(index, document)| BookChapter {
            name: format!("Chapter {}", index + 1).into(),
            document,
        })
        .collect();
    let mut pages = PageNumbers::new();
    for chapter in &chapters {
        for (index, node) in chapter.document.blocks().enumerate() {
            pages.insert((chapter.document.id(), node.id), (index + 1).to_string());
        }
    }
    let book = Book {
        title: "Book & more",
        project: "Book",
        chapters: &chapters,
        sheet,
        setup,
        language: Some("en-GB"),
        created_ms: Some(1_766_448_000_000),
        pages: &pages,
        place_of_link,
    };
    let mut find = |_: usize, id: &str| {
        let is_known = id == PICTURE;
        is_known.then(|| Asset::image("image/png", SMALL).unwrap())
    };
    write(&book, &mut find)
}

pub fn written(chapters: Vec<Document>, sheet: &StyleSheet, setup: PageSetup) -> Vec<u8> {
    with_book(chapters, sheet, setup, |book, find| {
        write_word(book, &mut |chapter, id| find(chapter, id), &|| false).unwrap()
    })
}

pub fn keep_sample(name: &str, file: &[u8]) {
    if let Some(folder) = std::env::var_os("ODIST_SAMPLES") {
        std::fs::write(std::path::Path::new(&folder).join(name), file).unwrap();
    }
}

pub fn parts_of(file: Vec<u8>) -> Parts {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut parts = Parts::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        if name.starts_with("word/media/") || name.starts_with("Pictures/") {
            continue;
        }
        let mut text = String::new();
        entry.read_to_string(&mut text).unwrap();
        check(&name, &text);
        parts.insert(name, text);
    }
    parts
}

fn check(name: &str, text: &str) {
    let mut reader = quick_xml::Reader::from_str(text);
    let mut open = 0;
    loop {
        match reader.read_event() {
            Ok(Event::Start(start)) => {
                assert!(start.attributes().all(|one| one.is_ok()), "{name}");
                open += 1;
            }
            Ok(Event::End(_)) => open -= 1,
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => panic!("{name}: {error}\n{text}"),
        }
    }
    assert_eq!(open, 0, "{name}");
}

fn word(nodes: Vec<Node>) -> Parts {
    parts_of(written(
        vec![build(nodes)],
        &StyleSheet::default(),
        PageSetup::default(),
    ))
}

fn body(nodes: Vec<Node>) -> String {
    word(nodes).remove("word/document.xml").unwrap()
}

pub fn holds(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part} is missing in {text}");
    }
}

pub fn change(role: AnnotationRole, former_look: Option<Marks>) -> (Annotation, AnnotationSet) {
    let record = Annotation {
        kind: "change".into(),
        text: "".into(),
        former_look: former_look.map(Arc::new),
        data: json!({ "authorName": "Ann" }),
        ..annotation()
    };
    let mark = AnnotationMark {
        annotation: record.id,
        role,
    };
    (record, AnnotationSet::from_iter([mark]))
}

pub fn annotated(nodes: Vec<Node>, records: Vec<Annotation>) -> Document {
    let parts = DocumentParts {
        annotations: records,
        ..DocumentParts::in_order(Id::generate(), nodes)
    };
    Document::from_parts(parts).unwrap()
}

pub fn within(annotations: &AnnotationSet) -> Marks {
    Marks {
        annotations: annotations.clone(),
        ..Marks::default()
    }
}

fn plain() -> Marks {
    Marks::default()
}

fn body_of(document: Document) -> String {
    let file = written(vec![document], &StyleSheet::default(), PageSetup::default());
    parts_of(file).remove("word/document.xml").unwrap()
}

#[test]
fn text_and_its_looks_are_written() {
    let red = Marks {
        color: Some(ColorChoice::Named(NamedColor::Red)),
        highlight: Some(ColorChoice::Named(NamedColor::Yellow)),
        size_tenths: Some(145),
        ..Marks::of(Look::BOLD | Look::SUPERSCRIPT)
    };
    let written = body(vec![
        runs(&[("a <b>\u{2028}", plain()), ("red", red)]),
        marked("x", styled(CharacterStyleRef::Emphasis)),
    ]);
    holds(
        &written,
        &[
            "<w:t xml:space=\"preserve\">a &lt;b&gt;</w:t><w:br/>",
            "<w:rPr><w:b/><w:bCs/><w:color w:val=\"C62828\"/><w:sz w:val=\"29\"/>\
             <w:szCs w:val=\"29\"/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FFF176\"/>\
             <w:vertAlign w:val=\"superscript\"/></w:rPr>",
            "<w:rStyle w:val=\"Emphasis\"/>",
        ],
    );
}

#[test]
fn a_bold_style_in_a_bold_heading_stays_bold() {
    let strong = || marked("x", styled(CharacterStyleRef::Strong));
    let written = body(vec![strong(), strong().styled(StyleRef::Heading(1))]);
    assert_eq!(written.matches("<w:b/>").count(), 1);
}

#[test]
fn styles_carry_their_names_and_bases() {
    let (scene, spell) = (Id::generate(), Id::generate());
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        let scene = StyleRef::Custom(scene);
        styles
            .paragraphs
            .add(scene, "Scene, dark", Some(StyleRef::Heading(2)));
        let changes = ParagraphChanges {
            bold: Some(false),
            space_before: Some(30.0),
            ..ParagraphChanges::default()
        };
        styles.paragraphs.set_changes(scene, changes);
        let spell = CharacterStyleRef::Custom(spell);
        styles.characters.add(spell, "hyperlink", None);
        let changes = CharacterChanges {
            added: Look::SMALL_CAPS,
            ..CharacterChanges::default()
        };
        styles.characters.set_changes(spell, changes);
    });
    let nodes = vec![paragraph("Dawn").styled(StyleRef::Custom(scene))];
    let parts = parts_of(written(vec![build(nodes)], &sheet, PageSetup::default()));
    holds(
        &parts["word/styles.xml"],
        &[
            "<w:name w:val=\"Scene  dark\"/><w:basedOn w:val=\"Heading2\"/>",
            "<w:name w:val=\"hyperlink 2\"/>",
            "<w:rPr><w:smallCaps/></w:rPr>",
            "<w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/>",
            "<w:outlineLvl w:val=\"0\"/>",
            "<w:rPr><w:b w:val=\"0\"/><w:bCs w:val=\"0\"/></w:rPr>",
            "w:val=\"en-GB\"",
        ],
    );
    holds(
        &parts["word/document.xml"],
        &["<w:pStyle w:val=\"Odist1\"/>"],
    );
}

#[test]
fn an_inserted_or_deleted_stretch_is_a_tracked_change() {
    let (added, insertion) = change(AnnotationRole::Insertion, None);
    let (cut, deletion) = change(AnnotationRole::Deletion, None);
    let (changed, formatting) = change(AnnotationRole::Formatting, Some(Marks::of(Look::ITALIC)));
    let formatted = Marks {
        look: Look::BOLD,
        ..within(&formatting)
    };
    let node = runs(&[
        ("a", plain()),
        ("new", within(&insertion)),
        ("old", within(&deletion)),
        ("look", formatted),
    ]);
    let written = body_of(annotated(vec![node], vec![added, cut, changed]));
    holds(
        &written,
        &[
            "w:author=\"Ann\" w:date=\"2025-12-23T00:00:00Z\"><w:r><w:t xml:space=\"preserve\">new",
            "<w:r><w:delText xml:space=\"preserve\">old</w:delText></w:r></w:del>",
            "<w:rPr><w:b/><w:bCs/><w:rPrChange ",
            "<w:rPr><w:i/><w:iCs/></w:rPr></w:rPrChange></w:rPr>",
        ],
    );
}

#[test]
fn a_tracked_paragraph_break_is_at_the_end_of_the_paragraph_before_it() {
    let (record, marks) = change(AnnotationRole::Insertion, None);
    let split = Node {
        annotations: marks.clone(),
        ..paragraph("two")
    };
    let nodes = vec![paragraph("one"), split, paragraph("three")];
    let written = body_of(annotated(nodes, vec![record.clone()]));
    let place = written.find("<w:rPr><w:ins ").unwrap();
    assert!(place < written.find(">one<").unwrap());

    let whole = Node {
        annotations: marks.clone(),
        ..marked("two", within(&marks))
    };
    let nodes = vec![paragraph("one"), whole, paragraph("three")];
    let written = body_of(annotated(nodes, vec![record]));
    let place = written.find("<w:rPr><w:ins ").unwrap();
    assert!(place > written.find(">one<").unwrap());
    assert!(place < written.find(">two<").unwrap());
}

#[test]
fn comments_and_replies_are_anchored_to_their_text() {
    let asked = Annotation {
        data: json!({ "authorName": "Ann Lee", "resolved": true }),
        ..annotation()
    };
    let reply = Annotation {
        parent: Some(asked.id),
        text: "because\nof this".into(),
        ..annotation()
    };
    let mark = AnnotationMark {
        annotation: asked.id,
        role: AnnotationRole::Range,
    };
    let marks = within(&AnnotationSet::from_iter([mark]));
    let node = runs(&[("a", plain()), ("bc", marks), ("d", plain())]);
    let file = written(
        vec![annotated(vec![node], vec![asked, reply])],
        &StyleSheet::default(),
        PageSetup::default(),
    );
    let parts = parts_of(file);
    holds(
        &parts["word/document.xml"],
        &[
            ">a</w:t></w:r><w:commentRangeStart w:id=\"0\"/><w:commentRangeStart w:id=\"1\"/>",
            ">bc</w:t></w:r><w:commentRangeEnd w:id=\"0\"/>",
            "<w:commentReference w:id=\"1\"/></w:r><w:r><w:t xml:space=\"preserve\">d<",
        ],
    );
    holds(
        &parts["word/comments.xml"],
        &["w:author=\"Ann Lee\"", "w:initials=\"AL\"", ">why?<"],
    );
    holds(
        &parts["word/commentsExtended.xml"],
        &[
            "<w15:commentEx w15:paraId=\"00000001\" w15:done=\"1\"/>",
            "w15:paraId=\"00000002\" w15:paraIdParent=\"00000001\"",
        ],
    );
}

#[test]
fn footnotes_follow_the_place_set_for_the_page() {
    let id = Id::generate();
    let mark = Node::paragraph(object(InlineObject::footnote_mark(id), Look::default()));
    let mut nodes = vec![
        mark.clone(),
        Node {
            id: Id::generate(),
            ..mark
        },
    ];
    nodes.extend(notes(vec![(id, vec![paragraph("small print")])]));
    let document = build(nodes);
    for (note_place, name) in [
        (NotePlace::FootOfPage, "footnote"),
        (NotePlace::EndOfChapter, "endnote"),
    ] {
        let setup = PageSetup {
            note_place,
            ..PageSetup::default()
        };
        let file = written(vec![document.clone()], &StyleSheet::default(), setup);
        let parts = parts_of(file);
        holds(
            &parts["word/document.xml"],
            &[
                &format!("<w:{name}Reference w:id=\"1\"/>"),
                " NOTEREF _Note1_1 ",
            ],
        );
        let notes = &parts[&format!("word/{name}s.xml")];
        holds(notes, &[&format!("<w:{name}Ref/>"), ">small print<"]);
        assert!(!parts["word/document.xml"].contains("small print"));
    }
}

#[test]
fn sections_carry_their_columns_and_breaks() {
    let two = |text| with(paragraph(text), attribute::COLUMNS, 2);
    let page = with(
        paragraph("four"),
        attribute::BREAK,
        ParagraphBreak::Page.name(),
    );
    let written = body(vec![paragraph("one"), two("two"), two("three"), page]);
    let sections: Vec<&str> = written.split("<w:sectPr>").skip(1).collect();
    assert_eq!(sections.len(), 3);
    assert!(sections[0].contains("w:num=\"1\"") && !sections[0].contains("<w:type "));
    assert!(sections[1].contains("w:num=\"2\"") && sections[1].contains("\"continuous\""));
    assert!(sections[2].contains("w:num=\"1\"") && sections[2].contains("\"nextPage\""));
}

#[test]
fn an_export_can_be_cancelled() {
    let chapters = [BookChapter {
        name: "One".into(),
        document: build(vec![paragraph("one")]),
    }];
    let (sheet, pages) = (StyleSheet::default(), PageNumbers::new());
    let book = Book {
        title: "Book",
        project: "Book",
        chapters: &chapters,
        sheet: &sheet,
        setup: PageSetup::default(),
        language: None,
        created_ms: None,
        pages: &pages,
        place_of_link,
    };
    let stopped = write_word(&book, &mut |_, _| None, &|| true);
    assert!(matches!(stopped, Err(WriteError::Cancelled)));
}

pub fn sample() -> (Vec<Document>, StyleSheet) {
    let mut sheet = StyleSheet::default();
    let quest = BoxStyleRef::Custom(Id::generate());
    sheet.change(|styles| styles.boxes.add(quest, "Quest", Some(BoxStyleRef::Tip)));
    let (added, insertion) = change(AnnotationRole::Insertion, None);
    let (cut, deletion) = change(AnnotationRole::Deletion, None);
    let asked = annotation();
    let commented = within(&AnnotationSet::from_iter([AnnotationMark {
        annotation: asked.id,
        role: AnnotationRole::Range,
    }]));
    let note = Id::generate();
    let number = |level| ListItem::new(ListKind::Number, level);
    let bullet = |level| ListItem::new(ListKind::Bullet, level);
    let done = ListItem {
        checked: true,
        ..ListItem::new(ListKind::Task, 0)
    };
    let second = build(vec![
        paragraph("Second chapter").styled(StyleRef::Title),
        paragraph("Later heading").styled(StyleRef::Heading(1)),
        listed("starts again", number(0)),
        paragraph("The end."),
    ]);
    let target = second.blocks().nth(1).unwrap().id;
    let to_second = Marks {
        link: Some(format!("place:{}#{target}", second.id()).into()),
        ..plain()
    };
    let web = Marks {
        link: Some("https://example.org/?a=1&b=2".into()),
        ..plain()
    };
    let mut line = runs(&[
        ("Text with a ", plain()),
        ("comment", commented),
        (", a ", plain()),
        ("link", web),
        (", a ", plain()),
        ("place in the book", to_second),
        (", ", plain()),
        ("new", within(&insertion)),
        ("old", within(&deletion)),
        (" words", plain()),
    ]);
    line = with(line, attribute::ALIGNMENT, "justify");
    let marked_note = Node::paragraph(
        paragraph("A note")
            .text()
            .unwrap()
            .joined(&object(InlineObject::footnote_mark(note), Look::default())),
    );
    let deleted = Node {
        annotations: deletion.clone(),
        ..marked("A deleted paragraph", within(&deletion))
    };
    let mut nodes = vec![
        paragraph("First chapter").styled(StyleRef::Title),
        Node::contents_of_project(),
        paragraph("A heading").styled(StyleRef::Heading(1)),
        line,
        deleted,
        marked_note,
        listed("one", number(0)),
        listed("inner", number(1)),
        listed("inner two", number(1)),
        listed("deep", bullet(2)),
        listed("two", number(0)),
        listed("still two", ListItem::new(ListKind::Continuation, 0)),
        listed("three", number(0)),
        listed("bullet", bullet(0)),
        listed("done", done),
        paragraph("A quote").styled(StyleRef::Quote),
        Node::horizontal_line(),
        with(picture("A small picture").to_block(), "width", 40),
        paragraph("Its caption").styled(StyleRef::Caption),
    ];
    let cell = |text: &str| vec![paragraph(text)];
    let mut grid = table(vec![
        vec![cell("Name"), cell("Cost"), cell("Weight")],
        vec![cell("Tall"), cell("2"), cell("3")],
        vec![cell("Wide")],
    ]);
    let wide = grid.iter().filter(|node| node.kind == NodeKind::Cell);
    let ids: Vec<Id> = wide.map(|node| node.id).collect();
    for node in &mut grid {
        if node.id == ids[3] {
            *node = with(node.clone(), attribute::ROW_SPAN, 2);
        } else if node.id == ids[6] {
            *node = with(node.clone(), attribute::COLUMN_SPAN, 2);
            *node = with(node.clone(), attribute::SHADING, "green");
        } else if node.kind == NodeKind::Table {
            *node = with(node.clone(), attribute::TABLE_STYLE, "plain");
        }
    }
    grid[1] = with(grid[1].clone(), attribute::HEADER, "true");
    nodes.extend(grid);
    nodes.extend(callout("warning", vec![paragraph("Watch out")]));
    nodes.extend(callout(
        &quest.name(),
        [
            vec![paragraph("Find the ring")],
            table(vec![vec![cell("a"), cell("b")]]),
        ]
        .concat(),
    ));
    let two = |text: &str| with(paragraph(text), attribute::COLUMNS, 2);
    nodes.push(two(&"Text in two columns. ".repeat(40)));
    nodes.push(two("More of it."));
    nodes.push(paragraph("One column again."));
    nodes.extend(notes(vec![(note, vec![paragraph("What the note says")])]));
    let first = annotated(nodes, vec![added, cut, asked]);
    (vec![first, second], sheet)
}

#[test]
fn a_book_with_everything_is_written() {
    let (chapters, sheet) = sample();
    let file = written(chapters, &sheet, PageSetup::default());
    keep_sample("book.docx", &file);
    let parts = parts_of(file);
    let document = &parts["word/document.xml"];
    holds(
        document,
        &[
            "<w:vMerge w:val=\"restart\"/>",
            "<w:vMerge/>",
            "<w:gridSpan w:val=\"2\"/>",
            "<w:tblHeader/>",
            "<w:hyperlink w:anchor=\"_Ref",
            " PAGEREF _Ref",
            "<a:blip r:embed=\"rId",
        ],
    );
    assert!(!document.contains("</w:tbl><w:tbl>"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn every_document_can_be_written(one in documents(), other in documents()) {
        let file = written(vec![one, other], &StyleSheet::default(), PageSetup::default());
        let parts = parts_of(file);
        let document = &parts["word/document.xml"];
        prop_assert!(!document.contains("</w:tbl></w:tc>"));
        prop_assert!(!document.contains("</w:tbl><w:tbl>"));
        let count = |tag: &str| document.matches(tag).count();
        prop_assert_eq!(count("<w:commentRangeStart "), count("<w:commentRangeEnd "));
        prop_assert_eq!(count("<w:bookmarkStart "), count("<w:bookmarkEnd "));
    }
}

pub fn with_running_texts(mut setup: PageSetup) -> PageSetup {
    let mut texts = RunningTexts::default();
    texts.put(PageNumberPosition::TopLeft, RunningText::Project);
    texts.put(PageNumberPosition::TopRight, RunningText::Chapter);
    texts.put(
        PageNumberPosition::BottomRight,
        RunningText::own("Ann & Lee"),
    );
    setup.running_texts = texts;
    setup
}

#[test]
fn headers_and_footers_change_with_the_chapter_and_the_page() {
    let chapter = |text: &str| build(vec![paragraph(text)]);
    let chapters = || vec![chapter("one"), chapter("two")];
    let setup = with_running_texts(PageSetup {
        page_number_position: PageNumberPosition::BottomRight,
        ..PageSetup::default()
    });
    let sheet = StyleSheet::default();
    let file = written(chapters(), &sheet, setup.clone());
    keep_sample("heads.docx", &file);
    let parts = parts_of(file);
    let document = &parts["word/document.xml"];
    assert_eq!(document.matches("<w:titlePg/>").count(), 2);
    assert_eq!(
        document
            .matches("<w:headerReference w:type=\"default\"")
            .count(),
        2
    );
    assert_eq!(
        document
            .matches("<w:footerReference w:type=\"default\"")
            .count(),
        1
    );
    assert_eq!(
        document
            .matches("<w:footerReference w:type=\"first\"")
            .count(),
        1
    );
    assert!(!document.contains("w:type=\"even\""));
    holds(
        &parts["word/header1.xml"],
        &["Book", "Chapter 1", "<w:tab w:val=\"right\""],
    );
    let headers = parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/header"));
    assert_eq!(headers.count(), 2);
    let footers = parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/footer"));
    let mut footers: Vec<bool> = footers
        .map(|(_, xml)| xml.contains("Ann &amp; Lee"))
        .collect();
    footers.sort_unstable();
    assert_eq!(footers, [false, true]);

    let differing = PageSetup {
        left_pages_differ: true,
        running_text_on_first_page: true,
        left_running_texts: setup.running_texts.mirrored(),
        ..setup
    };
    let file = written(chapters(), &sheet, differing);
    keep_sample("heads-left.docx", &file);
    let parts = parts_of(file);
    holds(&parts["word/settings.xml"], &["<w:evenAndOddHeaders/>"]);
    let document = &parts["word/document.xml"];
    assert!(!document.contains("w:titlePg"));
    assert_eq!(document.matches("w:type=\"even\"").count(), 3);
}
