use crate::documents::{annotation, build, documents, marked, paragraph, runs};
use crate::export::{
    PICTURE, callout, holding, linked, listed, notes, object, picture, pictures, styled, table,
    with,
};
use odist_core::style::{BoxChanges, BoxEdge, BoxStyleRef, CharacterChanges, TablePart};
use odist_core::{
    AnnotationMark, AnnotationRole, CharacterStyleRef, ColorChoice, Document, DocumentParts, Id,
    InlineObject, LINE_BREAK, ListItem, ListKind, Look, Marks, NamedColor, Node, NodeKind,
    ParagraphBreak, Rgb, StyleRef, StyleSheet, Text, attribute,
};
use odist_interchange::{Assets, to_html};
use proptest::prelude::*;

fn exported(document: &Document, sheet: &StyleSheet) -> String {
    to_html(document, sheet, &Assets::new())
}

pub fn html(nodes: Vec<Node>) -> String {
    exported(&build(nodes), &StyleSheet::default())
}

fn holds(html: &str, parts: &[&str]) {
    for part in parts {
        assert!(html.contains(part), "{part} is missing in {html}");
    }
}

fn exact(text: &str) -> ColorChoice {
    ColorChoice::Exact(Rgb::from_text(text).unwrap())
}

fn cell(text: &str) -> Vec<Node> {
    vec![paragraph(text)]
}

fn changed(mut nodes: Vec<Node>, index: usize, name: &str, value: &str) -> Vec<Node> {
    let of_kind = |node: &&mut Node| node.kind == NodeKind::Cell;
    let node = nodes.iter_mut().filter(of_kind).nth(index).unwrap();
    node.attributes = node.attributes.with(name, Some(value.into()));
    nodes
}

#[test]
fn text_is_escaped_and_lines_are_broken() {
    let written = html(vec![
        paragraph(&format!("<b>&\"'{LINE_BREAK}two")),
        paragraph(""),
    ]);
    assert_eq!(
        written,
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"></head><body>\n\
         <p style=\"white-space:pre-wrap;\">&lt;b&gt;&amp;&quot;&#39;<br>two</p>\n\
         <p style=\"white-space:pre-wrap;\"><br></p>\n</body></html>\n"
    );
}

#[test]
fn a_break_at_the_end_is_followed_by_one_that_no_program_shows() {
    let written = html(vec![paragraph(&format!("one{LINE_BREAK}"))]);
    holds(&written, &[">one<br><br></p>"]);
}

#[test]
fn looks_sizes_and_colors_are_written() {
    let of = |marks| html(vec![runs(&[("ab", marks), (" c", Marks::default())])]);
    holds(&of(Marks::of(Look::STRIKETHROUGH)), &["<s>ab</s> c"]);
    holds(&of(Marks::of(Look::SUPERSCRIPT)), &["<sup>ab</sup> c"]);
    holds(
        &of(Marks::of(Look::BOLD | Look::ITALIC | Look::UNDERLINE)),
        &["<b><i><u>ab</u></i></b> c"],
    );
    let colored = Marks {
        color: Some(ColorChoice::Named(NamedColor::Red)),
        highlight: Some(exact("#ff0000")),
        ..Marks::default()
    };
    holds(
        &of(colored),
        &["<span style=\"color:#c62828;background-color:#ff0000;\">ab</span>"],
    );
    let sized = Marks {
        size_tenths: Some(145),
        font: Some("It's; \\x".into()),
        ..Marks::of(Look::ALL_CAPS | Look::SMALL_CAPS)
    };
    holds(
        &of(sized),
        &[
            "text-transform:uppercase;font-variant:small-caps;font-family:&#39;Its; x&#39;;font-size:14.5pt;",
        ],
    );
}

#[test]
fn languages_are_written() {
    let japanese = Marks {
        language: Some("ja\"".into()),
        ..Marks::default()
    };
    let red = Marks {
        color: Some(ColorChoice::Named(NamedColor::Red)),
        ..japanese.clone()
    };
    let node = runs(&[("a", Marks::default()), ("b", japanese), ("c", red)]);
    holds(
        &html(vec![node]),
        &[
            ">a<span lang=\"ja&quot;\">b</span>",
            "<span lang=\"ja&quot;\" style=\"color:#c62828;\">c</span></p>",
        ],
    );
}

#[test]
fn header_cells_are_marked_and_keep_their_look() {
    let row = |text| vec![cell(text)];
    let mut nodes = table(vec![row("head"), row("body")]);
    nodes[1] = with(nodes[1].clone(), attribute::HEADER, "true");
    let written = html(nodes.clone());
    holds(
        &written,
        &[
            "<th scope=\"col\" style=\"text-align:start;",
            "font-weight:normal;",
            ">head</p>\n</th>",
            ">body</p>\n</td>",
        ],
    );
    assert_eq!(written.matches("<th ").count(), 1);
    nodes[0] = with(nodes[0].clone(), attribute::TABLE_STYLE, "plain");
    let written = html(nodes);
    holds(&written, &["font-weight:bold;"]);
    assert!(!written.contains("font-weight:normal;"));
}

#[test]
fn paragraphs_carry_their_own_spacing_and_indents() {
    assert!(!html(vec![paragraph("one")]).contains("margin-top"));
    let mut node = paragraph("one");
    for (name, value) in [
        (attribute::SPACE_BEFORE, 12.0),
        (attribute::INDENT_START, 36.0),
        (attribute::FIRST_LINE_INDENT, -18.0),
        (attribute::LINE_SPACING, 14.0),
    ] {
        node = with(node, name, value);
    }
    let node = with(node, attribute::KEEP_WITH_NEXT, true);
    let exactly = with(node.clone(), attribute::LINE_SPACING_MODE, "exactly");
    holds(
        &html(vec![exactly]),
        &[
            "margin-top:12pt;margin-inline-start:36pt;text-indent:-18pt;line-height:14pt;break-after:avoid;",
        ],
    );
    let leading = with(node, attribute::LINE_SPACING_MODE, "leading");
    assert!(!html(vec![leading]).contains("line-height"));
    let spaced = with(paragraph("one"), attribute::LINE_SPACING, 1.5);
    let spaced = with(spaced, attribute::LINE_SPACING_MODE, "proportional");
    let spaced = with(spaced, attribute::ALIGNMENT, "end");
    holds(
        &html(vec![spaced]),
        &["pre-wrap;text-align:right;line-height:1.5;\""],
    );
}

#[test]
fn headings_and_styles_based_on_them_are_headings() {
    let own = StyleRef::Custom(Id::generate());
    let mut sheet = StyleSheet::default();
    assert!(sheet.change(|styles| {
        let paragraphs = &mut styles.paragraphs;
        paragraphs.add(own, "Scene", Some(StyleRef::Heading(3)))
    }));
    let document = build(vec![
        paragraph("T").styled(StyleRef::Title),
        paragraph("H").styled(StyleRef::Heading(2)),
        paragraph("S").styled(own),
    ]);
    let written = exported(&document, &sheet);
    holds(&written, &[">T</h1>", ">H</h2>", ">S</h3>"]);
}

fn shopping_list() -> Vec<Node> {
    let item = ListItem::new;
    let done = ListItem {
        checked: true,
        ..item(ListKind::Task, 1)
    };
    vec![
        paragraph("before"),
        listed("one", item(ListKind::Number, 0)),
        listed("inner", item(ListKind::Bullet, 1)),
        listed("more", item(ListKind::Continuation, 0)),
        listed("two", item(ListKind::Number, 0)),
        listed("done", done),
        paragraph("after"),
    ]
}

fn list_tags(html: &str) -> String {
    let names = html.split('<').skip(1).map(|tag| {
        let end = tag.find([' ', '>']).unwrap();
        &tag[..end]
    });
    let is_list = |name: &&str| ["ol", "ul", "li"].contains(&name.trim_start_matches('/'));
    names.filter(is_list).collect::<Vec<_>>().join(" ")
}

#[test]
fn lists_are_nested() {
    let written = html(shopping_list());
    assert_eq!(
        list_tags(&written),
        "ol li ul li /li /ul /li li ul li /li /ul /li /ol"
    );
    holds(&written, &["\u{2611} done"]);
    let resumed = ListItem {
        start: Some(3),
        ..ListItem::new(ListKind::Number, 0)
    };
    let nodes = vec![
        listed("three", resumed),
        listed("dot", ListItem::new(ListKind::Bullet, 0)),
    ];
    let written = html(nodes);
    holds(&written, &["<ol type=\"1\" start=\"3\">"]);
    assert_eq!(list_tags(&written), "ol li /li /ol ul li /li /ul");
}

#[test]
fn callouts_and_quotes_are_written() {
    let quote = |text| paragraph(text).styled(StyleRef::Quote);
    let mut nodes = callout("warning", vec![paragraph("Watch out")]);
    nodes.extend(callout("sidebar", vec![paragraph("box")]));
    nodes.extend([quote("said"), quote("again"), paragraph("plain")]);
    let written = html(nodes);
    holds(&written, &["data-callout=\"warning\"", ">Warning</span>"]);
    assert!(!written.contains(">Sidebar</span>"));
    let at = |part: &str| written.find(part).unwrap();
    assert!(at("<blockquote>") < at("said"));
    assert!(at("again") < at("</blockquote>"));
    assert!(at("</blockquote>") < at("plain"));
    assert_eq!(written.matches("<blockquote>").count(), 1);
}

#[test]
fn the_look_of_boxes_is_written() {
    let mut sheet = StyleSheet::default();
    let changes = BoxChanges {
        background: Some(Some(exact("#804020"))),
        edge: Some(BoxEdge::None),
        label: Some(Some("Watch <out>".into())),
        label_color: Some(None),
        font: Some(Some("DejaVu Sans".into())),
        size_tenths: Some(Some(100)),
        bold: Some(true),
        italic: Some(true),
        text_color: Some(Some(ColorChoice::Named(NamedColor::Red))),
        ..BoxChanges::default()
    };
    assert!(sheet.change(|styles| styles.boxes.set_changes(BoxStyleRef::Note, changes)));
    let boxed = callout("note", vec![paragraph("inside")]);
    let written = exported(&build(boxed.clone()), &sheet);
    assert!(!written.contains("border"));
    holds(
        &written,
        &[
            "background-color:#804020;",
            "<b>Watch &lt;out&gt;</b>",
            "font-family:&#39;DejaVu Sans&#39;;font-size:10pt;color:#c62828;font-weight:bold;font-style:italic;",
        ],
    );
    let mut own = boxed;
    own[0] = with(own[0].clone(), attribute::CALLOUT_COLOR, "#804020");
    own[0] = with(own[0].clone(), attribute::CALLOUT_TITLE, "Note: <mind>");
    holds(
        &html(own),
        &[
            "border-left:3pt solid #804020;background-color:#eee6e2;",
            "Note: &lt;mind&gt;",
        ],
    );
}

#[test]
fn breaks_that_start_a_page_are_written_except_the_first() {
    let broken = |text, kind: ParagraphBreak| with(paragraph(text), attribute::BREAK, kind.name());
    let written = html(vec![
        broken("one", ParagraphBreak::Page),
        broken("two", ParagraphBreak::PageSection),
        broken("three", ParagraphBreak::Section),
    ]);
    assert_eq!(written.matches("page-break-before:always").count(), 1);
    holds(
        &written,
        &["<p style=\"white-space:pre-wrap;page-break-before:always;\">two"],
    );
}

#[test]
fn character_styles_are_written() {
    let of = |sheet: &StyleSheet, marks: Marks| {
        let node = runs(&[("ab", marks), (" c", Marks::default())]);
        exported(&build(vec![node]), sheet)
    };
    let mut sheet = StyleSheet::default();
    holds(
        &of(&sheet, styled(CharacterStyleRef::Emphasis)),
        &["<em>ab</em> c"],
    );
    let strong = Marks {
        look: Look::ITALIC,
        ..styled(CharacterStyleRef::Strong)
    };
    holds(&of(&sheet, strong), &["<strong><i>ab</i></strong> c"]);
    let spell = CharacterStyleRef::Custom(Id::generate());
    let code = Some(CharacterStyleRef::Code);
    assert!(sheet.change(|styles| styles.characters.add(spell, "Spell", code)));
    let monospace = "<code style=\"font-family:monospace;\">ab</code> c";
    holds(&of(&sheet, styled(spell)), &[monospace]);
    let changes = CharacterChanges {
        added: Look::BOLD,
        font: Some(None),
        color: Some(Some(ColorChoice::Named(NamedColor::Red))),
        letter_spacing: Some(1.5),
        ..CharacterChanges::default()
    };
    assert!(sheet.change(|styles| styles.characters.set_changes(spell, changes)));
    let changed =
        "<code style=\"color:#c62828;font-weight:bold;letter-spacing:1.5pt;\">ab</code> c";
    holds(&of(&sheet, styled(spell)), &[changed]);
    assert!(sheet.change(|styles| styles.characters.remove(spell)));
    holds(&of(&sheet, styled(spell)), &[">ab c<"]);
}

#[test]
fn only_web_links_are_written() {
    let of = |address: &str| {
        let text = [
            ("see ", Marks::default()),
            ("the", linked(address, Look::BOLD)),
        ];
        html(vec![runs(&text)])
    };
    holds(
        &of("https://example.org/a (b)|\"c\""),
        &["<a href=\"https://example.org/a (b)|&quot;c&quot;\"><b>the</b></a>"],
    );
    for hidden in ["odist:chapter", "javascript:alert(1)"] {
        assert!(!of(hidden).contains("href"), "{hidden}");
    }
}

#[test]
fn pictures_are_embedded_or_leave_their_description() {
    let block = with(picture("A [red] dragon").to_block(), "width", 50);
    let block = with(block, attribute::ALIGNMENT, "center");
    let mut sword = picture("a <red> sword").to_object();
    sword.data["height"] = 150.into();
    sword.data["position"] = "center".into();
    let text = Node::paragraph(object(sword, Look::BOLD));
    let document = build(vec![block, picture("").to_block(), text]);
    let sheet = StyleSheet::default();
    let written = to_html(&document, &sheet, &pictures());
    let data = "<img src=\"data:image/png;base64,Zm9vYmFy\"";
    holds(
        &written,
        &[
            &format!("{data} alt=\"A [red] dragon\" style=\"width:50%\">"),
            &format!("{data} alt=\"\" style=\"width:40px;max-width:100%\">"),
            &format!(
                "{data} alt=\"a &lt;red&gt; sword\" style=\"height:1.50em;vertical-align:middle\">"
            ),
            "text-align:center",
        ],
    );
    let without = exported(&document, &sheet);
    assert!(!without.contains("<img") && !without.contains(PICTURE));
    holds(&without, &["A [red] dragon", "a &lt;red&gt; sword"]);
    let unknown = InlineObject {
        kind: "acme.maps/pin".into(),
        data: serde_json::Value::Null,
    };
    let written = html(vec![Node::paragraph(object(unknown, Look::default()))]);
    assert!(!written.contains('\u{FFFC}'));
}

#[test]
fn footnotes_are_numbered_and_lead_back() {
    let (first, second) = (Id::generate(), Id::generate());
    let mark = |id| object(InlineObject::footnote_mark(id), Look::default());
    let text = Text::plain("one").joined(&mark(first));
    let text = text.joined(&Text::plain(" two")).joined(&mark(second));
    let mut nodes = vec![Node::paragraph(text)];
    nodes.extend(notes(vec![(first, cell("first")), (second, cell(""))]));
    holds(
        &html(nodes),
        &[
            "one<sup id=\"footnote-mark-1\"><a href=\"#footnote-1\">1</a></sup> two",
            "<li id=\"footnote-1\" value=\"1\"><p style=\"white-space:pre-wrap;\">first</p>\n<a href=\"#footnote-mark-1\">",
            "<hr>\n<ol>\n",
            "<li id=\"footnote-2\"",
        ],
    );
}

#[test]
fn tables_show_their_whole_look() {
    let nodes = table(vec![vec![cell("a"), cell("b")], vec![cell("c"), cell("d")]]);
    let nodes = changed(nodes, 1, attribute::PADDING, "1 20 2 10");
    let nodes = changed(nodes, 1, attribute::SHADING, "#123456");
    let nodes = changed(nodes, 1, "border-top", "dashed 1.50 #0000ff");
    let nodes = changed(nodes, 1, attribute::TEXT_DIRECTION, "up");
    let mut nodes = changed(nodes, 2, attribute::SHADING, "blue");
    nodes[0] = with(nodes[0].clone(), attribute::TABLE_ALIGNMENT, "center");
    nodes[0] = with(nodes[0].clone(), attribute::COLUMN_WIDTHS, "3000,2000");
    nodes[1] = with(nodes[1].clone(), attribute::HEADER, "true");
    nodes[1] = with(nodes[1].clone(), attribute::ROW_HEIGHT, "20");
    let written = html(nodes);
    holds(
        &written,
        &[
            "width:50.0%;margin-left:auto;margin-right:auto",
            "<col style=\"width:60.00%\"><col style=\"width:40.00%\">",
            "<thead>\n<tr style=\"height:20.0pt\">",
            "</thead>\n<tbody>\n<tr>",
            "border-top:1.50pt dashed #0000ff;",
            "border-bottom:0.75pt solid #808080;",
            "background-color:#123456;",
            "background-color:#d5e5f8;",
            "padding:1.00pt 20.00pt 2.00pt 10.00pt;",
            "writing-mode:sideways-lr;",
        ],
    );
}

#[test]
fn tables_carry_the_look_of_their_style() {
    let row = || vec![cell("a"), cell("b"), cell("c")];
    let mut nodes = table(vec![row(), row(), row()]);
    nodes[0] = with(nodes[0].clone(), attribute::TABLE_STYLE, "orange-stripes");
    let stripes = TablePart::StripedRows.name();
    nodes[0] = with(nodes[0].clone(), attribute::SHOWN_PARTS, stripes);
    nodes[1] = with(nodes[1].clone(), attribute::HEADER, "true");
    holds(
        &html(nodes),
        &[
            "font-weight:bold;background-color:#c55a11;",
            "background-color:#fbe3cf;",
            "border-top:1.00pt solid #c55a11;",
        ],
    );
}

#[test]
fn joined_cells_and_tables_in_cells_are_written() {
    let inner = table(vec![vec![cell("in")]]);
    let mut outer = cell("a");
    outer.extend(inner);
    let nodes = table(vec![vec![outer], vec![cell("b"), cell("c")]]);
    let written = html(changed(nodes, 0, attribute::COLUMN_SPAN, "2"));
    holds(&written, &["<td colspan=\"2\" "]);
    let second = written.match_indices("<table").nth(1).unwrap().0;
    assert!(second < written.find("</table>").unwrap());
}

#[test]
fn annotations_leave_no_trace() {
    let record = annotation();
    let commented = Marks {
        annotations: [AnnotationMark {
            annotation: record.id,
            role: AnnotationRole::Range,
        }]
        .into_iter()
        .collect(),
        ..Marks::of(Look::BOLD)
    };
    let node = runs(&[
        ("one ", Marks::of(Look::BOLD)),
        ("two", commented),
        (" three", Marks::of(Look::BOLD)),
    ]);
    let document = Document::from_parts(DocumentParts {
        annotations: vec![record],
        ..DocumentParts::in_order(Id::generate(), vec![node])
    });
    let written = exported(&document.unwrap(), &StyleSheet::default());
    let plain = html(vec![marked("one two three", Marks::of(Look::BOLD))]);
    assert_eq!(written, plain);
}

proptest! {
    #[test]
    fn every_document_can_be_written(document in documents()) {
        let written = exported(&document, &StyleSheet::default());
        for tag in ["p", "ul", "ol", "li", "table", "th", "td", "tr", "div", "blockquote", "span", "a"] {
            let opened = written.matches(&format!("<{tag} ")).count()
                + written.matches(&format!("<{tag}>")).count();
            prop_assert_eq!(opened, written.matches(&format!("</{tag}>")).count(), "{}", tag);
        }
    }
}

#[test]
fn unknown_blocks_show_their_content() {
    let unknown = NodeKind::from_name("acme.ttrpg/statblock");
    let nodes = holding(Node::container(unknown), vec![paragraph("inside")]);
    holds(&html(nodes), &[">inside</p>"]);
}

#[test]
fn a_block_of_an_extension_is_a_box_with_labelled_fields() {
    let written = html(crate::export::monster());
    holds(
        &written,
        &[
            "<div data-callout=\"sidebar\"",
            "Monster",
            ">Goblin</p>",
            "<p><b>Traits</b></p>",
            ">Sneaky</p>",
        ],
    );
    assert_eq!(written.matches("<div").count(), 1);
}
