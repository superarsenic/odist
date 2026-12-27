use crate::budget::{Budget, Cancel};
use crate::export::{Listed, plain_text_with, to_html_fragment};
use crate::html::{changed, from_html_within};
use crate::json::from_json_within;
use crate::{Assets, ClipboardContents, base64, to_json, without_own_look};
use odist_core::{Document, DocumentParts, Headings, Id, Node, StyleSheet, Text, attribute};
use std::collections::HashMap;
use std::sync::Arc;

const OWN_START: &str = "<meta name=\"odist-fragment\" content=\"";
const OWN_END: char = '"';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedText {
    pub html: String,
    pub text: String,
}

impl CopiedText {
    pub fn of(
        fragment: &Document,
        sheet: &StyleSheet,
        assets: &Assets,
        headings: &Arc<Headings>,
    ) -> Self {
        let listed = Listed {
            headings: Arc::clone(headings),
            addresses: HashMap::new(),
        };
        let fragment = &without_list_of_a_single_paragraph(fragment);
        let own = base64::encode(to_json(fragment, assets).as_bytes());
        let shown = to_html_fragment(fragment, sheet, assets, &listed);
        let mut text = plain_text_with(fragment, &listed);
        text.pop();
        Self {
            html: format!("<meta charset=\"utf-8\">{OWN_START}{own}{OWN_END}>{shown}"),
            text,
        }
    }
}

fn without_list_of_a_single_paragraph(fragment: &Document) -> Document {
    if fragment.blocks().count() != 1 {
        return fragment.clone();
    }
    changed(fragment, |node| Node {
        attributes: node.attributes.with(attribute::LIST, None),
        ..node.clone()
    })
}

fn own_part_of(html: &str) -> Option<Vec<u8>> {
    let (_, rest) = html.split_once(OWN_START)?;
    let (own, _) = rest.split_once(OWN_END)?;
    base64::decode(own)
}

impl ClipboardContents {
    pub fn new(html: Option<String>, text: Option<String>) -> Self {
        Self {
            own: html.as_deref().and_then(own_part_of),
            html,
            text,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }

    pub fn size(&self) -> usize {
        let own = self.own.as_ref().map_or(0, Vec::len);
        let texts = [&self.html, &self.text].into_iter().flatten();
        own + texts.map(String::len).sum::<usize>()
    }
}

pub fn read_fragment(contents: &ClipboardContents, cancel: &Cancel) -> Option<(Document, Assets)> {
    let budget = Budget::without_end().until(cancel);
    let own = contents.own.as_deref();
    if let Some(own) = own.and_then(|own| from_json_within(own, &budget).ok()) {
        return Some((own.document, own.assets));
    }
    let budget = Budget::usual().until(cancel);
    let html = contents.html.as_deref();
    if let Some(html) = html.and_then(|html| from_html_within(html, &budget).ok()) {
        return Some((without_own_look(&html.document), Assets::new()));
    }
    let text = contents.text.as_deref()?;
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.strip_suffix('\n').unwrap_or(&text);
    if text.is_empty() {
        return None;
    }
    let paragraphs = text
        .split('\n')
        .map(|line| Node::paragraph(Text::plain(line)));
    let parts = DocumentParts::in_order(Id::generate(), paragraphs.collect());
    let document = Document::from_parts(parts).ok()?;
    Some((document, Assets::new()))
}
