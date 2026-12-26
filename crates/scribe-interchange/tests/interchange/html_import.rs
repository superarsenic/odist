use crate::documents::{build, documents, paragraph};
use crate::export::{linked, listed, table};
use proptest::prelude::*;
use scribe_core::style::{BorderLine, LineSpacing, LineSpacingRule, LineStyle};
use scribe_core::{
    Alignment, CellPadding, CellSide, CharacterStyleRef, ColorChoice, Document, LINE_BREAK,
    ListItem, ListKind, Look, Marks, NamedColor, Node, NodeKind, ParagraphBreak, Position, Rgb,
    Selection, StyleRef, StyleSheet, Table, TableAlignment, VerticalAlignment, attribute,
};
use scribe_interchange::{
    Assets, HtmlImport, ImportError, from_html, has_own_look, to_html, without_look_of_styles,
    without_own_look,
};
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

const WORD: &str = include_str!("samples/word.html");
const LIBREOFFICE: &str = include_str!("samples/libreoffice.html");
const GOOGLE_DOCS: &str = include_str!("samples/google_docs.html");
const EXCEL: &str = include_str!("samples/excel.html");
const BROWSER: &str = include_str!("samples/browser.html");
const SAMPLES: [&str; 5] = [WORD, LIBREOFFICE, GOOGLE_DOCS, EXCEL, BROWSER];

fn read(html: &str) -> Document {
    let document = from_html(html).unwrap().document;
    assert_eq!(document.validate(), Ok(()));
    document
}

fn again(document: &Document) -> Document {
    read(&to_html(document, &StyleSheet::default(), &Assets::new()))
}

fn blocks(document: &Document) -> Vec<&Node> {
    document.blocks().map(|block| &**block).collect()
}

fn text(node: &Node) -> &str {
    match node.kind {
        NodeKind::HorizontalLine => "<line>",
        _ => node.text().unwrap().as_str(),
    }
}

fn texts(document: &Document) -> Vec<&str> {
    blocks(document).into_iter().map(text).collect()
}

fn block<'a>(document: &'a Document, wanted: &str) -> &'a Node {
    let mut found = blocks(document).into_iter();
    found.find(|node| text(node) == wanted).unwrap()
}

fn runs(node: &Node) -> Vec<(String, Marks)> {
    let mut rest = text(node).chars();
    let runs = node.text().unwrap().runs().iter();
    runs.map(|run| {
        let text = rest.by_ref().take(run.length as usize).collect();
        (text, run.marks.clone())
    })
    .collect()
}

fn marks_of(node: &Node, wanted: &str) -> Marks {
    let mut runs = runs(node).into_iter();
    runs.find(|(text, _)| text == wanted).unwrap().1
}

fn number(node: &Node, name: &str) -> Option<f64> {
    node.attributes.get(name)?.as_f64()
}

fn spacing(node: &Node) -> Option<LineSpacing> {
    let rule = node
        .attributes
        .get(attribute::LINE_SPACING_MODE)?
        .as_str()?;
    Some(LineSpacing {
        rule: LineSpacingRule::from_name(rule)?,
        value: number(node, attribute::LINE_SPACING)?,
    })
}

fn tables(document: &Document) -> Vec<Arc<Table>> {
    let roots = document.roots().iter();
    roots.filter_map(|id| document.table(*id)).collect()
}

fn cell(document: &Document, row: usize, column: usize) -> &Node {
    let table = &tables(document)[0];
    document.node(table.cells_of_row(row)[column].id).unwrap()
}

fn levels(document: &Document) -> Vec<(ListKind, u8, &str)> {
    let items = blocks(document).into_iter();
    items
        .filter_map(|node| {
            let item = node.list()?;
            Some((item.kind, item.level, text(node)))
        })
        .collect()
}

fn exact(text: &str) -> ColorChoice {
    ColorChoice::Exact(Rgb::from_text(text).unwrap())
}

fn named(color: NamedColor) -> Option<ColorChoice> {
    Some(ColorChoice::Named(color))
}

#[test]
fn tables_are_read_as_tables() {
    let document = read(
        "<h2>Title</h2><table><tr><td rowspan=2>a</td><td><b>b</b></td></tr><tr><td>c<table><tr>\
         <td>in</td></tr></table></td></tr></table><p>end</p>",
    );
    assert_eq!(texts(&document), ["Title", "a", "b", "c", "in", "", "end"]);
    let title = block(&document, "Title");
    assert_eq!(title.style, StyleRef::Heading(2));
    assert_eq!(runs(title), [("Title".into(), Marks::default())]);
    let table = &tables(&document)[0];
    assert_eq!(table.cells_of_row(0)[0].row_span, 2);
    assert_eq!(runs(block(&document, "b"))[0].1, Marks::of(Look::BOLD));
    let inner = document.node(block(&document, "in").parent.unwrap());
    assert_eq!(inner.unwrap().kind, NodeKind::Cell);
}

#[test]
fn spacing_and_indents_belong_to_the_original_look() {
    let first = |html: &str| Node::clone(blocks(&read(html))[0]);
    let own = first(
        "<p style='margin-top:12pt;margin-left:1.27cm;text-indent:-18pt;line-height:14pt'>a</p><p>b</p>",
    );
    assert_eq!(number(&own, attribute::SPACE_BEFORE), Some(12.0));
    assert_eq!(number(&own, attribute::INDENT_START), Some(36.0));
    assert_eq!(number(&own, attribute::FIRST_LINE_INDENT), Some(-18.0));
    let exactly = LineSpacing {
        rule: LineSpacingRule::Exactly,
        value: 14.0,
    };
    assert_eq!(spacing(&own), Some(exactly));
    let sided =
        first("<p style='margin-inline-start:36pt;margin-inline-end:18pt;line-height:1.5'>a</p>");
    assert_eq!(number(&sided, attribute::INDENT_START), Some(36.0));
    assert_eq!(number(&sided, attribute::INDENT_END), Some(18.0));
    let half_more = LineSpacing {
        rule: LineSpacingRule::Proportional,
        value: 1.5,
    };
    assert_eq!(spacing(&sided), Some(half_more));
    let hebrew = first("<p dir=rtl style='margin-right:36pt;text-align:right'>\u{5E9}</p>");
    assert_eq!(number(&hebrew, attribute::INDENT_START), Some(36.0));
    assert_eq!(hebrew.alignment(), Alignment::Start);
    assert!(first("<p>a</p><p>b</p>").attributes.is_empty());
    let quote = first("<blockquote>a</blockquote><p>z</p>");
    assert!(quote.attributes.is_empty());
    assert_eq!(quote.style, StyleRef::Quote);
    let far = first("<p style='margin-left:9999pt;margin-top:-5pt;line-height:900'>a</p>");
    assert_eq!(number(&far, attribute::INDENT_START), Some(288.0));
    assert_eq!(number(&far, attribute::SPACE_BEFORE), Some(0.0));
    assert_eq!(spacing(&far).unwrap().value, 4.0);
}

#[test]
fn the_look_can_be_left_out() {
    let original = read(
        "<p style='margin-top:12pt;font-family:\"Comic Neue\",sans-serif;font-size:20px'>a<b>b</b></p>",
    );
    let node = blocks(&original)[0];
    let looked = Marks {
        font: Some("Comic Neue".into()),
        size_tenths: Some(150),
        ..Marks::default()
    };
    let bold = Marks {
        look: Look::BOLD,
        ..looked.clone()
    };
    assert_eq!(runs(node), [("a".into(), looked), ("b".into(), bold)]);
    assert!(has_own_look(&original));
    let mine = without_own_look(&original);
    assert!(!has_own_look(&mine));
    let node = blocks(&mine)[0];
    assert!(node.attributes.is_empty());
    let expected = [
        ("a".to_owned(), Marks::default()),
        ("b".to_owned(), Marks::of(Look::BOLD)),
    ];
    assert_eq!(runs(node), expected);
    assert!(!has_own_look(&read("<p>bare <b>bold</b></p>")));
}

#[test]
fn a_look_the_styles_have_already_is_left_out() {
    let sheet = StyleSheet::default();
    let body = sheet.resolved().paragraph(StyleRef::Body).clone();
    let like_body = format!(
        "<p style='font-family:\"{}\";font-size:{}pt;margin-bottom:{}pt'>same</p>",
        body.font_family, body.font_size, body.space_after
    );
    let fragment = read(&like_body);
    let pasted_into = |style: StyleRef| {
        let target = build(vec![paragraph("title").styled(style)]);
        let caret = Position::new(target.roots()[0], 5);
        without_look_of_styles(&fragment, &sheet, &target, Selection::at(caret))
    };
    assert!(has_own_look(&fragment));
    assert!(!has_own_look(&pasted_into(StyleRef::Body)));
    let in_heading = pasted_into(StyleRef::Heading(1));
    let marks = runs(blocks(&in_heading)[0])[0].1.clone();
    assert_eq!(marks.size_tenths, Some((body.font_size * 10.0) as u16));
    assert_eq!(marks.font, None);
}

#[test]
fn only_the_ends_of_a_fragment_take_the_style_around_them() {
    let sheet = StyleSheet::default();
    let body = sheet.resolved().paragraph(StyleRef::Body).clone();
    let line = format!("<p style='font-size:{}pt'>x</p>", body.font_size);
    let fragment = read(&line.repeat(3));
    let target = build(vec![paragraph("title").styled(StyleRef::Heading(1))]);
    let sizes = |offset: u32| {
        let selection = Selection::at(Position::new(target.roots()[0], offset));
        let fitted = without_look_of_styles(&fragment, &sheet, &target, selection);
        let has_size = |node: &Node| runs(node)[0].1.size_tenths.is_some();
        blocks(&fitted)
            .into_iter()
            .map(has_size)
            .collect::<Vec<_>>()
    };
    assert_eq!(sizes(0), [false, false, true]);
    assert_eq!(sizes(2), [true, false, true]);
    assert_eq!(sizes(5), [true, false, false]);
}

#[test]
fn tables_keep_borders_colors_and_padding() {
    let document = read(
        "<table><tr><td style=\"border-top:1.5pt dashed #ff0000;border-left:none;\
         background-color:#123456;padding:3pt 6pt 9pt 12pt\">a</td>\
         <td style=\"background-color:#d5e5f8\">b</td></tr></table>",
    );
    let check = |document: &Document| {
        let first = cell(document, 0, 0);
        let dashed = BorderLine {
            style: LineStyle::Dashed,
            width: 1.5,
            color: Rgb::from_text("#ff0000"),
        };
        assert_eq!(first.own_border(CellSide::Top), Some(dashed));
        let padding = CellPadding {
            top: 3.0,
            right: 6.0,
            bottom: 9.0,
            left: 12.0,
        };
        assert_eq!(first.own_padding(), Some(padding));
        let shading = |column| {
            let shading = cell(document, 0, column).own_shading();
            shading.unwrap().color()
        };
        assert_eq!(shading(0), Some(exact("#123456")));
        assert_eq!(shading(1), named(NamedColor::Blue));
    };
    check(&document);
    let left = cell(&document, 0, 0).own_border(CellSide::Left);
    assert_eq!(left, Some(BorderLine::NONE));
    let again = again(&document);
    check(&again);
    assert_eq!(cell(&again, 0, 1).own_border(CellSide::Bottom), None);
    assert_eq!(cell(&again, 0, 1).own_padding(), None);
}

#[test]
fn borders_of_word_processors_are_read_in_any_order() {
    let document = read(
        "<p>border: 3pt is only text</p><table><tr>\
         <td style='border:solid windowtext 1.0pt;border-right:none;padding:0cm 5.4pt 0cm 5.4pt'>one</td>\
         <td style='border-bottom:double #00ff00 2.25pt'>two</td></tr></table>",
    );
    assert_eq!(texts(&document)[0], "border: 3pt is only text");
    let line = |style, width, color| BorderLine {
        style,
        width,
        color,
    };
    let first = cell(&document, 0, 0);
    let top = first.own_border(CellSide::Top);
    assert_eq!(top, Some(line(LineStyle::Solid, 1.0, None)));
    let right = first.own_border(CellSide::Right);
    assert_eq!(right, Some(BorderLine::NONE));
    assert_eq!(first.own_padding().unwrap().left, 5.4);
    let second = cell(&document, 0, 1);
    let green = Rgb::from_text("#00ff00");
    let bottom = second.own_border(CellSide::Bottom);
    assert_eq!(bottom, Some(line(LineStyle::Double, 2.25, green)));
    assert_eq!(second.own_border(CellSide::Top), Some(BorderLine::NONE));
}

#[test]
fn a_list_written_by_scribe_comes_back() {
    let item = ListItem::new;
    let nodes = [
        (
            "four",
            ListItem {
                start: Some(4),
                ..item(ListKind::Number, 0)
            },
        ),
        ("inner", item(ListKind::Bullet, 1)),
        ("more", item(ListKind::Continuation, 0)),
        ("five", item(ListKind::Number, 0)),
        ("", item(ListKind::Number, 0)),
        ("open", item(ListKind::Task, 0)),
        (
            "done",
            ListItem {
                checked: true,
                ..item(ListKind::Task, 0)
            },
        ),
    ];
    let written = build(nodes.map(|(text, item)| listed(text, item)).to_vec());
    let read = again(&written);
    let items: Vec<_> = blocks(&read)
        .into_iter()
        .map(|node| (text(node), node.list().unwrap()))
        .collect();
    assert_eq!(items, nodes);
}

#[test]
fn numbers_that_are_written_out_are_kept() {
    let starts = |html: &str| -> Vec<Option<u16>> {
        let document = read(html);
        let items = blocks(&document).into_iter();
        items.map(|node| node.list().unwrap().start).collect()
    };
    assert_eq!(
        starts("<ol><li>a<li value=2>b<li value=7>c<li>d</ol>"),
        [None, None, Some(7), None]
    );
    assert_eq!(starts("<ol start=70000><li>a</ol>"), [Some(u16::MAX)]);
    assert_eq!(starts("<ol start=-3><li>a</ol>"), [None]);
    assert_eq!(starts("<ul type=a><li>a</ul>"), [None]);
}

#[test]
fn items_without_text_of_their_own_are_kept() {
    let document = read("<ul><li></li><li><ul><li>in</li></ul></li><li>x<p>y</p></li></ul>z");
    assert_eq!(
        levels(&document),
        [
            (ListKind::Bullet, 0, ""),
            (ListKind::Bullet, 1, "in"),
            (ListKind::Bullet, 0, "x"),
            (ListKind::Continuation, 0, "y"),
        ]
    );
    let deep = format!("{}x", "<ul><li>".repeat(20));
    assert_eq!(levels(&read(&deep)), [(ListKind::Bullet, 8, "x")]);
    let tasks = read("<ul><li><input type=checkbox checked> a</li><li>\u{2610} b</li></ul>");
    let done = |node: &&Node| node.list().unwrap().checked;
    assert_eq!(texts(&tasks), ["a", "b"]);
    assert_eq!(
        blocks(&tasks).iter().map(done).collect::<Vec<_>>(),
        [true, false]
    );
}

#[test]
fn quotes_come_back_as_quotes() {
    let nodes = vec![
        paragraph("said").styled(StyleRef::Quote),
        paragraph("plain"),
    ];
    let read = again(&build(nodes));
    assert_eq!(texts(&read), ["said", "plain"]);
    assert_eq!(blocks(&read)[0].style, StyleRef::Quote);
    assert_eq!(blocks(&read)[1].style, StyleRef::Body);
}

#[test]
fn strikes_positions_and_colors_are_kept_but_not_plain_black() {
    let second = |html: &str| {
        let document = read(html);
        let runs = runs(blocks(&document)[0]);
        assert_eq!(runs[0].1, Marks::default());
        runs.get(1).map(|run| run.1.clone())
    };
    for (tag, look) in [
        ("s", Look::STRIKETHROUGH),
        ("sup", Look::SUPERSCRIPT),
        ("sub", Look::SUBSCRIPT),
        ("em", Look::ITALIC),
        ("ins", Look::UNDERLINE),
    ] {
        let html = format!("<p>a<{tag}>b</{tag}></p>");
        assert_eq!(second(&html), Some(Marks::of(look)));
    }
    let styled = |style: &str| second(&format!("<p>a<span style='{style}'>b</span></p>"));
    let red = Marks {
        color: named(NamedColor::Red),
        ..Marks::default()
    };
    assert_eq!(styled("color:#c62828"), Some(red));
    let bright = Marks {
        highlight: Some(exact("#ffff00")),
        ..Marks::default()
    };
    assert_eq!(styled("background-color:#ffff00"), Some(bright));
    assert_eq!(styled("color:#000000;background-color:#ffffff"), None);
    let caps = Look::ALL_CAPS | Look::SMALL_CAPS;
    let small = "text-transform:uppercase;font-variant:small-caps";
    assert_eq!(styled(small), Some(Marks::of(caps)));
}

#[test]
fn only_links_into_the_web_are_kept() {
    let document = read(
        "<p>a <a href=\"https://x.org/?a=1&amp;b=2\"><u>page</u></a> and <a href=\"javascript:x()\">script</a> \
         and <a href=\"file:///C:/x.exe\">file</a></p>",
    );
    let runs = runs(blocks(&document)[0]);
    let links: Vec<_> = runs.iter().filter(|run| run.1.link.is_some()).collect();
    let link = linked("https://x.org/?a=1&b=2", Look::default());
    assert_eq!(links, [&("page".to_owned(), link)]);
}

#[test]
fn languages_come_back() {
    let marks = |language: &str| Marks {
        language: Some(language.into()),
        ..Marks::default()
    };
    let nodes = vec![crate::documents::runs(&[
        ("a", Marks::default()),
        ("b", marks("ja")),
        ("c", marks("zh-Hant")),
    ])];
    let document = build(nodes);
    let read = again(&document);
    assert_eq!(runs(blocks(&read)[0]), runs(blocks(&document)[0]));
}

#[test]
fn header_rows_come_back_with_their_look() {
    let row = |text: &str| vec![vec![paragraph(text)], vec![paragraph("x")]];
    let mut nodes = table(vec![row("head"), row("body")]);
    nodes[1].attributes = nodes[1]
        .attributes
        .with(attribute::HEADER, Some("true".into()));
    let read = again(&build(nodes));
    assert_eq!(tables(&read)[0].header_row_count(), 1);
    let head = block(&read, "head");
    assert_eq!(head.alignment(), Alignment::Start);
    assert_eq!(runs(head)[0].1, Marks::default());
}

#[test]
fn leading_rows_of_header_cells_are_header_rows() {
    let document = read(
        "<table><tr><th>a</th><th>b</th></tr><tr><th>c</th><td>d</td></tr><tr><th>e</th><th>f</th></table>",
    );
    assert_eq!(tables(&document)[0].header_row_count(), 1);
    for name in ["a", "c"] {
        let node = block(&document, name);
        assert_eq!(node.alignment(), Alignment::Center);
        assert_eq!(runs(node)[0].1, Marks::of(Look::BOLD));
    }
}

#[test]
fn what_is_hidden_or_runs_is_left_out() {
    let document = read(
        "<title>t</title><script>s</script><style>p{}</style><p>a<!-- c --><span style='display:none'>h</span>\
         <svg><text>v</text></svg><textarea>w</textarea><template>x</template><iframe>y</iframe>b</p>\
         <noscript>n</noscript><div style='mso-element:comment-list'>z</div>",
    );
    assert_eq!(texts(&document), ["ab"]);
}

#[test]
fn empty_and_broken_lines_are_kept() {
    let document = read(
        "<div>one<br>two<br></div><p></p><p><br></p>\n <p>&nbsp;</p>three<div>four</div>five<hr>six",
    );
    let broken = format!("one{LINE_BREAK}two");
    let expected = [
        broken.as_str(),
        "",
        "",
        "three",
        "four",
        "five",
        "<line>",
        "six",
    ];
    assert_eq!(texts(&document), expected);
    let kept = read("<div style='white-space:pre-wrap'>\n<p>a  b\nc </p>\n<p>d</p>\n</div>");
    assert_eq!(texts(&kept), [format!("a  b{LINE_BREAK}c ").as_str(), "d"]);
}

#[test]
fn a_line_comes_back_with_its_page_break_and_its_quote() {
    let page = ParagraphBreak::Page.name();
    let broken = Node::horizontal_line();
    let broken = Node {
        attributes: broken.attributes.with(attribute::BREAK, Some(page.into())),
        ..broken
    };
    let written = build(vec![
        paragraph("one"),
        broken,
        paragraph("two").styled(StyleRef::Quote),
        Node::horizontal_line().styled(StyleRef::Quote),
    ]);
    let read = again(&written);
    let looks = |document: &Document| -> Vec<_> {
        let blocks = blocks(document).into_iter();
        blocks
            .map(|node| (text(node).to_owned(), node.style, node.own_break()))
            .collect()
    };
    assert_eq!(looks(&read), looks(&written));
}

#[test]
fn nothing_to_paste_is_an_error() {
    for html in [
        "",
        "  ",
        "<p>&nbsp;</p>",
        "<img src=x>",
        "<table></table>",
        "<!--",
        "Version:0.9",
    ] {
        assert_eq!(from_html(html), Err(ImportError::NoContent), "{html}");
    }
}

#[test]
fn text_from_word_is_read() {
    let HtmlImport {
        document,
        pictures_left_out,
    } = from_html(WORD).unwrap();
    assert_eq!(pictures_left_out, 1);
    assert_eq!(
        texts(&document),
        [
            "The Rivers",
            "First steps",
            "Some bold and slanted text  with Farbe.",
            "dot",
            "inner",
            "three",
            "four",
            "",
            "River",
            "Length",
            "",
            "site[1]",
            "",
            "The note",
        ]
    );
    assert_eq!(blocks(&document)[0].style, StyleRef::Title);
    assert_eq!(blocks(&document)[1].style, StyleRef::Heading(1));
    let normal = blocks(&document)[2];
    let base = runs(normal)[0].1.clone();
    assert_eq!(base.font.as_deref(), Some("Calibri"));
    assert_eq!(base.size_tenths, Some(110));
    assert_eq!(base.language.as_deref(), Some("en-US"));
    assert_eq!(number(normal, attribute::SPACE_AFTER), Some(8.0));
    assert_eq!(spacing(normal).unwrap().value, 1.07);
    assert_eq!(marks_of(normal, "bold").look, Look::BOLD);
    assert_eq!(marks_of(normal, "slanted").look, Look::ITALIC);
    let colored = marks_of(normal, "Farbe");
    assert_eq!(colored.color, Some(exact("#c00000")));
    assert_eq!(colored.language.as_deref(), Some("de"));
    assert_eq!(
        levels(&document),
        [
            (ListKind::Bullet, 0, "dot"),
            (ListKind::Bullet, 1, "inner"),
            (ListKind::Number, 0, "three"),
            (ListKind::Number, 0, "four"),
        ]
    );
    assert_eq!(block(&document, "three").list().unwrap().start, Some(3));
    assert_eq!(block(&document, "four").list().unwrap().start, None);
    let linked = block(&document, "site[1]");
    assert_eq!(linked.own_break(), Some(ParagraphBreak::Page));
    let site = marks_of(linked, "site");
    assert_eq!(site.link.as_deref(), Some("https://example.org/"));
}

#[test]
fn a_table_from_word_is_read() {
    let document = read(WORD);
    let table = &tables(&document)[0];
    assert_eq!((table.row_count(), table.column_count()), (2, 2));
    assert_eq!(table.header_row_count(), 1);
    let node = document.node(table.id()).unwrap();
    assert_eq!(node.table_alignment(), TableAlignment::Center);
    let shares = document.column_shares(table);
    assert!((shares[0] - 0.75).abs() < 0.001, "{shares:?}");
    let first = cell(&document, 0, 0);
    assert_eq!(first.own_border(CellSide::Left).unwrap().width, 1.0);
    let shading = first.own_shading().unwrap();
    assert_eq!(shading.color(), Some(exact("#d9e2f3")));
    let second = cell(&document, 0, 1);
    assert_eq!(second.own_border(CellSide::Left), Some(BorderLine::NONE));
    assert_eq!(block(&document, "River").alignment(), Alignment::Center);
    assert_eq!(block(&document, "Length").alignment(), Alignment::Start);
    assert_eq!(table.cells_of_row(1)[0].column_span, 2);
    let last = cell(&document, 1, 0);
    assert_eq!(last.vertical_alignment(), VerticalAlignment::Bottom);
}

#[test]
fn text_from_libreoffice_is_read() {
    let document = read(LIBREOFFICE);
    let broken = format!("Rot und weg{LINE_BREAK}neu");
    assert_eq!(
        texts(&document),
        [
            "Flüsse",
            broken.as_str(),
            "zwei",
            "innen",
            "drei",
            "Fluss",
            "Länge",
            "",
            "1230",
            "Ende",
        ]
    );
    let line = blocks(&document)[1];
    assert_eq!(number(line, attribute::INDENT_START), Some(36.0));
    assert_eq!(number(line, attribute::SPACE_AFTER), Some(7.09));
    let red = marks_of(line, "Rot");
    assert_eq!(red.look, Look::BOLD | Look::UNDERLINE);
    assert_eq!(red.color, Some(exact("#c9211e")));
    assert_eq!(red.font.as_deref(), Some("Liberation Serif"));
    assert_eq!(red.size_tenths, Some(140));
    assert_eq!(marks_of(line, "weg").look, Look::STRIKETHROUGH);
    assert_eq!(
        levels(&document),
        [
            (ListKind::Number, 0, "zwei"),
            (ListKind::Bullet, 1, "innen"),
            (ListKind::Number, 0, "drei"),
        ]
    );
    let two = block(&document, "zwei").list().unwrap();
    assert_eq!(two.start, Some(2));
    let table = &tables(&document)[0];
    assert_eq!(table.header_row_count(), 1);
    assert_eq!(document.column_shares(table), [0.25, 0.75]);
    let right = cell(&document, 0, 0).own_border(CellSide::Right);
    assert_eq!(right, Some(BorderLine::NONE));
    let shading = cell(&document, 0, 1).own_shading().unwrap();
    assert_eq!(shading.color(), named(NamedColor::Blue));
    assert_eq!(block(&document, "1230").alignment(), Alignment::End);
    let last = block(&document, "Ende");
    assert_eq!(last.own_break(), Some(ParagraphBreak::Page));
}

#[test]
fn text_from_google_docs_is_read() {
    let HtmlImport {
        document,
        pictures_left_out,
    } = from_html(GOOGLE_DOCS).unwrap();
    assert_eq!(pictures_left_out, 0);
    assert_eq!(
        texts(&document),
        [
            "Rivers",
            "bold  gone2",
            "",
            "dot",
            "inner",
            "done",
            "a",
            "",
            "link"
        ]
    );
    assert_eq!(blocks(&document)[0].style, StyleRef::Heading(1));
    let line = blocks(&document)[1];
    assert_eq!(marks_of(line, "bold  ").look, Look::BOLD | Look::ITALIC);
    let gone = marks_of(line, "gone");
    assert_eq!(gone.look, Look::STRIKETHROUGH);
    assert_eq!(gone.highlight, Some(exact("#ffff00")));
    assert_eq!(gone.color, None);
    assert_eq!(marks_of(line, "2").look, Look::SUPERSCRIPT);
    assert_eq!(
        levels(&document),
        [
            (ListKind::Bullet, 0, "dot"),
            (ListKind::Bullet, 1, "inner"),
            (ListKind::Task, 0, "done"),
        ]
    );
    assert!(block(&document, "done").list().unwrap().checked);
    let table = &tables(&document)[0];
    assert_eq!(document.column_shares(table), [0.25, 0.75]);
    let first = cell(&document, 0, 0);
    let bottom = first.own_border(CellSide::Bottom).unwrap();
    assert_eq!(bottom.color, Rgb::from_text("#ff0000"));
    assert_eq!(first.own_border(CellSide::Top).unwrap().color, None);
    let middle = cell(&document, 0, 1).vertical_alignment();
    assert_eq!(middle, VerticalAlignment::Middle);
    let link = runs(block(&document, "link"))[0].1.clone();
    assert_eq!(link.link.as_deref(), Some("https://example.org/a"));
    assert_eq!((link.look, link.color), (Look::default(), None));
}

#[test]
fn cells_from_excel_are_read() {
    let document = read(EXCEL);
    let broken = format!("x{LINE_BREAK}y");
    assert_eq!(texts(&document), ["Name", "Sum", broken.as_str(), "12.5"]);
    let table = &tables(&document)[0];
    let shares = document.column_shares(table);
    assert!((shares[0] - 1.0 / 3.0).abs() < 0.001, "{shares:?}");
    let name = block(&document, "Name");
    assert_eq!(name.alignment(), Alignment::Center);
    let marks = runs(name)[0].1.clone();
    assert_eq!(marks.look, Look::BOLD);
    assert_eq!(marks.font.as_deref(), Some("Calibri"));
    assert_eq!(marks.color, None);
    let first = cell(&document, 0, 0);
    let thin = BorderLine {
        style: LineStyle::Solid,
        width: 0.5,
        color: None,
    };
    assert_eq!(first.own_border(CellSide::Left), Some(thin));
    let shading = first.own_shading().unwrap();
    assert_eq!(shading.color(), Some(exact("#ffff00")));
    let sum = cell(&document, 0, 1);
    assert_eq!(sum.own_border(CellSide::Left), Some(BorderLine::NONE));
    assert_eq!(block(&document, "12.5").alignment(), Alignment::End);
}

#[test]
fn text_from_a_browser_is_read() {
    let HtmlImport {
        document,
        pictures_left_out,
    } = from_html(BROWSER).unwrap();
    assert_eq!(pictures_left_out, 1);
    let code = format!("a  b{LINE_BREAK}  c");
    assert_eq!(
        texts(&document),
        [
            "Rivers",
            "The Nile is long.",
            "Term",
            "Meaning",
            code.as_str(),
            "Longest",
            "River",
            "km",
            "Nile",
            "6650",
            "4130",
            "H2O and x = 1",
        ]
    );
    assert_eq!(block(&document, "Longest").style, StyleRef::Caption);
    let code = runs(block(&document, &code))[0].1.clone();
    assert_eq!(code.style, Some(CharacterStyleRef::Code));
    let table = &tables(&document)[0];
    assert_eq!(table.header_row_count(), 1);
    assert_eq!(table.cells_of_row(1)[0].row_span, 2);
    let line = blocks(&document)[1];
    let nile = marks_of(line, "Nile");
    assert_eq!((nile.look, nile.size_tenths), (Look::BOLD, Some(120)));
    let last = block(&document, "H2O and x = 1");
    assert_eq!(marks_of(last, "2").look, Look::SUBSCRIPT);
}

fn within_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = std::thread::Builder::new().stack_size(1024 * 1024);
    thread.spawn(work).unwrap().join().unwrap()
}

#[test]
fn deep_nesting_ends_nowhere_bad() {
    for (open, close) in [
        ("<div>", "</div>"),
        ("<b><i>", "</i></b>"),
        ("<ul><li>", "</li></ul>"),
        ("<blockquote><p>", "</p></blockquote>"),
        ("<table><tr><td>", "</td></tr></table>"),
        ("<table><tr><td><ul><li><div>", ""),
        ("<a href='https://a.b'><p>", ""),
        ("<font color=red><p>", "</p>"),
        ("<svg><g>", "</g></svg>"),
        ("<span style='color:red'>", ""),
    ] {
        let html = format!("{}x{}y", open.repeat(20_000), close.repeat(20_000));
        let read = within_stack(move || from_html(&html));
        if let Ok(read) = &read {
            assert_eq!(read.document.validate(), Ok(()), "{open}");
        }
        let is_expected = matches!(
            read,
            Ok(_) | Err(ImportError::TooComplex | ImportError::NoContent)
        );
        assert!(is_expected, "{open}: {read:?}");
    }
    let page = format!("{}one{}<p>two", "<div>".repeat(300), "</div>".repeat(300));
    assert_eq!(texts(&read(&page)), ["one", "two"]);
}

#[test]
fn marks_that_reach_into_deep_elements_are_limited() {
    let read_with = |marks: usize| {
        let marks: String = (0..marks)
            .map(|index| format!("<b class=a{index}>"))
            .collect();
        let html = format!("<p>{marks}x</p>{}y", "<div>".repeat(110));
        within_stack(move || from_html(&html).map(|import| import.document))
    };
    assert_eq!(texts(&read_with(20).unwrap()), ["x", "y"]);
    assert_eq!(read_with(120), Err(ImportError::TooComplex));
}

#[test]
fn tables_nested_too_deeply_leave_their_text() {
    let html = format!(
        "{}<p>deep{}",
        "<table><tr><td>a".repeat(12),
        "</td></tr></table>".repeat(12)
    );
    let document = read(&html);
    assert!(texts(&document).contains(&"deep"));
    let a = texts(&document).into_iter().filter(|text| *text == "a");
    assert_eq!(a.count(), 12);
}

#[test]
fn oversized_tables_are_refused() {
    let wide = format!("<table><tr>{}</table>", "<td>x".repeat(1001));
    assert_eq!(from_html(&wide), Err(ImportError::TooLarge));
    let large = "<tr>".to_owned() + &"<td>".repeat(500);
    let large = format!("<table>{}</table>", large.repeat(101));
    assert_eq!(from_html(&large), Err(ImportError::TooLarge));
    let filled = format!(
        "<table><tr>{}{}</table>",
        "<td>x".repeat(500),
        "<tr><td>".repeat(99)
    );
    assert!(from_html(&filled).is_ok());
    assert_eq!(from_html(&filled.repeat(5)), Err(ImportError::TooLarge));
    let spans = "<table><tr><td rowspan=65000 colspan=1000>a</table>";
    assert_eq!(texts(&read(spans)), ["a"]);
}

#[test]
fn costly_input_ends_in_time() {
    let mut attributes = String::from("<p ");
    let mut rules = String::from("<style>");
    for index in 0..20_000 {
        let _ = write!(attributes, "a{index}=1 ");
        rules += "p{color:red}";
    }
    let many = [
        attributes + ">x",
        rules + "</style>" + &"<p>x".repeat(20),
        "<b class=x>".repeat(300_000),
        "<table>x".repeat(100_000),
        "<p><b><i>x".repeat(50_000),
        "<!--".repeat(300_000),
        "&".repeat(1_000_000),
        format!("<p style='{}'>x", "(\"".repeat(500_000)),
        format!("<style>{}</style><p>x", "a{b:".repeat(200_000)),
        format!("<style>{}</style><p>x", "/*".repeat(400_000)),
    ];
    for html in many {
        let start = Instant::now();
        let shown: String = html.chars().take(20).collect();
        let _ = within_stack(move || from_html(&html).map(|_| ()));
        let elapsed = start.elapsed();
        assert!(elapsed < Duration::from_secs(30), "{shown}: {elapsed:?}");
    }
}

#[test]
fn samples_cut_short_are_read_or_refused() {
    for sample in SAMPLES {
        for length in (0..sample.len()).step_by(61) {
            let part = String::from_utf8_lossy(&sample.as_bytes()[..length]);
            if let Ok(import) = from_html(&part) {
                assert_eq!(import.document.validate(), Ok(()));
            }
        }
    }
}

fn pieces() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "<p>",
        "</p>",
        "<b>",
        "</b>",
        "<table>",
        "</table>",
        "<tr>",
        "<td>",
        "</td>",
        "<th>",
        "<td rowspan=0 colspan=3>",
        "<ul>",
        "</ul>",
        "<ol start=0>",
        "<li>",
        "</li>",
        "<br>",
        "<hr>",
        "<a href='http://x'>",
        "</a>",
        "text",
        " ",
        "\n",
        "&nbsp;",
        "<pre>",
        "</pre>",
        "<caption>",
        "<col span=9>",
        "<tbody>",
        "<thead>",
        "<div style='page-break-before:always'>",
        "</div>",
        "<p style='mso-list:l0 level3 lfo1'>",
        "<span style='mso-list:Ignore'>1.</span>",
        "<svg>",
        "<math>",
        "<select>",
        "<template>",
        "</template>",
        "<style>p{color:red}</style>",
        "<input type=checkbox>",
        "\u{2611} ",
        "\u{FFFC}",
        "\u{2028}",
        "<form>",
        "<frameset>",
        "</html>",
        "<body lang=x>",
        "<!-- ",
        "-->",
        "<![CDATA[",
        "<td style='display:none'>",
    ])
}

proptest! {
    #[test]
    fn random_tags_never_break_a_document(parts in prop::collection::vec(pieces(), 0..60)) {
        if let Ok(import) = from_html(&parts.concat()) {
            prop_assert_eq!(import.document.validate(), Ok(()));
        }
    }

    #[test]
    fn changed_samples_never_break_a_document(
        sample in prop::sample::select(SAMPLES.to_vec()),
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..20),
    ) {
        let mut bytes = sample.as_bytes().to_vec();
        for (at, byte) in changes {
            let at = at.index(bytes.len());
            bytes[at] = byte;
        }
        if let Ok(import) = from_html(&String::from_utf8_lossy(&bytes)) {
            prop_assert_eq!(import.document.validate(), Ok(()));
        }
    }

    #[test]
    fn what_scribe_writes_is_read_the_same_twice(document in documents()) {
        let html = to_html(&document, &StyleSheet::default(), &Assets::new());
        if let Ok(first) = from_html(&html) {
            let written = to_html(&first.document, &StyleSheet::default(), &Assets::new());
            let second = from_html(&written).unwrap().document;
            prop_assert_eq!(texts(&second), texts(&first.document));
            prop_assert_eq!(levels(&second), levels(&first.document));
        }
    }
}
