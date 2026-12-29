use crate::documents::{build, paragraph, runs};
use crate::export::{linked, notes, object, picture, pictures, styled, table};
use odist_core::{
    CharacterStyleRef, ColorChoice, Document, Id, InlineObject, Look, Marks, NamedColor, Node,
    StyleRef, StyleSheet, Text,
};
use odist_interchange::{
    Goal, GoalHeading, Listed, MarkdownChoices, from_markdown, markdown_with, to_markdown,
};
use proptest::prelude::*;

const TO: &str = "odist:goal";

fn goal(heading: Option<&str>) -> Goal {
    Goal {
        path: "part/The Harbour.md".into(),
        note: "The Harbour".into(),
        is_own: false,
        heading: heading.map(|title| GoalHeading {
            anchor: "slug".into(),
            title: title.into(),
        }),
    }
}

fn written_to(document: &Document, goal: Goal, for_obsidian: bool) -> String {
    let sheet = StyleSheet::default();
    let mut listed = Listed::own(document, &sheet);
    listed.links.insert(TO.into(), goal.into());
    let choices = MarkdownChoices {
        for_obsidian,
        ..MarkdownChoices::default()
    };
    markdown_with(document, &sheet, &pictures(), "images", &listed, choices)
}

fn to_goal() -> Marks {
    linked(TO, Look::default())
}

fn with_link(text: &Text) -> Text {
    let mut marks = text.runs()[0].marks.clone();
    marks.link = Some(TO.into());
    Text::marked(text.as_str(), marks)
}

fn highlighted(look: Look) -> Marks {
    Marks {
        highlight: Some(ColorChoice::Named(NamedColor::Green)),
        ..Marks::of(look)
    }
}

fn wiki(parts: &[(&str, Marks)], goal: Goal) -> String {
    written_to(&build(vec![runs(parts)]), goal, true)
}

fn for_obsidian(node: Node) -> String {
    written_to(&build(vec![node]), goal(None), true)
}

#[test]
fn a_link_leads_to_the_file_and_the_heading_of_its_goal() {
    let plain = |goal| {
        let parts = [
            ("to ", to_goal()),
            ("the", linked(TO, Look::BOLD)),
            (" port", to_goal()),
        ];
        written_to(&build(vec![runs(&parts)]), goal, false)
    };
    assert_eq!(
        plain(goal(None)),
        "[to **the** port](<part/The Harbour.md>)\n"
    );
    assert_eq!(
        plain(goal(Some("Quay"))),
        "[to **the** port](<part/The Harbour.md#slug>)\n"
    );
    let own = Goal {
        is_own: true,
        ..goal(Some("Quay"))
    };
    assert_eq!(plain(own), "[to **the** port](<#slug>)\n");
    let odd = Goal {
        path: "In C# 100%.md".into(),
        ..goal(Some("Quay"))
    };
    assert_eq!(plain(odd), "[to **the** port](<In C%23 100%25.md#slug>)\n");
}

#[test]
fn a_wiki_link_names_the_chapter_the_heading_and_the_text() {
    let own = |heading| Goal {
        is_own: true,
        ..goal(heading)
    };
    for (label, goal, written) in [
        ("The Harbour", goal(None), "[[The Harbour]]\n"),
        ("the port", goal(None), "[[The Harbour|the port]]\n"),
        (
            "Tom & Jerry",
            goal(Some("A quay")),
            "[[The Harbour#A quay|Tom & Jerry]]\n",
        ),
        ("below", own(Some("A quay")), "[[#A quay|below]]\n"),
        ("this", own(None), "[[The Harbour|this]]\n"),
        (
            "x",
            goal(Some("#1: a|b ^c %% [[d]] \\e")),
            "[[The Harbour#1 a b c d e|x]]\n",
        ),
        ("x", goal(Some("##")), "[[The Harbour|x]]\n"),
    ] {
        assert_eq!(wiki(&[(label, to_goal())], goal), written);
    }
}

#[test]
fn the_formatting_of_a_whole_wiki_link_goes_around_it() {
    let bold = linked(TO, Look::BOLD | Look::ITALIC);
    let plain = Marks::default;
    let parts = [("a ", plain()), (" port ", bold), ("b", plain())];
    assert_eq!(
        wiki(&parts, goal(None)),
        "a  **_[[The Harbour|port]]_** b\n"
    );
    let marked = Marks {
        highlight: highlighted(Look::default()).highlight,
        ..to_goal()
    };
    assert_eq!(
        wiki(&[("port", marked)], goal(None)),
        "==[[The Harbour|port]]==\n"
    );
    let parts = [("no!", plain()), ("port", to_goal())];
    assert_eq!(wiki(&parts, goal(None)), "no\\![[The Harbour|port]]\n");
}

#[test]
fn a_label_that_cannot_stand_in_a_wiki_link_gets_an_ordinary_link() {
    let address = "(part/The%20Harbour.md#A%20%28b%29)";
    let code = Marks {
        link: Some(TO.into()),
        ..styled(CharacterStyleRef::Code)
    };
    for (parts, label) in [
        (vec![("a]]b", to_goal())], "a\\]\\]b"),
        (vec![("a_b", to_goal())], "a\\_b"),
        (vec![("&amp;", to_goal())], "\\&amp;"),
        (vec![("a\u{2028}b", to_goal())], "a\\\nb"),
        (vec![("go", code)], "`go`"),
        (
            vec![("see ", to_goal()), ("it", linked(TO, Look::BOLD))],
            "see **it**",
        ),
    ] {
        let written = wiki(&parts, goal(Some("A (b)")));
        assert_eq!(written, format!("[{label}]{address}\n"));
    }
    let odd = Goal {
        note: "In C#".into(),
        path: "In C#.md".into(),
        ..goal(None)
    };
    assert_eq!(wiki(&[("x", to_goal())], odd), "[x](In%20C%23.md)\n");

    let shown = with_link(&object(picture("map").to_object(), Look::default()));
    assert_eq!(
        for_obsidian(Node::paragraph(shown)),
        "[![map](<images/aaaaaaaaaaaa.png>)](part/The%20Harbour.md)\n"
    );
}

#[test]
fn a_footnote_mark_never_opens_a_wiki_link() {
    let note = Id::generate();
    let mark = with_link(&object(InlineObject::footnote_mark(note), Look::default()));
    let written = |text: Text| {
        let mut nodes = vec![Node::paragraph(text)];
        nodes.extend(notes(vec![(note, vec![paragraph("n")])]));
        let written = written_to(&build(nodes), goal(None), true);
        written.lines().next().unwrap().to_owned()
    };
    let label = Text::marked("port", to_goal());
    assert_eq!(
        written(label.joined(&mark)),
        "[port[^1]](part/The%20Harbour.md)"
    );
    assert_eq!(written(mark.joined(&label)), "[^1][[The Harbour|port]]");
    assert_eq!(written(mark), "[^1]");
}

#[test]
fn the_bar_of_a_wiki_link_is_escaped_in_a_table() {
    let cell = vec![runs(&[("port", to_goal())])];
    let list = vec![Node::contents()];
    let mut nodes = table(vec![vec![cell, list]]);
    nodes.push(paragraph("Quay").styled(StyleRef::Heading(1)));
    let written = written_to(&build(nodes), goal(None), true);
    assert_eq!(
        written,
        "| [[The Harbour\\|port]] | [[#Quay\\|Quay]] |\n| --- | --- |\n\n# Quay\n"
    );
}

#[test]
fn tables_of_contents_are_wiki_links() {
    let heading = |text| paragraph(text).styled(StyleRef::Heading(1));
    let nodes = vec![Node::contents(), heading("The quay: west"), heading("a_b")];
    let written = written_to(&build(nodes), goal(None), true);
    assert!(
        written.starts_with("- [[#The quay west|The quay: west]]\n- [a\\_b](#a_b)\n"),
        "{written}"
    );
}

#[test]
fn highlighted_text_is_marked_only_for_obsidian() {
    let plain = Marks::default;
    let of = highlighted;
    for (parts, written) in [
        (
            vec![
                ("a ", plain()),
                (" b ", of(Look::default())),
                ("c", plain()),
            ],
            "a  ==b== c\n",
        ),
        (
            vec![("a", of(Look::BOLD)), (" b", of(Look::default()))],
            "==**a** b==\n",
        ),
        (
            vec![
                ("a", plain()),
                ("“b”", of(Look::default())),
                (" c=", plain()),
                ("d", of(Look::default())),
            ],
            "a<mark>“b”</mark> c\\===d==\n",
        ),
        (
            vec![("=b=", of(Look::default())), ("= c", plain())],
            "==\\=b\\===\\= c\n",
        ),
    ] {
        let document = build(vec![runs(&parts)]);
        assert_eq!(written_to(&document, goal(None), true), written);
        let bare: Vec<_> = parts
            .iter()
            .map(|(text, marks)| (*text, Marks::of(marks.look)))
            .collect();
        let [marked, bare] = [document, build(vec![runs(&bare)])]
            .map(|document| to_markdown(&document, &StyleSheet::default(), &pictures(), ""));
        assert_eq!(marked, bare);
    }
}

#[test]
fn signs_of_obsidian_are_escaped_only_for_obsidian() {
    let text = "a == b = 1 [[c]] %%d%% 5% $e$";
    assert_eq!(
        for_obsidian(paragraph(text)),
        "a \\=\\= b = 1 \\[\\[c\\]\\] \\%\\%d\\%\\% 5% \\$e\\$\n"
    );
    let document = build(vec![paragraph(text)]);
    assert_eq!(
        to_markdown(&document, &StyleSheet::default(), &pictures(), ""),
        "a == b = 1 \\[\\[c\\]\\] %%d%% 5% $e$\n"
    );
}

fn without_escaped_signs(written: &str) -> String {
    let mut out = String::new();
    let mut letters = written.chars();
    while let Some(letter) = letters.next() {
        if letter == '\\' {
            letters.next();
            out.push('.');
        } else {
            out.push(letter);
        }
    }
    out
}

proptest! {
    #[test]
    fn text_for_obsidian_keeps_its_letters_and_opens_nothing(middle in "[ab =%$\\[\\]\\\\*!|]{0,14}") {
        let text = format!("x{middle}y");
        let written = for_obsidian(paragraph(&text));
        let bare = without_escaped_signs(&written);
        for sign in ["==", "%%", "[[", "$"] {
            prop_assert!(!bare.contains(sign), "{}", written);
        }
        let read = from_markdown(written.as_bytes(), &mut |_| None).unwrap().document;
        prop_assert_eq!(read.blocks().next().unwrap().text().unwrap().as_str(), text);
    }
}
