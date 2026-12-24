#![allow(clippy::unwrap_used)]

#[path = "../../scribe-text/tests/support/emoji_font.rs"]
#[allow(dead_code)]
mod fonts;
mod support;

use fonts::text_font;
use scribe_core::{Marks, Node, StyleSheet, Text};
use scribe_layout::{DocumentLayout, Sheet};
use scribe_scene::Layer;
use scribe_text::{FontSources, Fonts, Typesetter};
use support::*;

#[test]
fn the_language_of_a_text_reaches_the_choice_of_its_font() {
    let (japanese, chinese) = (text_font("Japanese", "河"), text_font("Chinese", "河水"));
    let fonts = Fonts::new(FontSources::Bundled)
        .with_fallback_font(japanese.clone(), *b"Hani", "ja")
        .with_fallback_font(chinese.clone(), *b"Hani", "zh-TW");
    let marks = Marks {
        language: Some("zh-TW".into()),
        ..Marks::default()
    };
    let nodes = [Text::plain("河"), Text::marked("河", marks)].map(Node::paragraph);
    let layout = DocumentLayout::new(
        document_of(nodes.into()),
        StyleSheet::default().resolved().clone(),
        Sheet::endless(WIDTH),
        VIEW,
        Typesetter::new(fonts),
    );
    let frame = frame(&layout);
    let used: Vec<&[u8]> = frame
        .layer(Layer::Text)
        .glyphs
        .iter()
        .map(|run| (*run.font.bytes).as_ref())
        .collect();
    assert_eq!(used, [&japanese[..], &chinese[..]]);
}
