use crate::documents::{build, paragraph, runs};
use crate::export::{callout, listed, with};
use crate::exported::sample_chapters;
use odist_core::edit::with_given_tags_in_text;
use odist_core::{
    Alignment, CharacterStyleRef, Document, DocumentParts, Id, LINE_BREAK, ListItem, ListKind,
    Look, MarkRun, Marks, Node, NodeKind, Numbers, OBJECT_CHARACTER, StyleRef, StyleSheet,
    attribute, count_tags, given_tags,
};
use odist_interchange::{
    Asset, Assets, DEFAULT_IMAGE_FOLDER, ImagePath, ImportError, Listed, MarkdownChoices,
    MarkdownImport, Picture, from_json, from_markdown, markdown_with, to_json, to_markdown,
};
use proptest::prelude::*;

fn import(markdown: &str) -> MarkdownImport {
    from_markdown(markdown.as_bytes(), &mut picture).unwrap()
}

fn read(markdown: &str) -> Document {
    import(markdown).document
}

fn picture(path: &ImagePath) -> Option<Picture> {
    path.as_str().starts_with("images/").then(|| Picture {
        asset: "a".repeat(64),
        pixel_width: 40,
        pixel_height: 20,
        description: String::new(),
    })
}

fn texts(document: &Document) -> Vec<String> {
    let shown = |node: &std::sync::Arc<Node>| {
        let text = node.text().map_or("", |text| text.as_str());
        text.replace(LINE_BREAK, "/").replace(OBJECT_CHARACTER, "@")
    };
    document.blocks().map(shown).collect()
}

fn block(document: &Document, index: usize) -> &Node {
    document.blocks().nth(index).unwrap()
}

fn first_runs(markdown: &str) -> Vec<(u32, Marks)> {
    let document = read(markdown);
    let text = block(&document, 0).text().unwrap();
    let runs = text.runs().iter();
    runs.map(|run: &MarkRun| (run.length, run.marks.clone()))
        .collect()
}

fn code() -> Marks {
    Marks {
        style: Some(CharacterStyleRef::Code),
        ..Marks::default()
    }
}

fn link(address: &str) -> Marks {
    Marks {
        link: Some(address.into()),
        ..Marks::default()
    }
}

fn exported(document: &Document) -> String {
    let sheet = StyleSheet::default();
    to_markdown(document, &sheet, &Assets::new(), DEFAULT_IMAGE_FOLDER)
}

fn with_its_tags(document: &Document) -> String {
    let sheet = StyleSheet::default();
    let document = with_given_tags_in_text(document);
    let listed = Listed::own(&document, &sheet);
    let choices = MarkdownChoices {
        with_tags: true,
        ..MarkdownChoices::default()
    };
    markdown_with(&document, &sheet, &Assets::new(), "", &listed, choices)
}

fn tags_of(document: &Document) -> Vec<String> {
    let tags = count_tags(document).into_iter();
    tags.map(|tag| format!("{} {}", tag.name, tag.count))
        .collect()
}

fn number_of(document: &Document, index: usize) -> Option<u32> {
    Numbers::of(document).list_number(block(document, index).id)
}

fn callout_attribute<'a>(document: &'a Document, index: usize, name: &str) -> Option<&'a str> {
    let callout = document.node(block(document, index).parent?)?;
    assert_eq!(callout.kind, NodeKind::Callout);
    callout.attributes.get(name)?.as_str()
}

#[test]
fn headings_and_paragraphs_are_read() {
    let document =
        read("# Part\n\nOne\nline.\n\nSetext\n------\n\nforced\\\nbreak  \nagain\n\n###### Deep\n");
    assert_eq!(
        texts(&document),
        ["Part", "One line.", "Setext", "forced/break/again", "Deep"]
    );
    let styles: Vec<StyleRef> = document.blocks().map(|node| node.style).collect();
    let heading = StyleRef::Heading;
    let body = StyleRef::Body;
    assert_eq!(styles, [heading(1), body, heading(2), body, heading(6)]);
    assert_eq!(texts(&read("")), [""]);
    assert_eq!(texts(&read("\u{FEFF}one\r\ntwo\r\n")), ["one two"]);
    let refused = from_markdown(b"\xFF\xFE", &mut picture);
    assert_eq!(refused, Err(ImportError::NotText));
}

#[test]
fn emphasis_becomes_formatting() {
    let plain = Marks::default;
    let of = Marks::of;
    assert_eq!(
        first_runs("a **b** _c_"),
        [
            (2, plain()),
            (1, of(Look::BOLD)),
            (1, plain()),
            (1, of(Look::ITALIC))
        ]
    );
    assert_eq!(first_runs("***x***"), [(1, of(Look::BOLD | Look::ITALIC))]);
    assert_eq!(first_runs("`x`"), [(1, code())]);
    assert_eq!(first_runs("~~x~~"), [(1, of(Look::STRIKETHROUGH))]);
    assert_eq!(
        first_runs("<u>x</u><sup>y</sup><sub>z</sub>"),
        [
            (1, of(Look::UNDERLINE)),
            (1, of(Look::SUPERSCRIPT)),
            (1, of(Look::SUBSCRIPT))
        ]
    );
    assert_eq!(first_runs("[x](other.md)"), [(1, plain())]);
    assert_eq!(first_runs("[x](javascript:alert)"), [(1, plain())]);
    assert_eq!(
        texts(&read("a &amp; b &mdash; &#65;&#x42; \\*c\\* &unknown;")),
        ["a & b — AB *c* &unknown;"]
    );
}

#[test]
fn links_are_kept_and_addresses_in_the_text_become_links() {
    let site = "https://example.org";
    let plain = Marks::default;
    assert_eq!(
        first_runs("[x](https://example.org) y"),
        [(1, link(site)), (2, plain())]
    );
    assert_eq!(first_runs("<a@b.org>"), [(7, link("mailto:a@b.org"))]);
    assert_eq!(
        first_runs("at https://example.org."),
        [(3, plain()), (19, link(site)), (1, plain())]
    );
    assert_eq!(first_runs("`www.a.org`"), [(9, code())]);
    let written = "[www.a.org](https://example.org)";
    assert_eq!(first_runs(written), [(9, link(site))]);
}

#[test]
fn lists_keep_their_levels_numbers_and_ticks() {
    let document = read("- a\n  - b\n\n    more\n- [x] c\n\n3. d\n4. e\n");
    assert_eq!(texts(&document), ["a", "b", "more", "c", "d", "e"]);
    let items: Vec<ListItem> = document.blocks().filter_map(|node| node.list()).collect();
    let number = ListItem::new(ListKind::Number, 0);
    let ticked = ListItem {
        checked: true,
        ..ListItem::new(ListKind::Task, 0)
    };
    let third = ListItem {
        start: Some(3),
        ..number
    };
    assert_eq!(
        items,
        [
            ListItem::new(ListKind::Bullet, 0),
            ListItem::new(ListKind::Bullet, 1),
            ListItem::new(ListKind::Continuation, 1),
            ticked,
            third,
            number,
        ]
    );
    assert_eq!(number_of(&document, 5), Some(4));
    assert_eq!(
        number_of(&read("1. a\n2. b\n\n<!-- -->\n\n1. c\n"), 2),
        Some(1)
    );
    assert_eq!(
        number_of(&read("1. a\n\n| t |\n|---|\n\n1. c\n"), 2),
        Some(1)
    );
    assert_eq!(number_of(&read("3. [ ] a\n4. b\n"), 1), Some(3));
    assert_eq!(
        texts(&read("- - inner\n-\n- last\n")),
        ["", "inner", "", "last"]
    );
}

#[test]
fn quotes_and_alerts_become_quotes_and_callouts() {
    let document = read(
        "> said\n>\n> again\n\n> [!WARNING]\n> hot\n>\n> - very\n\n> [!CAUTION]\n> stop\n\nafter\n",
    );
    assert_eq!(
        texts(&document),
        ["said", "again", "hot", "very", "stop", "after"]
    );
    assert_eq!(block(&document, 0).style, StyleRef::Quote);
    assert_eq!(block(&document, 1).style, StyleRef::Quote);
    assert_eq!(block(&document, 2).style, StyleRef::Body);
    assert_eq!(block(&document, 2).parent, block(&document, 3).parent);
    let kind = attribute::CALLOUT_KIND;
    let title = attribute::CALLOUT_TITLE;
    assert_eq!(callout_attribute(&document, 2, kind), Some("warning"));
    assert_eq!(callout_attribute(&document, 2, title), None);
    assert_eq!(callout_attribute(&document, 4, title), Some("Caution"));
    assert_eq!(block(&document, 5).parent, None);
}

#[test]
fn tables_become_tables() {
    let document = read("| a | b |\n|:--|--:|\n| **c** | d<br>e |\n| f |\n");
    assert_eq!(texts(&document), ["a", "b", "c", "d/e", "f", "", ""]);
    let table = document.table_at(block(&document, 0).id).unwrap();
    assert_eq!((table.row_count(), table.column_count()), (3, 2));
    assert_eq!(block(&document, 1).alignment(), Alignment::End);
    let bold = block(&document, 2).text().unwrap().runs()[0].marks.clone();
    assert_eq!(bold, Marks::of(Look::BOLD));
    assert_eq!(block(&document, 6).parent, None);
    let is_header = |row| {
        let row = document.node(table.row_id(row).unwrap()).unwrap();
        row.attributes.get("header") == Some(&"true".into())
    };
    assert!(is_header(0) && !is_header(1));
}

#[test]
fn footnotes_go_to_the_end_of_the_chapter() {
    let document =
        read("one[^b] two[^a] again[^B]\n\n[^a]: first\n\n    more\n\n[^b]: second\n\nlast\n");
    assert_eq!(
        texts(&document),
        [
            "one@ two@ again@",
            "last",
            "second",
            "first",
            "more",
            "second"
        ]
    );
    assert_eq!(document.body_blocks().count(), 2);
    assert_eq!(block(&document, 2).style, StyleRef::Footnote);
    let marks = document.footnote_marks();
    let holders: Vec<_> = marks.iter().map(|(note, _)| *note).collect();
    assert_eq!(document.notes().unwrap().children(), holders);
}

#[test]
fn notes_that_nothing_refers_to_stay_in_the_text() {
    let document = read("one [^c]\n\n[^a]: unused [^a]\n\n> [^a]: again\n");
    assert_eq!(texts(&document), ["one [^c]", "unused", "again"]);
    assert!(document.notes().is_none());
    assert_eq!(block(&document, 1).style, StyleRef::Body);
}

#[test]
fn copies_of_a_note_are_bounded() {
    let note = "x".repeat(1024 * 1024);
    let markdown = format!("{}\n\n[^a]: {note}\n", "[^a]".repeat(100));
    let refused = from_markdown(markdown.as_bytes(), &mut picture);
    assert_eq!(refused, Err(ImportError::TooLarge));
}

#[test]
fn code_blocks_keep_their_lines_and_rules_become_lines() {
    let document = read("```cpp\nint a;\n\n    b;\n```\n\n---\n\nnext\n");
    assert_eq!(texts(&document), ["int a;//    b;", "", "next"]);
    assert_eq!(block(&document, 0).text().unwrap().runs()[0].marks, code());
    assert_eq!(block(&document, 1).kind, NodeKind::HorizontalLine);
}

#[test]
fn indented_paragraphs_are_text_and_not_code() {
    let document = read("one\n\n    *two*\n\n        three\n\n- a\n\n      b\n");
    assert_eq!(texts(&document), ["one", "two", "three", "a", "b"]);
    let two = block(&document, 1).text().unwrap();
    assert_eq!(two.runs()[0].marks, Marks::of(Look::ITALIC));
    let list = block(&document, 4).list().map(|item| item.kind);
    assert_eq!(list, Some(ListKind::Continuation));
    let deep = "-      ".repeat(5000) + "x";
    assert!(texts(&read(&deep)).last().unwrap().ends_with('x'));
}

#[test]
fn html_leaves_its_text_and_no_tags() {
    let html = "<div>\n<p>one &amp; <b>two</b></p>\n<p>three</p>\n</div>\n\n<!-- hidden\n\nstill -->\n\na<span title=\"a>b\">b</span>";
    assert_eq!(texts(&read(html)), ["one & two", "three", "ab"]);
    assert_eq!(first_runs("<p><b>x</b></p>"), [(1, Marks::of(Look::BOLD))]);
    assert_eq!(
        texts(&read("<script>\nalert(1)\n</script>\n\nafter")),
        ["after"]
    );
    assert_eq!(texts(&read("a<br/>b <!-- no --> c")), ["a/b  c"]);
    let anchor = "<a href=\"https://a.b?x&amp;y\">z</a>";
    assert_eq!(first_runs(anchor), [(1, link("https://a.b?x&y"))]);
}

#[test]
fn front_matter_is_left_out_but_a_leading_rule_is_kept() {
    let book = "---\ntitle: Book\ntags: [a, b]\n---\n# One\n";
    assert_eq!(texts(&read(book)), ["One"]);
    let ruled = read("---\n\nfirst\n\n---\n");
    assert_eq!(texts(&ruled), ["", "first", ""]);
    let is_line = |index| block(&ruled, index).kind == NodeKind::HorizontalLine;
    assert_eq!([0, 1, 2].map(is_line), [true, false, true]);
}

#[test]
fn every_kind_of_tag_survives_export_and_import() {
    let tagged = |node, names: &[&str]| with(node, attribute::TAGS, names);
    let mut nodes = vec![
        tagged(paragraph("Storm").styled(StyleRef::Heading(1)), &["act-1"]),
        paragraph("#plot at the start, #plot/a_twist inside"),
        tagged(paragraph("Given #sea"), &["Sea", "calm"]),
        tagged(paragraph(""), &["alone"]),
        runs(&[
            ("so ", Marks::default()),
            ("#slanted_too", Marks::of(Look::ITALIC)),
        ]),
        runs(&[("#code", code())]),
        tagged(Node::horizontal_line(), &["ruled"]),
    ];
    let mut boxed = callout("note", vec![paragraph("inside")]);
    boxed[0] = tagged(boxed[0].clone(), &["boss"]);
    nodes.extend(boxed);
    let mut parts = DocumentParts::in_order(Id::generate(), nodes);
    let details = ["plot", "Yes"].as_slice();
    parts.details = parts.details.with(attribute::TAGS, Some(details.into()));
    let document = Document::from_parts(parts).unwrap();
    let written = with_its_tags(&document);
    assert_eq!(
        written,
        "---\ntags: [plot, \"Yes\"]\n---\n\n# Storm #act-1\n\n\
         #plot at the start, #plot/a_twist inside\n\nGiven #sea #calm\n\n#alone\n\n\
         so *#slanted_too*\n\n`#code`\n\n---\n\n#ruled\n\n> [!NOTE]\n> inside\n>\n> #boss\n"
    );
    let again = read(&written);
    assert_eq!(given_tags(again.details()), ["plot", "Yes"]);
    let names = |document: &Document| -> Vec<String> {
        let tags = count_tags(document).into_iter();
        tags.map(|tag| tag.name.to_lowercase()).collect()
    };
    assert_eq!(names(&again), names(&document));
    assert_eq!(with_its_tags(&again), written);
    let escaped = exported(&read("\\#plot and #plot_twist\n"));
    assert_eq!(escaped, "\\#plot and #plot\\_twist\n");
}

#[test]
fn an_underscore_at_the_edge_of_a_tag_stays_escaped() {
    let document = read("#a-\\_b then #c\\_\n");
    assert_eq!(tags_of(&document), ["a-_b 1", "c_ 1"]);
    assert_eq!(with_its_tags(&document), "#a-\\_b then #c\\_\n");
}

#[test]
fn tags_are_read_from_the_properties_in_every_form() {
    let names = |properties: &str| {
        let document = read(&format!("---\n{properties}\n---\nOne\n"));
        assert_eq!(texts(&document), ["One"]);
        let names = given_tags(document.details()).into_iter();
        names.map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(names("title: Book\ntags: [a, \"b\", 'c']"), ["a", "b", "c"]);
    assert_eq!(
        names("tags:\n  - a\n  - '#b'\n- c # why\nother:\n  - d"),
        ["a", "b", "c"]
    );
    assert_eq!(names("tags: a, b"), ["a", "b"]);
    assert_eq!(names("Tags: a b"), ["a", "b"]);
    assert_eq!(names("tags: [a,\n  b,\n  A]\r\nx: y"), ["a", "b"]);
    assert_eq!(names("tags: [story/act, 2024, é]"), ["story/act", "é"]);
    assert_eq!(names("tags:\n  - two words\n  - one"), ["one"]);
    assert_eq!(names("tags: []"), [""; 0]);
    assert_eq!(names("title: tags"), [""; 0]);
    let many: Vec<String> = (0..5000).map(|number| format!("é{number}")).collect();
    let kept = names(&format!("tags: [{}]", many.join(", ")));
    assert_eq!(kept, many[..1000]);
}

#[test]
fn lines_come_back_from_markdown_and_stay_in_their_quotes() {
    let quoted = |node: Node| node.styled(StyleRef::Quote);
    let written = build(vec![
        paragraph("one"),
        Node::horizontal_line(),
        quoted(paragraph("two")),
        quoted(Node::horizontal_line()),
        quoted(paragraph("three")),
        Node::horizontal_line(),
    ]);
    let markdown = exported(&written);
    assert_eq!(
        markdown,
        "one\n\n---\n\n> two\n>\n> ---\n>\n> three\n\n---\n"
    );
    let looks = |document: &Document| -> Vec<(NodeKind, StyleRef)> {
        let blocks = document.blocks();
        blocks.map(|node| (node.kind.clone(), node.style)).collect()
    };
    assert_eq!(looks(&read(&markdown)), looks(&written));
}

#[test]
fn images_are_found_by_their_address_and_others_leave_their_description() {
    let import = import(
        "![A map](<images/a b.png>)\n\nsee ![x](images/x.png) here\n\n![lost](gone.png) ![](https://example.org/web.png)\n\n<img src=\"images/c.png\" alt=\"C\">\n",
    );
    let document = &import.document;
    assert_eq!(texts(document), ["", "see @ here", "lost web.png", ""]);
    let map = Picture::of_block(block(document, 0)).unwrap();
    assert_eq!(map.description, "A map");
    assert_eq!(
        Picture::of_block(block(document, 3)).unwrap().description,
        "C"
    );
    assert_eq!(
        import.missing_images,
        ["gone.png", "https://example.org/web.png"]
    );
    let runs = block(document, 2).text().unwrap().runs();
    assert_eq!(runs[1].marks, link("https://example.org/web.png"));
}

#[test]
fn only_paths_below_the_file_are_looked_up() {
    let mut asked = Vec::new();
    let markdown = "![](a%20b.png) ![](../up.png) ![](C:/c.png) ![](%5C%5Cserver/d.png)";
    let import = from_markdown(markdown.as_bytes(), &mut |path| {
        asked.push(path.to_string());
        None
    });
    assert_eq!(asked, ["a%20b.png", "a b.png", "%5C%5Cserver/d.png"]);
    assert_eq!(
        import.unwrap().missing_images,
        ["a%20b.png", "../up.png", "C:/c.png", "%5C%5Cserver/d.png"]
    );
}

#[test]
fn a_folder_with_a_percent_sign_is_found_again() {
    let asset = Asset::image("image/png", b"foobar").unwrap();
    let id = asset.id();
    let picture = Picture {
        asset: id.clone(),
        pixel_width: 1,
        pixel_height: 1,
        description: String::new(),
    };
    let written = to_markdown(
        &build(vec![picture.to_block()]),
        &StyleSheet::default(),
        &Assets::from([(id, asset)]),
        "50%20off",
    );
    let mut asked = Vec::new();
    from_markdown(written.as_bytes(), &mut |path| {
        asked.push(path.to_string());
        None
    })
    .unwrap();
    assert!(asked[1].starts_with("50%20off/"), "{asked:?}");
}

#[test]
fn marks_beyond_the_hundredth_open_one_are_left_out() {
    for (open, is_italic) in [(99, true), (100, false)] {
        let document = read(&format!("{}<i>x", "<b>".repeat(open)));
        let text = document.first_block().unwrap().text().unwrap();
        let look = text.runs()[0].marks.look;
        assert_eq!(text.as_str(), "x");
        assert!(look.contains(Look::BOLD));
        assert_eq!(look.contains(Look::ITALIC), is_italic, "{open}");
    }
}

#[test]
fn a_damaged_picture_counts_as_missing() {
    let mut damaged = |path: &ImagePath| {
        let found = picture(path)?;
        Some(Picture {
            pixel_width: 0,
            ..found
        })
    };
    let import = from_markdown(b"![x](images/x.png)", &mut damaged).unwrap();
    assert_eq!(texts(&import.document), ["x"]);
    assert_eq!(import.missing_images, ["images/x.png"]);
}

#[test]
fn exported_markdown_reads_back_as_the_same_markdown() {
    for markdown in [
        "# Book\n\n## Part\n\nline\\\nnext\n",
        "a **bold** _it_ *un*real ~~no~~ <u>low</u> `co*de`\n",
        "1. one\n   - inner\n\n   more\n\n2. two\n   - [x] done\n\nafter\n",
        "> [!WARNING]\n> Watch out\n>\n> second\n\n> box\n\nplain\n",
        "before\n\n| x\\|a | b |\n| --- | --- |\n| c | d<br>e |\n\nafter\n",
        "one[^1] two[^2]\n\n[^1]: first\n\n    more\n\n[^2]:\n",
        "see [**the** map](https://example.org/a%20%28b%29) now\n",
        "# In C \\#\n\nno\\![\\^1](https://a.b)\n",
    ] {
        assert_eq!(exported(&read(markdown)), markdown);
    }
}

#[test]
fn deeply_nested_markdown_is_read_without_harm() {
    for piece in [
        "> ",
        "- ",
        "[",
        "*",
        "**a ",
        "<b>",
        "![",
        "> [!NOTE]\n> ",
        "[^a]",
        "`",
        "&",
        "<",
    ] {
        let markdown = piece.repeat(20_000);
        assert_eq!(read(&markdown).validate(), Ok(()), "{piece}");
    }
    let alerts: String = (1..100)
        .map(|depth| "> ".repeat(depth) + "[!NOTE]\n")
        .collect();
    assert_eq!(read(&alerts).validate(), Ok(()));
}

#[test]
fn a_plain_list_item_is_read_back() {
    let item = ListItem::new(ListKind::Bullet, 0);
    let written = exported(&build(vec![listed("a", item), paragraph("b")]));
    assert_eq!(written, "- a\n\nb\n");
    assert_eq!(texts(&read(&written)), ["a", "b"]);
}

fn tagged_text() -> BoxedStrategy<String> {
    "x( |[*_`~.#/-]| #[abé][_ab/-]{0,4}| #a_b|ab){0,6} y".boxed()
}

fn chapter_text() -> BoxedStrategy<String> {
    "[ab1 .)\\-+#>*_`~|\\\\\\[\\]!<&;=:^(\u{2028}éü，”]{0,12}"
        .prop_map(|middle| {
            let is_blank = |letter: char| letter == ' ' || letter == LINE_BREAK;
            let mut text = String::from("x");
            for letter in middle.chars() {
                if !(is_blank(letter) && text.ends_with(is_blank)) {
                    text.push(letter);
                }
            }
            text + "y"
        })
        .boxed()
}

fn chapter_block(text: BoxedStrategy<String>) -> impl Strategy<Value = Node> {
    let marks = prop::sample::select(vec![
        Marks::of(Look::BOLD),
        Marks::of(Look::ITALIC),
        Marks::of(Look::STRIKETHROUGH),
        Marks::of(Look::BOLD | Look::ITALIC),
        code(),
    ]);
    let ends = any::<(prop::sample::Index, prop::sample::Index)>();
    let kinds = (0..6_u8, 1..=6_u8, 0..4_u8, any::<bool>());
    (text, marks, ends, kinds).prop_map(|(text, marks, ends, (kind, heading, level, is_bullet))| {
        let text = if kind == 0 {
            text.replace(LINE_BREAK, " ")
        } else {
            text
        };
        let letters: Vec<char> = text.chars().collect();
        let (one, other) = (ends.0.index(letters.len()), ends.1.index(letters.len() + 1));
        let (from, to) = (one.min(other), one.max(other));
        let part = |range: std::ops::Range<usize>| letters[range].iter().collect::<String>();
        let (before, inside, after) = (part(0..from), part(from..to), part(to..letters.len()));
        let plain = Marks::default;
        let node = runs(&[(&before, plain()), (&inside, marks), (&after, plain())]);
        let list = if is_bullet {
            ListKind::Bullet
        } else {
            ListKind::Number
        };
        match kind {
            0 => node.styled(StyleRef::Heading(heading)),
            1 => node.styled(StyleRef::Quote),
            2 | 3 => {
                let item = ListItem::new(list, level).to_attribute();
                with(node, attribute::LIST, item)
            }
            _ => node,
        }
    })
}

fn chapters(text: BoxedStrategy<String>) -> impl Strategy<Value = Vec<Node>> {
    prop::collection::vec(chapter_block(text), 1..7).prop_map(|mut nodes| {
        let mut deepest = 0;
        for node in &mut nodes {
            let Some(item) = node.list() else {
                deepest = 0;
                continue;
            };
            let item = ListItem::new(item.kind, item.level.min(deepest));
            deepest = item.level + 1;
            *node = with(node.clone(), attribute::LIST, item.to_attribute());
        }
        nodes
    })
}

fn marks_of_letters(node: &Node) -> Vec<Marks> {
    let text = node.text().unwrap();
    let marks = text
        .runs()
        .iter()
        .flat_map(|run| std::iter::repeat_n(run.marks.clone(), run.length as usize));
    let letters = text.as_str().chars().zip(marks);
    letters
        .filter(|(letter, _)| *letter != ' ' && *letter != LINE_BREAK)
        .map(|(_, marks)| marks)
        .collect()
}

const PIECES: [&str; 34] = [
    "# ",
    "> ",
    "- ",
    "1. ",
    "\n",
    "\n\n",
    "    ",
    "| a | b |\n|--|--|\n| c |",
    "[^1]",
    "[^1]: ",
    "**",
    "_",
    "`",
    "```\n",
    "<b>",
    "</b>",
    "<div>",
    "<!--",
    "-->",
    "![x](y)",
    "[a](b)",
    "&#x0;",
    "> [!NOTE]\n",
    "text",
    "\\",
    "- [x] ",
    "---\n",
    "\u{2028}",
    "<img src='",
    ">",
    "![z](images/z)",
    "www.a.b",
    "é",
    "\t",
];

proptest! {
    #[test]
    fn chapters_survive_export_and_import(nodes in chapters(chapter_text())) {
        let written = exported(&build(nodes.clone()));
        let document = read(&written);
        prop_assert_eq!(document.blocks().count(), nodes.len(), "{}", written);
        for (read, node) in document.blocks().zip(&nodes) {
            prop_assert_eq!(read.text().unwrap().as_str(), node.text().unwrap().as_str(), "{}", written);
            prop_assert_eq!(marks_of_letters(read), marks_of_letters(node), "{}", written);
            prop_assert_eq!(read.style, node.style);
            let place = |node: &Node| node.list().map(|item| (item.kind, item.level));
            prop_assert_eq!(place(read), place(node), "{}", written);
        }
    }

    #[test]
    fn chapters_with_tags_survive_export_and_import(nodes in chapters(tagged_text())) {
        let document = build(nodes.clone());
        let written = with_its_tags(&document);
        let again = read(&written);
        prop_assert_eq!(again.blocks().count(), nodes.len(), "{}", written);
        for (read, node) in again.blocks().zip(&nodes) {
            prop_assert_eq!(read.text().unwrap().as_str(), node.text().unwrap().as_str(), "{}", written);
            prop_assert_eq!(marks_of_letters(read), marks_of_letters(node), "{}", written);
        }
        prop_assert_eq!(tags_of(&again), tags_of(&document));
    }

    #[test]
    fn any_text_can_be_read(pieces in prop::collection::vec(prop::sample::select(PIECES.to_vec()), 0..60)) {
        let document = read(&pieces.concat());
        prop_assert_eq!(document.validate(), Ok(()));
        let json = to_json(&document, &Assets::new());
        prop_assert_eq!(from_json(json.as_bytes()).unwrap().document, document);
    }

    #[test]
    fn any_bytes_are_read_or_refused(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        if let Ok(import) = from_markdown(&bytes, &mut picture) {
            prop_assert_eq!(import.document.validate(), Ok(()));
        }
    }
}

#[test]
fn the_sample_project_keeps_its_markdown() {
    let without_breaks_and_gaps = |markdown: &str| -> Vec<String> {
        let lines = markdown.lines().filter(|line| !["", ">"].contains(line));
        lines
            .map(|line| line.replace("\\* \\* \\*", "---"))
            .collect()
    };
    for chapter in sample_chapters() {
        let import = from_json(chapter.as_bytes()).unwrap();
        let written = exported(&import.document);
        let again = exported(&read(&written));
        assert_eq!(
            without_breaks_and_gaps(&again),
            without_breaks_and_gaps(&written)
        );
    }
}
