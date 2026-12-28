use crate::documents::{annotation, build, documents, marked, paragraph, runs};
use crate::export::{listed, notes, object, with};
use crate::word_export::{
    annotated, change, holds, keep_sample, parts_of, sample, with_book, with_running_texts, within,
};
use odist_core::{
    Annotation, AnnotationMark, AnnotationRole, AnnotationSet, Document, Id, InlineObject,
    ListItem, ListKind, Look, Marks, Node, NotePlace, PageNumberFormat, PageNumberPosition,
    PageSetup, ParagraphBreak, StyleRef, StyleSheet, attribute,
};
use odist_interchange::{WriteError, write_open_document};
use proptest::prelude::*;
use serde_json::json;

pub fn written(chapters: Vec<Document>, sheet: &StyleSheet, setup: PageSetup) -> Vec<u8> {
    with_book(chapters, sheet, setup, |book, find| {
        write_open_document(book, &mut |chapter, id| find(chapter, id), &|| false).unwrap()
    })
}

fn kept(name: &str, document: Document, setup: PageSetup) -> (String, String) {
    let file = written(vec![document], &StyleSheet::default(), setup);
    keep_sample(name, &file);
    let mut parts = parts_of(file);
    let mut take = |name: &str| parts.remove(name).unwrap();
    (take("content.xml"), take("styles.xml"))
}

fn content(name: &str, document: Document) -> String {
    kept(name, document, PageSetup::default()).0
}

fn is_in_order(text: &str, parts: &[&str]) {
    let mut from = 0;
    for part in parts {
        let found = text[from..].find(part);
        from += found.unwrap_or_else(|| panic!("{part} is missing or too early in {text}"));
        from += part.len();
    }
}

#[test]
fn a_book_with_everything_is_written() {
    let (chapters, sheet) = sample();
    for (index, chapter) in chapters.iter().enumerate() {
        let file = written(vec![chapter.clone()], &sheet, PageSetup::default());
        keep_sample(&format!("{index}.odt"), &file);
    }
    let file = written(chapters, &sheet, PageSetup::default());
    keep_sample("book.odt", &file);
    assert!(file[30..].starts_with(b"mimetypeapplication/vnd.oasis.opendocument.text"));
    let parts = parts_of(file);
    holds(
        &parts["content.xml"],
        &[
            "<text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\">",
            "table:number-rows-spanned=\"2\"",
            "table:number-columns-spanned=\"2\"",
            "<table:covered-table-cell/>",
            "<table:table-header-rows>",
            "table:name=\"Box Warning ",
            "table:name=\"Box Quest ",
            "xlink:href=\"#_Ref",
            "xlink:href=\"Pictures/image1.png\"",
            "<svg:desc>",
            "<text:bookmark-ref text:reference-format=\"page\" ",
            "fo:column-count=\"2\"",
        ],
    );
    holds(
        &parts["META-INF/manifest.xml"],
        &["manifest:full-path=\"Pictures/image1.png\" manifest:media-type=\"image/png\""],
    );
    holds(
        &parts["meta.xml"],
        &["<dc:title>Book &amp; more</dc:title>"],
    );
}

#[test]
fn spaces_tabs_and_line_breaks_survive() {
    let node = paragraph(" two  spaces\tand\u{2028} a line");
    let written = content("spaces.odt", build(vec![node]));
    holds(
        &written,
        &["><text:s/>two <text:s/>spaces<text:tab/>and<text:line-break/><text:s/>a line</text:p>"],
    );
}

#[test]
fn changes_are_kept_beside_the_text() {
    let (added, insertion) = change(AnnotationRole::Insertion, None);
    let (cut, deletion) = change(AnnotationRole::Deletion, None);
    let (changed, formatting) = change(AnnotationRole::Formatting, Some(Marks::of(Look::ITALIC)));
    let plain = Marks::default;
    let begins = |node: Node, marks: &AnnotationSet| Node {
        annotations: marks.clone(),
        ..node
    };
    let formatted = Marks {
        look: Look::BOLD,
        ..within(&formatting)
    };
    let nodes = vec![
        runs(&[
            ("a", plain()),
            ("new", within(&insertion)),
            ("old", within(&deletion)),
            ("look", formatted),
        ]),
        begins(paragraph("after an added break"), &insertion),
        paragraph("Joined heading").styled(StyleRef::Heading(1)),
        begins(paragraph("with its text"), &deletion),
        paragraph("before"),
        begins(marked("gone", within(&deletion)), &deletion),
        paragraph("Next heading").styled(StyleRef::Heading(2)),
    ];
    let written = content("changes.odt", annotated(nodes, vec![added, cut, changed]));
    let (regions, body) = written.split_once("</text:tracked-changes>").unwrap();
    assert_eq!(regions.matches("<text:insertion>").count(), 2);
    assert_eq!(regions.matches("<text:format-change>").count(), 1);
    holds(
        regions,
        &[
            "<dc:creator>Ann</dc:creator><dc:date>2025-12-23T00:00:00Z</dc:date>",
            "</office:change-info><text:p>old</text:p></text:deletion>",
            "text:track-changes=\"false\"",
            "<text:p text:style-name=\"Heading_20_1\"/><text:p text:style-name=\"Standard\"/>",
        ],
    );
    is_in_order(
        body,
        &[
            ">a<text:change-start ",
            "/>new<text:change-end ",
            "<text:change ",
            "look</text:span><text:change-end ",
            "<text:change-start ",
            "/></text:p>",
            "<text:change-end ",
            "after an added break</text:p><text:h ",
            "Joined heading<text:change ",
            "/>with its text</text:h>",
            "before",
            "<text:h text:style-name=\"Heading_20_2\"",
        ],
    );
    assert!(!body.contains("gone") && !body.contains("old"));
}

#[test]
fn comments_stand_around_their_words() {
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
    let node = runs(&[
        ("a", Marks::default()),
        ("bc", marks),
        ("d", Marks::default()),
    ]);
    let written = content("comments.odt", annotated(vec![node], vec![asked, reply]));
    is_in_order(
        &written,
        &[
            ">a<office:annotation office:name=\"Comment1\" loext:resolved=\"true\">",
            "<dc:creator>Ann Lee</dc:creator>",
            "<text:p>why?</text:p></office:annotation>",
            "<office:annotation office:name=\"Comment1_0\" loext:resolved=\"true\" \
             loext:parent-name=\"Comment1\">",
            "<text:p>because</text:p><text:p>of this</text:p></office:annotation>bc",
            "<office:annotation-end office:name=\"Comment1_0\"/>",
            "<office:annotation-end office:name=\"Comment1\"/>d",
        ],
    );
}

#[test]
fn notes_follow_the_place_set_for_the_page() {
    let id = Id::generate();
    let mark = || Node::paragraph(object(InlineObject::footnote_mark(id), Look::default()));
    let mut nodes = vec![mark(), mark()];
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
        let sheet = StyleSheet::default();
        let other = build(vec![paragraph("other")]);
        let file = written(vec![document.clone(), other], &sheet, setup);
        keep_sample(&format!("{name}.odt"), &file);
        let content = &parts_of(file)["content.xml"];
        is_in_order(
            content,
            &[
                &format!("text:note-class=\"{name}\"><text:note-citation>1<"),
                "small print</text:p></text:note-body></text:note>",
                "<text:note-ref ",
            ],
        );
        assert_eq!(content.matches("small print").count(), 1);
        let is_gathered = content.contains("<text:notes-configuration ");
        assert_eq!(is_gathered, name == "endnote");
    }
}

#[test]
fn lists_are_nested_and_keep_their_numbers() {
    let item = |kind, level| ListItem::new(kind, level);
    let from_three = ListItem {
        start: Some(3),
        ..item(ListKind::Number, 0)
    };
    let nodes = vec![
        listed("three", from_three),
        listed("inner", item(ListKind::Number, 1)),
        listed("more of inner", item(ListKind::Continuation, 1)),
        listed("four", item(ListKind::Number, 0)),
        paragraph("between"),
        listed("deep", item(ListKind::Bullet, 2)),
        listed("task", item(ListKind::Task, 0)),
        listed("bullet", item(ListKind::Bullet, 0)),
    ];
    let written = content("lists.odt", build(nodes));
    is_in_order(
        &written,
        &[
            "<text:list text:style-name=\"Odist_20_Numbers\"><text:list-item text:start-value=\"3\">",
            "three</text:p><text:list ",
            "inner</text:p><text:p ",
            "more of inner</text:p></text:list-item></text:list></text:list-item><text:list-item>",
            "four</text:p></text:list-item></text:list><text:p ",
            "between",
            "<text:list text:style-name=\"Odist_20_Bullets\"><text:list-item><text:list ",
            "deep</text:p></text:list-item></text:list></text:list-item></text:list></text:list-item>",
            "<text:list text:style-name=\"Odist_20_Tasks\">",
            "<text:list text:style-name=\"Odist_20_Bullets\">",
        ],
    );
}

#[test]
fn pages_carry_their_size_numbers_and_breaks() {
    let page = with(
        paragraph("two"),
        attribute::BREAK,
        ParagraphBreak::Page.name(),
    );
    let setup = PageSetup {
        landscape: true,
        page_numbers: true,
        page_number_position: PageNumberPosition::TopRight,
        page_number_format: PageNumberFormat::LowerRoman,
        first_page_number: 5,
        number_first_page: false,
        ..PageSetup::default()
    };
    let document = build(vec![paragraph("one"), page]);
    let (content, styles) = kept("pages.odt", document, setup);
    holds(
        &content,
        &[
            "style:master-page-name=\"First_20_Page\"",
            "style:page-number=\"5\"",
            "fo:break-before=\"page\"",
        ],
    );
    holds(
        &styles,
        &[
            "style:print-orientation=\"landscape\"",
            "style:num-format=\"i\"",
            "<style:header><text:p ",
            "style:next-style-name=\"Standard\"",
        ],
    );
}

#[test]
fn a_table_of_contents_can_be_renewed() {
    let nodes = vec![
        Node::contents(),
        paragraph("Later").styled(StyleRef::Heading(1)),
    ];
    let written = content("contents.odt", build(nodes));
    is_in_order(
        &written,
        &[
            "<text:table-of-content ",
            "<text:table-of-content-entry-template text:outline-level=\"1\" ",
            "<text:index-body>",
            "Later<text:tab/>2</text:a></text:p></text:index-body>",
            "<text:h ",
        ],
    );
}

#[test]
fn an_export_can_be_cancelled() {
    let chapters = vec![build(vec![paragraph("one")])];
    let sheet = StyleSheet::default();
    let stopped = with_book(chapters, &sheet, PageSetup::default(), |book, _| {
        write_open_document(book, &mut |_, _| None, &|| true)
    });
    assert!(matches!(stopped, Err(WriteError::Cancelled)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn every_document_can_be_written(one in documents(), other in documents()) {
        let file = written(vec![one, other], &StyleSheet::default(), PageSetup::default());
        if std::env::var_os("ODIST_SAMPLES").is_some() {
            keep_sample(&format!("random/{}.odt", Id::generate()), &file);
        }
        let parts = parts_of(file);
        let content = &parts["content.xml"];
        let count = |tag: &str| content.matches(tag).count();
        prop_assert_eq!(count("<text:change-start "), count("<text:change-end "));
        prop_assert!(count("<office:annotation-end ") <= count("<office:annotation "));
        prop_assert!(!content.contains("<table:table-cell></table:table-cell>"));
    }
}

#[test]
fn headers_and_footers_change_with_the_chapter_and_the_page() {
    let mut chapters = vec![];
    for name in ["one", "two", "three"] {
        let mut nodes = vec![paragraph(name).styled(StyleRef::Heading(1))];
        nodes.extend((0..60).map(|_| paragraph(&"words of a page ".repeat(9))));
        chapters.push(build(nodes));
    }
    let setup = with_running_texts(PageSetup {
        page_number_position: PageNumberPosition::BottomRight,
        ..PageSetup::default()
    });
    let sheet = StyleSheet::default();
    let file = written(chapters.clone(), &sheet, setup.clone());
    keep_sample("heads.odt", &file);
    let parts = parts_of(file);
    let styles = &parts["styles.xml"];
    holds(
        styles,
        &[
            "<style:master-page style:name=\"Standard\" style:page-layout-name=\"PageHeaderFooter\"",
            "style:name=\"Chapter_20_2\"",
            "style:next-style-name=\"Chapter_20_2\"",
            "Book<text:tab/><text:tab/>Chapter 3</text:p></style:header>",
            "Ann &amp; Lee",
        ],
    );
    let content = &parts["content.xml"];
    for master in ["First_20_Page", "First_20_Page_20_2", "First_20_Page_20_3"] {
        holds(content, &[&format!("style:master-page-name=\"{master}\"")]);
    }

    let differing = PageSetup {
        left_pages_differ: true,
        running_text_on_first_page: true,
        left_running_texts: setup.running_texts.mirrored(),
        ..setup
    };
    let file = written(chapters, &sheet, differing);
    keep_sample("heads-left.odt", &file);
    let parts = parts_of(file);
    holds(
        &parts["styles.xml"],
        &["<style:header-left><text:p text:style-name=\"HeadTabs\">Chapter 1<text:tab/>"],
    );
    assert!(!parts["styles.xml"].contains("First_20_Page"));
}
