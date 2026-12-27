use crate::documents::{annotation, build, documents, marked, paragraph, runs};
use odist_core::style::{BoxChanges, BoxStyleRef, CharacterChanges};
use odist_core::{
    AnnotationMark, AnnotationRole, CharacterStyleRef, ColorChoice, Document, Id, InlineObject,
    ListItem, ListKind, Look, Marks, NamedColor, Node, NodeKind, OBJECT_CHARACTER, ParagraphBreak,
    StyleRef, StyleSheet, Text, attribute,
};
use odist_interchange::{
    Asset, Assets, DEFAULT_IMAGE_FOLDER, Picture, from_markdown, to_markdown, to_plain_text,
};
use proptest::prelude::*;
use serde_json::{Value, json};
use std::sync::Arc;

pub const PICTURE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

pub fn with(node: Node, name: &str, value: impl Into<Value>) -> Node {
    let attributes = node.attributes.with(name, Some(value.into()));
    Node { attributes, ..node }
}

pub fn listed(text: &str, item: ListItem) -> Node {
    with(paragraph(text), attribute::LIST, item.to_attribute())
}

pub fn holding(holder: Node, children: Vec<Node>) -> Vec<Node> {
    let id = holder.id;
    let place = |child: Node| match child.parent {
        None => child.inside(id),
        Some(_) => child,
    };
    let mut nodes = vec![holder];
    nodes.extend(children.into_iter().map(place));
    nodes
}

pub fn callout(kind: &str, children: Vec<Node>) -> Vec<Node> {
    let callout = Node::container(NodeKind::Callout);
    holding(with(callout, attribute::CALLOUT_KIND, kind), children)
}

pub fn table(rows: Vec<Vec<Vec<Node>>>) -> Vec<Node> {
    let rows = rows.into_iter().flat_map(|cells| {
        let cells = cells
            .into_iter()
            .flat_map(|blocks| holding(Node::container(NodeKind::Cell), blocks));
        holding(Node::container(NodeKind::Row), cells.collect())
    });
    holding(Node::container(NodeKind::Table), rows.collect())
}

pub fn notes(notes: Vec<(Id, Vec<Node>)>) -> Vec<Node> {
    let notes = notes.into_iter().flat_map(|(id, blocks)| {
        let note = Node {
            id,
            ..Node::container(NodeKind::Footnote)
        };
        holding(note, blocks)
    });
    holding(Node::container(NodeKind::Notes), notes.collect())
}

pub fn object(object: InlineObject, look: Look) -> Text {
    let marks = Marks {
        object: Some(Arc::new(object)),
        ..Marks::of(look)
    };
    Text::marked(&OBJECT_CHARACTER.to_string(), marks)
}

fn exported(document: &Document, sheet: &StyleSheet) -> String {
    to_markdown(document, sheet, &Assets::new(), DEFAULT_IMAGE_FOLDER)
}

fn markdown(nodes: Vec<Node>) -> String {
    exported(&build(nodes), &StyleSheet::default())
}

pub fn styled(style: CharacterStyleRef) -> Marks {
    Marks {
        style: Some(style),
        ..Marks::default()
    }
}

pub fn linked(address: &str, look: Look) -> Marks {
    Marks {
        link: Some(address.into()),
        ..Marks::of(look)
    }
}

pub fn picture(description: &str) -> Picture {
    Picture {
        asset: PICTURE.to_owned(),
        pixel_width: 40,
        pixel_height: 20,
        description: description.to_owned(),
    }
}

pub fn pictures() -> Assets {
    let asset = Asset::image("image/png", b"foobar").unwrap();
    Assets::from([(PICTURE.to_owned(), asset)])
}

#[test]
fn plain_text_has_one_line_per_paragraph_and_line_break() {
    let document = build(vec![paragraph("One\u{2028}more"), paragraph("Two")]);
    assert_eq!(to_plain_text(&document), "One\nmore\nTwo\n");
    let ruled = build(vec![paragraph("One"), Node::horizontal_line()]);
    assert_eq!(to_plain_text(&ruled), "One\n---\n");
}

#[test]
fn headings_emphasis_and_line_breaks_are_kept() {
    let book = paragraph("Book").styled(StyleRef::Title);
    let part = paragraph("Part").styled(StyleRef::Heading(2));
    let nodes = vec![book, part, paragraph(""), paragraph("line\u{2028}next")];
    assert_eq!(markdown(nodes), "# Book\n\n## Part\n\nline\\\nnext\n");

    let plain = Marks::default;
    let of = Marks::of;
    let both = Look::BOLD | Look::ITALIC;
    for (parts, written) in [
        (
            vec![("a ", plain()), ("bold ", of(Look::BOLD)), ("b", plain())],
            "a **bold** b\n",
        ),
        (
            vec![("so ", plain()), ("it", of(Look::ITALIC)), (" is", plain())],
            "so _it_ is\n",
        ),
        (
            vec![("un", of(Look::ITALIC)), ("real", plain())],
            "*un*real\n",
        ),
        (
            vec![("both", of(both)), (" one", of(Look::BOLD))],
            "**_both_ one**\n",
        ),
        (vec![("low", of(Look::UNDERLINE))], "<u>low</u>\n"),
        (
            vec![("ab", of(Look::STRIKETHROUGH)), (" c", plain())],
            "~~ab~~ c\n",
        ),
        (
            vec![("ab", of(Look::SUPERSCRIPT)), (" c", plain())],
            "<sup>ab</sup> c\n",
        ),
        (
            vec![("ab", of(Look::SUBSCRIPT | Look::BOLD)), (" c", plain())],
            "**<sub>ab</sub>** c\n",
        ),
    ] {
        assert_eq!(markdown(vec![runs(&parts)]), written);
    }
    let red = Marks {
        color: Some(ColorChoice::Named(NamedColor::Red)),
        ..Marks::default()
    };
    assert_eq!(markdown(vec![marked("ab", red)]), "ab\n");
}

#[test]
fn text_that_would_be_read_as_formatting_is_escaped() {
    for (text, written) in [
        ("2 * 3 _x_ [a]", "2 \\* 3 \\_x\\_ \\[a\\]\n"),
        ("# no", "\\# no\n"),
        ("- no - yes", "\\- no - yes\n"),
        ("1) no", "1\\) no\n"),
        ("12. no 3. yes", "12\\. no 3. yes\n"),
        ("a\u{2028}+ b", "a\\\n\\+ b\n"),
        ("    indented", "indented\n"),
    ] {
        assert_eq!(markdown(vec![paragraph(text)]), written);
    }
    let heading = paragraph("In C #").styled(StyleRef::Heading(1));
    assert_eq!(markdown(vec![heading]), "# In C \\#\n");
    let link = linked("https://a.b", Look::default());
    let shouted = runs(&[("no!", Marks::default()), ("^1", link)]);
    assert_eq!(markdown(vec![shouted]), "no\\![\\^1](https://a.b)\n");
}

#[test]
fn emphasis_beside_punctuation_and_in_words_can_be_read() {
    let of = Marks::of;
    let plain = Marks::default;
    for (parts, written) in [
        (
            vec![("a", plain()), ("“b”", of(Look::BOLD)), (" c", plain())],
            "a<strong>“b”</strong> c\n",
        ),
        (
            vec![("a ", plain()), ("(b)", of(Look::ITALIC)), (" c", plain())],
            "a _(b)_ c\n",
        ),
        (
            vec![("b.", of(Look::ITALIC)), ("c", plain())],
            "<em>b.</em>c\n",
        ),
        (
            vec![
                ("a", plain()),
                ("b", of(Look::STRIKETHROUGH)),
                ("c", plain()),
            ],
            "a<del>b</del>c\n",
        ),
        (
            vec![("中文，", of(Look::BOLD)), ("中", plain())],
            "<strong>中文，</strong>中\n",
        ),
    ] {
        assert_eq!(markdown(vec![runs(&parts)]), written);
    }
}

#[test]
fn an_own_style_based_on_a_heading_is_a_heading() {
    let scene = StyleRef::Custom(Id::generate());
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        styles
            .paragraphs
            .add(scene, "Scene", Some(StyleRef::Heading(3)))
    });
    let document = build(vec![paragraph("Dawn").styled(scene)]);
    assert_eq!(exported(&document, &sheet), "### Dawn\n");
}

#[test]
fn lists_are_written_with_their_levels_numbers_and_ticks() {
    let number = ListItem::new(ListKind::Number, 0);
    let done = ListItem {
        checked: true,
        ..ListItem::new(ListKind::Task, 1)
    };
    let document = build(vec![
        paragraph("before"),
        listed("one", number),
        listed("inner", ListItem::new(ListKind::Bullet, 1)),
        listed("more", ListItem::new(ListKind::Continuation, 0)),
        listed("two", number),
        listed("done", done),
        paragraph("after"),
    ]);
    assert_eq!(
        exported(&document, &StyleSheet::default()),
        "before\n\n1. one\n   - inner\n\n   more\n\n2. two\n   - [x] done\n\nafter\n"
    );
    assert_eq!(
        to_plain_text(&document),
        "before\n1. one\n  ◦ inner\nmore\n2. two\n  ☑ done\nafter\n"
    );
}

#[test]
fn callouts_and_quotes_are_written_as_quotes() {
    let quote = |text| paragraph(text).styled(StyleRef::Quote);
    let nodes = [
        callout("warning", vec![paragraph("Watch out"), paragraph("second")]),
        callout("sidebar", vec![paragraph("box")]),
        vec![quote("said"), quote("again"), paragraph("plain")],
    ];
    let document = build(nodes.concat());
    assert_eq!(
        exported(&document, &StyleSheet::default()),
        "> [!WARNING]\n> Watch out\n>\n> second\n\n> box\n\n> said\n>\n> again\n\nplain\n"
    );
    assert_eq!(
        to_plain_text(&document),
        "Watch out\nsecond\nbox\nsaid\nagain\nplain\n"
    );
}

#[test]
fn the_label_of_a_box_is_written_when_its_kind_does_not_say_it() {
    let quest = BoxStyleRef::Custom(Id::generate());
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| styles.boxes.add(quest, "Quest", Some(BoxStyleRef::Tip)));
    let boxed = |kind: &str, sheet: &StyleSheet| {
        let mut nodes = callout(kind, vec![paragraph("inside")]);
        nodes.push(paragraph("outside"));
        exported(&build(nodes), sheet)
    };
    let changed = |sheet: &mut StyleSheet, key, changes| {
        sheet.change(|styles| assert!(styles.boxes.set_changes(key, changes)));
    };
    let unknown = BoxStyleRef::Custom(Id::generate()).name();
    assert_eq!(
        boxed("warning", &sheet),
        "> [!WARNING]\n> inside\n\noutside\n"
    );
    assert_eq!(
        boxed(&quest.name(), &sheet),
        "> **Quest**\n>\n> inside\n\noutside\n"
    );
    assert_eq!(boxed("sidebar", &sheet), "> inside\n\noutside\n");
    assert_eq!(boxed(&unknown, &sheet), "> [!NOTE]\n> inside\n\noutside\n");
    assert_eq!(
        boxed("acme-rule", &sheet),
        "> **Acme rule**\n>\n> inside\n\noutside\n"
    );
    let unlabelled = BoxChanges {
        labelled: Some(false),
        ..BoxChanges::default()
    };
    changed(&mut sheet, quest, unlabelled);
    assert_eq!(boxed(&quest.name(), &sheet), "> inside\n\noutside\n");
    let hint = BoxChanges {
        label: Some(Some("Hint".into())),
        ..BoxChanges::default()
    };
    changed(&mut sheet, BoxStyleRef::Tip, hint);
    assert_eq!(
        boxed("tip", &sheet),
        "> [!TIP]\n> **Hint**\n>\n> inside\n\noutside\n"
    );
}

#[test]
fn breaks_become_rules() {
    let broken = |node, kind: ParagraphBreak| with(node, attribute::BREAK, kind.name());
    let quote = paragraph("two").styled(StyleRef::Quote);
    let nodes = vec![
        broken(paragraph("one"), ParagraphBreak::Page),
        broken(quote, ParagraphBreak::Page),
        broken(paragraph("three"), ParagraphBreak::Section),
    ];
    assert_eq!(markdown(nodes), "one\n\n---\n\n> two\n\n---\n\nthree\n");
}

#[test]
fn character_styles_are_written_as_emphasis_and_code() {
    let spell = CharacterStyleRef::Custom(Id::generate());
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        let characters = &mut styles.characters;
        characters.add(spell, "Spell", Some(CharacterStyleRef::Code));
        let bold = CharacterChanges {
            added: Look::BOLD,
            ..CharacterChanges::default()
        };
        characters.set_changes(spell, bold)
    });
    let written = |text: &str, marks: Marks, sheet: &StyleSheet| {
        exported(
            &build(vec![runs(&[(text, marks), (" c", Marks::default())])]),
            sheet,
        )
    };
    let bold_code = Marks {
        look: Look::BOLD,
        ..styled(CharacterStyleRef::Code)
    };
    assert_eq!(
        written("ab", styled(CharacterStyleRef::Emphasis), &sheet),
        "_ab_ c\n"
    );
    assert_eq!(
        written("ab", styled(CharacterStyleRef::Strong), &sheet),
        "**ab** c\n"
    );
    assert_eq!(
        written("a_*b", styled(CharacterStyleRef::Code), &sheet),
        "`a_*b` c\n"
    );
    assert_eq!(
        written("`a``", styled(CharacterStyleRef::Code), &sheet),
        "``` `a`` ``` c\n"
    );
    assert_eq!(written("ab", bold_code, &sheet), "**`ab`** c\n");
    assert_eq!(written("ab", styled(spell), &sheet), "**`ab`** c\n");
    sheet.change(|styles| styles.characters.remove(spell));
    assert_eq!(written("ab", styled(spell), &sheet), "ab c\n");
}

#[test]
fn web_links_are_written_and_others_leave_their_text() {
    let linked_text = |address: &str| {
        let parts = [
            ("see ", linked(address, Look::default())),
            ("the", linked(address, Look::BOLD)),
            (" map", linked(address, Look::default())),
        ];
        build(vec![runs(&parts)])
    };
    let odd = linked_text("https://example.org/a (b)|\"c\"");
    let sheet = StyleSheet::default();
    assert_eq!(
        exported(&odd, &sheet),
        "[see **the** map](https://example.org/a%20%28b%29%7C\"c\")\n"
    );
    assert_eq!(to_plain_text(&odd), "see the map\n");
    for hidden in ["javascript:alert(1)", "odist:document/1"] {
        assert_eq!(exported(&linked_text(hidden), &sheet), "see **the** map\n");
    }
}

#[test]
fn pictures_are_written_with_their_file_or_their_description() {
    let sheet = StyleSheet::default();
    let block = picture("A [red] dragon").to_block();
    let document = build(vec![paragraph("one"), block, paragraph("two")]);
    assert_eq!(
        to_markdown(&document, &sheet, &pictures(), "my book"),
        "one\n\n![A \\[red\\] dragon](<my book/aaaaaaaaaaaa.png>)\n\ntwo\n"
    );
    assert_eq!(
        exported(&document, &sheet),
        "one\n\nA \\[red\\] dragon\n\ntwo\n"
    );
    assert_eq!(to_plain_text(&document), "one\n\ntwo\n");

    let sword = object(picture("a [red] sword").to_object(), Look::BOLD);
    let text = Text::plain("Take ")
        .joined(&sword)
        .joined(&Text::plain(" now"));
    let document = build(vec![Node::paragraph(text)]);
    assert_eq!(
        to_markdown(&document, &sheet, &pictures(), "book"),
        "Take **![a \\[red\\] sword](<book/aaaaaaaaaaaa.png>)** now\n"
    );
    assert_eq!(
        exported(&document, &sheet),
        "Take **a \\[red\\] sword** now\n"
    );
    assert_eq!(to_plain_text(&document), "Take a [red] sword now\n");
}

#[test]
fn unknown_objects_leave_no_trace_and_unknown_blocks_show_their_content() {
    let unknown = InlineObject {
        kind: "acme.maps/pin".into(),
        data: json!({"n": [1]}),
    };
    let text = Text::plain("a").joined(&object(unknown, Look::default()));
    let text = text.joined(&Text::plain("b"));
    let monster = Node::container(NodeKind::from_name("acme.ttrpg/statblock"));
    let claw = vec![
        paragraph("Claw").styled(StyleRef::Heading(3)),
        Node::paragraph(text),
    ];
    let document = build(holding(monster, claw));
    assert_eq!(to_plain_text(&document), "Claw\nab\n");
    assert_eq!(
        exported(&document, &StyleSheet::default()),
        "### Claw\n\nab\n"
    );
}

#[test]
fn tables_are_written_as_tables() {
    let nodes = [
        vec![paragraph("before")],
        table(vec![
            vec![vec![paragraph("x|a")], vec![paragraph("b")]],
            vec![vec![paragraph("c")], vec![paragraph("d"), paragraph("e")]],
        ]),
        vec![paragraph("after")],
    ];
    let document = build(nodes.concat());
    assert_eq!(
        exported(&document, &StyleSheet::default()),
        "before\n\n| x\\|a | b |\n| --- | --- |\n| c | d<br>e |\n\nafter\n"
    );
    assert_eq!(to_plain_text(&document), "before\nx|a\tb\nc\td e\nafter\n");
}

#[test]
fn joined_cells_leave_their_columns_empty() {
    let mut nodes = table(vec![
        vec![vec![paragraph("a")], vec![paragraph("b")]],
        vec![
            vec![paragraph("c")],
            vec![paragraph("d")],
            vec![paragraph("e")],
        ],
    ]);
    nodes[2] = with(nodes[2].clone(), attribute::COLUMN_SPAN, "2");
    let document = build(nodes);
    assert_eq!(
        exported(&document, &StyleSheet::default()),
        "| a | | b |\n| --- | --- | --- |\n| c | d | e |\n"
    );
    assert_eq!(to_plain_text(&document), "a\t\tb\nc\td\te\n");
}

#[test]
fn footnotes_are_numbered_and_follow_the_text() {
    let [first, second] = [Id::generate(), Id::generate()];
    let mark = |note| object(InlineObject::footnote_mark(note), Look::default());
    let text = Text::plain("one").joined(&mark(first));
    let text = text.joined(&Text::plain(" two")).joined(&mark(second));
    let blocks = [
        vec![Node::paragraph(text)],
        notes(vec![
            (first, vec![paragraph("first"), paragraph("more")]),
            (second, vec![paragraph("")]),
        ]),
    ];
    let document = build(blocks.concat());
    assert_eq!(
        exported(&document, &StyleSheet::default()),
        "one[^1] two[^2]\n\n[^1]: first\n\n    more\n\n[^2]:\n"
    );
    assert_eq!(
        to_plain_text(&document),
        "one[1] two[2]\n[1] first\nmore\n[2] \n"
    );
}

#[test]
fn exports_read_as_if_there_were_no_annotations() {
    let comment = AnnotationMark {
        annotation: annotation().id,
        role: AnnotationRole::Range,
    };
    let bold = Marks::of(Look::BOLD);
    let noted = Marks {
        annotations: [comment].into_iter().collect(),
        ..bold.clone()
    };
    let document = build(vec![runs(&[
        ("one ", bold.clone()),
        ("two", noted),
        (" three", bold),
    ])]);
    assert_eq!(
        exported(&document, &StyleSheet::default()),
        "**one two three**\n"
    );
    assert_eq!(to_plain_text(&document), "one two three\n");
}

proptest! {
    #[test]
    fn any_document_can_be_exported_and_read_again(document in documents()) {
        to_plain_text(&document);
        let written = exported(&document, &StyleSheet::default());
        let import = from_markdown(written.as_bytes(), &mut |_| None).unwrap();
        prop_assert_eq!(import.document.validate(), Ok(()));
    }
}

#[test]
fn marks_side_by_side_and_around_wide_spaces_can_be_read() {
    let of = Marks::of;
    let beside = runs(&[("ab", of(Look::BOLD)), ("cd", of(Look::ITALIC))]);
    assert_eq!(markdown(vec![beside]), "**ab**<em>cd</em>\n");
    let wide = runs(&[("a ", Marks::default()), ("\u{2003}b", of(Look::BOLD))]);
    assert_eq!(markdown(vec![wide]), "a \u{2003}**b**\n");
}

#[test]
fn a_break_and_a_quote_end_what_came_before() {
    let quote = |text| paragraph(text).styled(StyleRef::Quote);
    let broken = with(quote("two"), attribute::BREAK, "page");
    assert_eq!(
        markdown(vec![quote("one"), broken]),
        "> one\n\n---\n\n> two\n"
    );
    let item = ListItem::new(ListKind::Bullet, 0);
    let nodes = vec![listed("a", item), quote("b"), listed("c", item)];
    assert_eq!(markdown(nodes), "- a\n\n> b\n\n- c\n");
}

pub fn monster() -> Vec<Node> {
    let titled = |kind: &str, title: &str| {
        let node = Node::container(NodeKind::from_name(kind));
        with(node, attribute::CALLOUT_TITLE, title)
    };
    let block = titled("acme.ttrpg/monster", "Monster");
    let block = with(block, attribute::CALLOUT_KIND, "sidebar");
    let name = holding(titled(NodeKind::FIELD, ""), vec![paragraph("Goblin")]);
    let traits = holding(titled(NodeKind::FIELD, "Traits"), vec![paragraph("Sneaky")]);
    holding(block, [name, traits].concat())
}

#[test]
fn a_block_of_an_extension_is_written_with_its_labels() {
    let nodes = [
        vec![paragraph("before")],
        monster(),
        vec![paragraph("after")],
    ];
    assert_eq!(
        exported(&build(nodes.concat()), &StyleSheet::default()),
        "before\n\n> **Monster**\n>\n> Goblin\n>\n> **Traits**\n>\n> Sneaky\n\nafter\n"
    );
}
