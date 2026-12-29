use odist_core::{
    BlockPicture, ColorChoice, Document, LINE_BREAK, Look, NamedColor, NodeKind, Picture, StyleRef,
    attribute, given_tags, written_tags,
};
use odist_interchange::{LeftOut, Vault, VaultNote, from_vault_note};
use proptest::prelude::*;
use std::sync::Arc;

struct Shelf;

impl Vault for Shelf {
    fn picture(&mut self, address: &str) -> Option<Picture> {
        address.ends_with("map one.png").then(|| Picture {
            asset: "a".repeat(64),
            pixel_width: 40,
            pixel_height: 20,
            description: String::new(),
        })
    }

    fn note(&mut self, address: &str) -> Option<Arc<str>> {
        let name = address.split('#').next().unwrap_or_default();
        let is_known = ["", "Ship", "Ship.md", "Old Port"].contains(&name);
        is_known.then(|| format!("note:{address}").into())
    }
}

fn note(markdown: &str) -> VaultNote {
    from_vault_note(markdown.as_bytes(), &mut Shelf, false).unwrap()
}

fn texts(document: &Document) -> Vec<String> {
    let texts = document.blocks().filter_map(|block| block.text());
    texts.map(|text| text.as_str().to_owned()).collect()
}

fn links(document: &Document) -> Vec<(String, String)> {
    let mut links = Vec::new();
    for text in document.blocks().filter_map(|block| block.text()) {
        let mut letters = text.as_str().chars();
        for run in text.runs() {
            let part: String = letters.by_ref().take(run.length as usize).collect();
            links.extend(run.marks.link.as_ref().map(|link| (part, link.to_string())));
        }
    }
    links
}

#[test]
fn links_between_notes_are_asked_for_and_unknown_ones_stay_text() {
    let read = note(
        "[[Ship]] [[Ship|the *ship*]] [[Ship#The Deck]] [[#Here]] [[Lost]] \
         [port](Old%20Port) [no](Lost.md) [web](https://a.b) `[[Ship]]`\n\n\
         | a |\n|---|\n| [[Ship\\|boat]] |\n",
    );
    assert_eq!(
        texts(&read.document),
        [
            "Ship the ship Ship > The Deck Here Lost port no web [[Ship]]",
            "a",
            "boat",
            ""
        ]
    );
    let expected = [
        ("Ship", "note:Ship"),
        ("the ", "note:Ship"),
        ("ship", "note:Ship"),
        ("Ship > The Deck", "note:Ship#The Deck"),
        ("Here", "note:#Here"),
        ("port", "note:Old Port"),
        ("web", "https://a.b"),
        ("boat", "note:Ship"),
    ];
    let expected = expected.map(|(text, link)| (text.to_owned(), link.to_owned()));
    assert_eq!(links(&read.document), expected);
    assert_eq!(read.left_out.links, ["Lost", "Lost.md"]);
}

#[test]
fn embedded_pictures_are_found_with_their_width() {
    let read = note(
        "![[map one.png|350]]\n\n![[x/map one.png|a map]]\n\n![old|70](map%20one.png)\n\n\
         ![[Ship]] ![[song.mp3]] ![[plan.pdf|the plan]]\n",
    );
    let blocks: Vec<_> = read.document.blocks().cloned().collect();
    let pictures: Vec<_> = blocks
        .iter()
        .filter_map(|node| BlockPicture::of(node))
        .collect();
    let shown: Vec<_> = pictures
        .iter()
        .map(|block| (block.picture.description.as_str(), block.width_percent))
        .collect();
    assert_eq!(shown, [("", Some(50)), ("a map", None), ("old", Some(10))]);
    assert_eq!(texts(&read.document), ["Ship song.mp3 the plan"]);
    assert_eq!(links(&read.document).len(), 1);
    assert_eq!(read.left_out.embeds, ["Ship"]);
    assert_eq!(read.left_out.files, ["song.mp3", "plan.pdf"]);
}

#[test]
fn lines_highlights_and_formulas_are_kept() {
    let read = note("one\ntwo ==three *four*== a == b\n\n$a_1 b_1$ and `==x==`\n");
    let line = format!("one{LINE_BREAK}two three four a == b");
    assert_eq!(texts(&read.document), [&line, "$a_1 b_1$ and ==x=="]);
    let first = read.document.block_at(0).unwrap().text().unwrap();
    let yellow = Some(ColorChoice::Named(NamedColor::Yellow));
    let runs: Vec<_> = first
        .runs()
        .iter()
        .map(|run| (run.length, run.marks.highlight, run.marks.look))
        .collect();
    let plain = Look::default();
    assert_eq!(
        runs,
        [
            (8, None, plain),
            (6, yellow, plain),
            (4, yellow, Look::ITALIC),
            (7, None, plain)
        ]
    );
    assert_eq!(read.left_out.formulas, 1);
    let joined = from_vault_note(b"one\ntwo", &mut Shelf, true).unwrap();
    assert_eq!(texts(&joined.document), ["one two"]);
}

#[test]
fn callouts_with_own_kinds_keep_their_titles_and_content() {
    let read = note(
        "> [!info] Read *this*\n> first\n>\n> - item\n>\n> > [!danger]\n> > inner\n\n\
         > [!tip]\n> hint\n\n> just said\n\nafter\n",
    );
    let listed = note("- > [!tip] Go\n  > in\n\nout\n");
    let out = listed.document.blocks().last().unwrap();
    assert_eq!((out.text().unwrap().as_str(), out.parent), ("out", None));
    assert_eq!(
        texts(&read.document),
        ["first", "item", "inner", "hint", "just said", "after"]
    );
    let box_of = |index: usize| {
        let parent = read.document.block_at(index).unwrap().parent?;
        let holder = read.document.node(parent)?;
        assert_eq!(holder.kind, NodeKind::Callout);
        let named = |name| holder.attributes.get(name).and_then(|value| value.as_str());
        Some((
            named(attribute::CALLOUT_KIND).unwrap().to_owned(),
            named(attribute::CALLOUT_TITLE).map(str::to_owned),
        ))
    };
    let titled = |kind: &str, title: &str| Some((kind.to_owned(), Some(title.to_owned())));
    assert_eq!(box_of(0), titled("note", "Read this"));
    assert_eq!(box_of(1), titled("note", "Read this"));
    assert_eq!(box_of(2), titled("warning", "Danger"));
    assert_eq!(box_of(3), Some(("tip".to_owned(), None)));
    assert_eq!(box_of(4), None);
    let quote = read.document.block_at(4).unwrap();
    assert_eq!(quote.style, StyleRef::Quote);
}

#[test]
fn properties_comments_and_queries_are_named() {
    let read = note(
        "---\ntags:\n  - plot\n  - 2024\n  - world/city\ndate created: 2024-01-01\n\
         aliases: []\nstatus: draft\n---\n# One %%hidden%% #sea\n<!-- gone -->\n\n\
         ```dataview\nlist\n```\n",
    );
    assert_eq!(texts(&read.document)[0], "One  #sea");
    assert_eq!(given_tags(read.document.details()), ["plot", "world/city"]);
    let first = read.document.block_at(0).unwrap();
    assert_eq!(written_tags(first.text().unwrap()).len(), 1);
    let expected = LeftOut {
        comments: 2,
        code: vec!["dataview".into()],
        properties: vec!["date created".into(), "status".into()],
        tags: vec!["2024".into()],
        ..LeftOut::default()
    };
    assert_eq!(read.left_out, expected);
    assert!(note("plain\n").left_out.is_empty());
    for text in ["---\n\nfirst\n\n---\n", "---\na: b\nfirst\n---\n"] {
        let read = note(text);
        assert!(texts(&read.document).concat().contains("first"));
        assert!(read.left_out.is_empty());
    }
}

#[test]
fn marked_paragraphs_are_known_by_their_name() {
    let read = note("first ^one\n\n- item ^two-2\n\n| a |\n|---|\n| b |\n\n^three\n\n2^3 x^y\n");
    assert_eq!(
        texts(&read.document),
        ["first", "item", "a", "b", "2^3 x^y"]
    );
    let place = |name: &str| {
        let id = read.places[name];
        read.document.blocks().position(|block| block.id == id)
    };
    assert_eq!(place("one"), Some(0));
    assert_eq!(place("two-2"), Some(1));
    assert_eq!(place("three"), Some(3));
}

const PIECES: [&str; 30] = [
    "[[",
    "]]",
    "![[",
    "|",
    "#",
    "==",
    "%%",
    "$",
    "$$",
    "\n",
    "\n\n",
    "> ",
    "[!info]",
    "- ",
    "^a",
    "`",
    "```\n",
    "---\n",
    "tags: [a, 1]\n",
    "Ship",
    "map one.png",
    "    ",
    "*",
    "**",
    "é",
    " ",
    "a: b\n",
    "\\",
    "| a |\n|--|\n",
    "[^1]",
];

proptest! {
    #[test]
    fn any_note_can_be_read(
        pieces in prop::collection::vec(prop::sample::select(PIECES.to_vec()), 0..60)
    ) {
        let read = note(&pieces.concat());
        prop_assert_eq!(read.document.validate(), Ok(()));
        for id in read.places.values() {
            prop_assert!(read.document.node(*id).is_some());
        }
    }
}
