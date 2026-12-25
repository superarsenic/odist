use crate::documents::{build, paragraph};
use scribe_core::edit::insert_table;
use scribe_core::{
    Document, LINE_BREAK, Look, Marks, Node, Position, Selection, StyleRef, StyleSheet,
};
use scribe_interchange::{
    Asset, Assets, Cancel, ClipboardContents, ImportError, MAX_HTML_BYTES, MAX_PASTED_TEXT_BYTES,
    Paste, PasteContent, PasteLook, PasteTarget, Picture, read_paste, to_html, to_json,
};
use std::time::{Duration, Instant};

const LOOKS: [PasteLook; 3] = [PasteLook::Mine, PasteLook::Original, PasteLook::Plain];

struct Target {
    document: Document,
    selection: Selection,
    sheet: StyleSheet,
}

impl Target {
    fn at_the_end_of(document: Document) -> Self {
        let last = document.last_body_block().unwrap();
        let caret = Position::new(last.id, last.text_length());
        Self {
            selection: Selection::at(caret),
            document,
            sheet: StyleSheet::default(),
        }
    }

    fn text(text: &str) -> Self {
        Self::at_the_end_of(build(vec![paragraph(text)]))
    }

    fn try_read(
        &self,
        contents: &ClipboardContents,
        keeps_look: bool,
    ) -> Result<Option<Paste>, ImportError> {
        let target = PasteTarget {
            document: &self.document,
            selection: self.selection,
            sheet: &self.sheet,
        };
        read_paste(contents, &target, keeps_look, &Cancel::default())
    }

    fn read(&self, contents: &ClipboardContents) -> Paste {
        self.try_read(contents, false).unwrap().unwrap()
    }

    fn pasted(&self, paste: &Paste, look: PasteLook) -> Document {
        let transaction = paste.transaction(look, &self.document, self.selection);
        let document = self.document.apply(&transaction.unwrap()).unwrap();
        assert_eq!(document.validate(), Ok(()));
        document
    }
}

fn html(html: &str) -> ClipboardContents {
    ClipboardContents {
        html: Some(html.to_owned()),
        ..ClipboardContents::default()
    }
}

fn plain(text: &str) -> ClipboardContents {
    ClipboardContents {
        text: Some(text.to_owned()),
        ..ClipboardContents::default()
    }
}

fn texts(document: &Document) -> Vec<String> {
    let nodes = document.blocks().filter_map(|node| node.text());
    nodes.map(|text| text.as_str().to_owned()).collect()
}

fn runs(document: &Document) -> Vec<(u32, Marks)> {
    let first = document.blocks().next().unwrap();
    let runs = first.text().unwrap().runs().iter();
    runs.map(|run| (run.length, run.marks.clone())).collect()
}

fn table_in(document: &Document) -> std::sync::Arc<scribe_core::Table> {
    let nodes = document.roots().iter();
    nodes.filter_map(|id| document.table(*id)).next().unwrap()
}

#[test]
fn pasted_html_has_three_looks() {
    let target = Target::text("typed ");
    let copied = ClipboardContents {
        text: Some("ab".to_owned()),
        ..html("<p style='font-family:\"Comic Neue\",sans-serif;font-size:20px'>a<b>b</b></p>")
    };
    let paste = target.read(&copied);
    assert!(paste.offers_looks);
    assert_eq!(paste.refused, None);
    for look in LOOKS {
        assert_eq!(texts(&target.pasted(&paste, look)), ["typed ab"]);
    }
    let bold = Marks::of(Look::BOLD);
    let mine = runs(&target.pasted(&paste, PasteLook::Mine));
    assert_eq!(mine, [(7, Marks::default()), (1, bold.clone())]);
    let own = |marks: Marks| Marks {
        font: Some("Comic Neue".into()),
        size_tenths: Some(150),
        ..marks
    };
    let original = runs(&target.pasted(&paste, PasteLook::Original));
    let expected = [
        (6, Marks::default()),
        (1, own(Marks::default())),
        (1, own(bold)),
    ];
    assert_eq!(original, expected);
    let plain = runs(&target.pasted(&paste, PasteLook::Plain));
    assert_eq!(plain, [(8, Marks::default())]);
}

#[test]
fn the_setting_decides_the_usual_look() {
    let target = Target::text("");
    let copied = html("<p style='font-size:22pt'>words</p>");
    for (keeps_look, usual) in [(false, PasteLook::Mine), (true, PasteLook::Original)] {
        let paste = target.try_read(&copied, keeps_look).unwrap().unwrap();
        assert_eq!(paste.usual, usual);
        assert!(paste.offers_looks);
    }
}

#[test]
fn looks_are_offered_only_where_they_differ() {
    let body = StyleSheet::default()
        .resolved()
        .paragraph(StyleRef::Body)
        .clone();
    let like_body = html(&format!(
        "<p style='font-family:\"{}\";font-size:{}pt'>same</p>",
        body.font_family, body.font_size
    ));
    let in_body = Target::text("title");
    let paste = in_body.read(&like_body);
    assert!(!paste.offers_looks);
    assert_eq!(paste.original, paste.mine);
    assert!(!in_body.read(&html("<p>bare <b>bold</b></p>")).offers_looks);
    let heading = paragraph("title").styled(StyleRef::Heading(1));
    let in_heading = Target::at_the_end_of(build(vec![heading]));
    let paste = in_heading.read(&like_body);
    assert!(paste.offers_looks);
    assert_eq!(paste.plain, "same");
}

#[test]
fn html_without_plain_text_still_gives_plain_text() {
    let target = Target::text("");
    let paste = target.read(&html("<h1>big</h1><p>one<br>two</p>"));
    assert_eq!(paste.plain, "big\none\ntwo");
    let document = target.pasted(&paste, PasteLook::Plain);
    assert_eq!(texts(&document), ["big", "one", "two"]);
    let styles: Vec<StyleRef> = document.blocks().map(|node| node.style).collect();
    assert_eq!(styles, [StyleRef::Body; 3]);
}

#[test]
fn own_text_comes_back_unchanged_with_its_pictures() {
    let asset = Asset::image("image/png", b"bytes").unwrap();
    let unused = Asset::image("image/png", b"others").unwrap();
    let picture = Picture {
        asset: asset.id(),
        pixel_width: 4,
        pixel_height: 3,
        description: "map".into(),
    };
    let marked = Marks {
        size_tenths: Some(300),
        ..Marks::default()
    };
    let text = scribe_core::Text::marked(&format!("one{LINE_BREAK}two"), marked);
    let fragment = build(vec![Node::paragraph(text), picture.to_block()]);
    let assets: Assets = [(asset.id(), asset.clone()), (unused.id(), unused)].into();
    let target = Target::text("");
    let paste = target.read(&ClipboardContents {
        own: Some(to_json(&fragment, &assets).into()),
        html: Some(to_html(&fragment, &target.sheet, &assets)),
        text: Some("one\r\ntwo\r\nmap".to_owned()),
    });
    assert_eq!(paste.mine, PasteContent::Fragment(fragment));
    assert_eq!(paste.original, paste.mine);
    assert!(!paste.offers_looks);
    assert_eq!(paste.plain, "one\ntwo\nmap");
    assert_eq!(paste.assets, [(asset.id(), asset)].into());
}

#[test]
fn damaged_own_text_falls_back_to_the_other_forms() {
    let target = Target::text("");
    let damaged = ClipboardContents {
        own: Some(b"{\"format\":".to_vec()),
        text: Some("text".to_owned()),
        ..html("<h1>title</h1><p>text</p>")
    };
    let paste = target.read(&damaged);
    assert_eq!(paste.refused, Some(ImportError::NotJson));
    let document = target.pasted(&paste, PasteLook::Mine);
    assert_eq!(
        document.blocks().next().unwrap().style,
        StyleRef::Heading(1)
    );
}

#[test]
fn too_much_html_leaves_the_plain_text_and_the_reason() {
    let target = Target::text("");
    let large = html(&"a".repeat(MAX_HTML_BYTES + 1));
    let refused = target.try_read(&large, false);
    assert_eq!(refused.err(), Some(ImportError::TooLarge));
    let paste = target.read(&ClipboardContents {
        text: Some("text".to_owned()),
        ..large
    });
    assert_eq!(paste.mine, PasteContent::Text("text".to_owned()));
    assert_eq!(paste.refused, Some(ImportError::TooLarge));
    let large = plain(&"a".repeat(MAX_PASTED_TEXT_BYTES + 1));
    let refused = target.try_read(&large, false);
    assert_eq!(refused.err(), Some(ImportError::TooLarge));
}

#[test]
fn an_empty_clipboard_gives_nothing_to_paste() {
    let target = Target::text("");
    for contents in [
        ClipboardContents::default(),
        plain(""),
        html(""),
        html("<style>p{color:red}</style>"),
    ] {
        assert!(target.try_read(&contents, false).unwrap().is_none());
    }
    let only_text = ClipboardContents {
        text: Some("text".to_owned()),
        ..html("<p></p>")
    };
    let paste = target.read(&only_text);
    assert_eq!(paste.mine, PasteContent::Text("text".to_owned()));
    assert_eq!(paste.refused, None);
}

#[test]
fn lines_of_plain_text_become_paragraphs() {
    let target = Target::text("a");
    let paste = target.read(&plain("b\r\nc\rd\ne"));
    for look in LOOKS {
        assert_eq!(texts(&target.pasted(&paste, look)), ["ab", "c", "d", "e"]);
    }
}

#[test]
fn pasting_nothing_as_plain_text_keeps_the_selected_text() {
    let mut target = Target::text("kept");
    target.selection.anchor.offset.0 = 0;
    let picture = Picture {
        asset: "0".repeat(64),
        pixel_width: 4,
        pixel_height: 3,
        description: String::new(),
    };
    let fragment = build(vec![picture.to_block()]);
    let paste = target.read(&ClipboardContents {
        own: Some(to_json(&fragment, &Assets::new()).into()),
        ..ClipboardContents::default()
    });
    assert_eq!(paste.plain, "");
    let transaction = paste.transaction(PasteLook::Plain, &target.document, target.selection);
    assert_eq!(transaction, None);
}

#[test]
fn tabbed_text_fills_cells_only_inside_a_table() {
    let tabbed = plain("x\ty\r\nz\tw\r\n");
    let outside = Target::text("");
    let paste = outside.read(&tabbed);
    assert_eq!(paste.mine, PasteContent::Text("x\ty\nz\tw\n".to_owned()));

    let start = outside.document.clone();
    let inserted = insert_table(&start, outside.selection, 2, 2);
    let document = start.apply(&inserted).unwrap();
    let first = document
        .blocks()
        .find(|node| document.table_at(node.id).is_some())
        .unwrap()
        .id;
    let inside = Target {
        selection: Selection::at(Position::new(first, 0)),
        document,
        ..outside
    };
    let paste = inside.read(&tabbed);
    let document = inside.pasted(&paste, PasteLook::Mine);
    let table = table_in(&document);
    let cells = table.cells().iter().map(|cell| {
        let block = document.node(document.siblings(Some(cell.id))[0]).unwrap();
        block.text().unwrap().as_str().to_owned()
    });
    assert_eq!(cells.collect::<Vec<_>>(), ["x", "y", "z", "w"]);
    assert_eq!(paste.plain, "x\ty\nz\tw\n");
}

#[test]
fn copied_cells_stay_a_table_and_web_pictures_are_counted() {
    let target = Target::text("before");
    let paste = target.read(&html(
        "<h2>Title</h2><table><tr><td>a</td><td><b>b</b></td></tr></table><img src='x.png'>",
    ));
    assert_eq!(paste.pictures_left_out, 1);
    let PasteContent::Fragment(fragment) = &paste.mine else {
        panic!("a fragment was expected");
    };
    assert_eq!(table_in(fragment).column_count(), 2);
}

fn large_contents() -> [ClipboardContents; 2] {
    let nodes = (0..30_000).map(|_| paragraph("some words of a paragraph"));
    let own = to_json(&build(nodes.collect()), &Assets::new());
    [
        html(&"<p style='font-size:20px'>a <b>b</b> c</p>".repeat(30_000)),
        ClipboardContents {
            own: Some(own.into()),
            ..ClipboardContents::default()
        },
    ]
}

fn time_to_stop(contents: &ClipboardContents, after: Duration) -> Duration {
    let cancel = Cancel::default();
    let (contents, asked) = (contents.clone(), cancel.clone());
    let reading = std::thread::spawn(move || {
        let target = Target::text("");
        let target = PasteTarget {
            document: &target.document,
            selection: target.selection,
            sheet: &target.sheet,
        };
        read_paste(&contents, &target, false, &cancel).err()
    });
    std::thread::sleep(after);
    let start = Instant::now();
    asked.ask();
    assert_eq!(reading.join().unwrap(), Some(ImportError::Cancelled));
    start.elapsed()
}

#[test]
fn reading_runs_on_another_thread_and_stops_when_asked() {
    for contents in large_contents() {
        let target = Target::text("");
        let start = Instant::now();
        assert!(target.read(&contents).refused.is_none());
        let whole = start.elapsed();
        let stopping = (0..3).map(|_| time_to_stop(&contents, whole / 10));
        assert!(stopping.min().unwrap() < whole / 2);
    }
}
