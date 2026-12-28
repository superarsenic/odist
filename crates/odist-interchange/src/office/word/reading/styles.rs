use super::format::{ParagraphFormat, TextFormat, Theme, is_on};
use crate::office::tree::Element;
use odist_core::style::BoxStyleRef;
use odist_core::{
    CharacterStyleRef, MAX_HEADING_LEVEL, Node, NodeKind, StyleRef, StyleSheet, attribute,
};
use std::collections::HashMap;

const LONGEST_CHAIN: usize = 50;
const BOX_PREFIX: &str = "box ";
const BOX_LABEL: &str = "box label";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    None,
    BoxLabel,
    Hyperlink,
}

#[derive(Clone, Debug, Default)]
pub struct WordStyle {
    pub name: String,
    pub based_on: Option<String>,
    pub text: TextFormat,
    pub paragraph: ParagraphFormat,
    pub style: StyleRef,
    pub character: Option<CharacterStyleRef>,
    pub role: Role,
}

#[derive(Default)]
pub struct WordStyles<'a> {
    all: HashMap<&'a str, WordStyle>,
    pub tables: HashMap<&'a str, &'a Element>,
    pub usual: WordStyle,
    pub defaults: TextFormat,
}

struct Known {
    paragraphs: HashMap<String, StyleRef>,
    characters: HashMap<String, CharacterStyleRef>,
}

impl Known {
    fn of(sheet: &StyleSheet) -> Self {
        let styles = sheet.styles();
        let mut paragraphs = HashMap::new();
        for style in styles.paragraphs.keys() {
            if let (StyleRef::Custom(_), Some(name)) = (style, styles.paragraphs.name(style)) {
                paragraphs.insert(name.to_lowercase(), style);
            }
        }
        let mut characters = HashMap::new();
        for style in styles.characters.keys() {
            if let Some(name) = styles.characters.name(style)
                && matches!(style, CharacterStyleRef::Custom(_))
            {
                characters.insert(name.to_lowercase(), style);
            }
        }
        Self {
            paragraphs,
            characters,
        }
    }

    fn paragraph(&self, name: &str) -> Option<StyleRef> {
        let level = |prefix| {
            let level = name.strip_prefix(prefix)?.trim().parse::<u8>().ok()?;
            (level > 0).then_some(level)
        };
        if let Some(level) = level("heading ") {
            return Some(StyleRef::Heading(level.min(MAX_HEADING_LEVEL)));
        }
        if let Some(level) = level("toc ") {
            return Some(StyleRef::Contents(level.min(MAX_HEADING_LEVEL)));
        }
        Some(match name {
            "normal" => StyleRef::Body,
            "title" => StyleRef::Title,
            "subtitle" => StyleRef::Subtitle,
            "caption" => StyleRef::Caption,
            "quote" | "quotations" | "intense quote" => StyleRef::Quote,
            "footnote text" | "endnote text" => StyleRef::Footnote,
            name => return self.paragraphs.get(name).copied(),
        })
    }

    fn character(&self, name: &str) -> Option<CharacterStyleRef> {
        Some(match name {
            "emphasis" => CharacterStyleRef::Emphasis,
            "strong" => CharacterStyleRef::Strong,
            "html code" => CharacterStyleRef::Code,
            name => return self.characters.get(name).copied(),
        })
    }
}

impl<'a> WordStyles<'a> {
    pub fn read(part: Option<&'a Element>, theme: &Theme, sheet: &StyleSheet) -> Self {
        let Some(part) = part else {
            return Self::default();
        };
        let known = Known::of(sheet);
        let defaults = part.child("w:docDefaults");
        let default = |outer, inner| defaults.and_then(|all| all.within(&[outer, inner]));
        let mut styles = Self {
            defaults: TextFormat::read(default("w:rPrDefault", "w:rPr"), theme),
            usual: WordStyle {
                paragraph: ParagraphFormat::read(default("w:pPrDefault", "w:pPr")),
                ..WordStyle::default()
            },
            ..Self::default()
        };
        let mut written: HashMap<&str, WordStyle> = HashMap::new();
        let mut usual = None;
        for style in part.all("w:style") {
            let Some(id) = style.attribute("w:styleId") else {
                continue;
            };
            let kind = style.attribute("w:type").unwrap_or("paragraph");
            if kind == "table" {
                styles.tables.insert(id, style);
                continue;
            }
            let is_default = matches!(style.attribute("w:default"), Some("1" | "true" | "on"));
            if is_default && kind == "paragraph" {
                usual = Some(id);
            }
            let value = |name| Some(style.child(name)?.attribute("w:val")?.to_owned());
            let name = value("w:name").unwrap_or_default();
            let name = name.trim().to_lowercase();
            written.insert(
                id,
                WordStyle {
                    based_on: value("w:basedOn"),
                    text: TextFormat::read(style.child("w:rPr"), theme),
                    paragraph: ParagraphFormat::read(style.child("w:pPr")),
                    style: known.paragraph(&name).unwrap_or_default(),
                    character: known.character(&name),
                    role: match name.as_str() {
                        BOX_LABEL => Role::BoxLabel,
                        "hyperlink" | "followedhyperlink" => Role::Hyperlink,
                        _ => Role::None,
                    },
                    name,
                },
            );
        }
        for (id, own) in &written {
            let resolved = styles.resolved(own, &written, &known);
            styles.all.insert(id, resolved);
        }
        let usual = usual.and_then(|id| styles.all.get(id)).cloned();
        styles.usual = usual.unwrap_or(styles.usual);
        styles
    }

    fn resolved(
        &self,
        own: &WordStyle,
        written: &HashMap<&str, WordStyle>,
        known: &Known,
    ) -> WordStyle {
        let next = |style: &&WordStyle| written.get(style.based_on.as_deref()?);
        let chain: Vec<&WordStyle> = std::iter::successors(Some(own), next)
            .take(LONGEST_CHAIN)
            .collect();
        let mut resolved = WordStyle {
            text: TextFormat::default(),
            paragraph: self.usual.paragraph.clone(),
            ..own.clone()
        };
        for style in chain.iter().rev() {
            resolved.text = resolved.text.beneath(&style.text);
            resolved.paragraph = resolved.paragraph.beneath(&style.paragraph);
        }
        let outline = resolved
            .paragraph
            .outline
            .filter(|level| *level < MAX_HEADING_LEVEL);
        let named = chain.iter().find_map(|style| known.paragraph(&style.name));
        resolved.style = match (known.paragraph(&own.name), outline) {
            (Some(style), _) => style,
            (None, Some(level)) => StyleRef::Heading(level + 1),
            (None, None) => named.unwrap_or_default(),
        };
        resolved
    }

    pub fn paragraph(&self, id: Option<&str>) -> &WordStyle {
        id.and_then(|id| self.all.get(id)).unwrap_or(&self.usual)
    }

    pub fn character(&self, id: &str) -> Option<&WordStyle> {
        self.all.get(id)
    }

    pub fn box_named(&self, table_style: &str, sheet: &StyleSheet) -> Option<BoxStyleRef> {
        let style = self.tables.get(table_style)?;
        let name = style.child("w:name")?.attribute("w:val")?.to_lowercase();
        let name = name.strip_prefix(BOX_PREFIX)?;
        let boxes = &sheet.styles().boxes;
        let mut keys = boxes.keys();
        let found = keys.find(|key| {
            let known = boxes.name(*key);
            known.is_some_and(|known| known.to_lowercase() == name)
        });
        Some(found.unwrap_or(BoxStyleRef::Note))
    }

    pub fn box_labelled(&self, label: &str, sheet: &StyleSheet) -> BoxStyleRef {
        let mut keys = sheet.styles().boxes.keys();
        let found = keys.find(|key| {
            let node = Node::container(NodeKind::Callout);
            let kind = Some(key.name().into());
            let attributes = node.attributes.with(attribute::CALLOUT_KIND, kind);
            let shown = sheet.resolved().callout(&Node { attributes, ..node });
            shown.label.as_deref() == Some(label)
        });
        found.unwrap_or(BoxStyleRef::Note)
    }

    pub fn table_chain(&self, id: &str) -> Vec<&'a Element> {
        let mut chain = Vec::new();
        let mut next = Some(id);
        while let Some(style) = next.and_then(|id| self.tables.get(id)) {
            if chain.len() >= LONGEST_CHAIN {
                break;
            }
            chain.push(*style);
            next = style
                .child("w:basedOn")
                .and_then(|base| base.attribute("w:val"));
        }
        chain.reverse();
        chain
    }
}

pub fn shows_part(look: Option<&Element>, name: &str, bit: u32, usual: bool) -> bool {
    let Some(look) = look else {
        return usual;
    };
    if let Some(own) = look.attribute(name) {
        return matches!(own, "1" | "true" | "on");
    }
    let bits = look.attribute("w:val");
    let bits = bits.and_then(|bits| u32::from_str_radix(bits, 16).ok());
    bits.map_or(usual, |bits| bits & bit != 0)
}

pub fn has_switch(element: Option<&Element>, name: &str) -> bool {
    element
        .and_then(|element| element.child(name))
        .is_some_and(is_on)
}
