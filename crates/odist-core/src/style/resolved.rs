use super::boxes::readable;
use super::character::TENTHS_OF_A_POINT;
use super::family::{StyleFamily, StyleKind};
use super::{
    BlockStyles, BoxEdge, BoxLook, BoxStyleRef, BoxStyles, CharacterLook, CharacterStyles,
    ParagraphLook, ParagraphStyles, TableStyle, TableStyles,
};
use crate::{
    CharacterStyleRef, ColorChoice, Document, Id, Marks, NamedColor, Node, StyleRef, attribute,
};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Styles {
    pub paragraphs: ParagraphStyles,
    pub characters: CharacterStyles,
    pub boxes: BoxStyles,
    pub tables: TableStyles,
    pub blocks: BlockStyles,
}

impl Styles {
    pub fn revert_built_ins(&mut self) {
        self.paragraphs.revert_built_ins();
        self.characters.revert_built_ins();
        self.boxes.revert_built_ins();
    }
}

#[derive(Clone, Debug)]
pub struct StyleSheet {
    styles: Styles,
    resolved: Arc<ResolvedStyles>,
}

impl PartialEq for StyleSheet {
    fn eq(&self, other: &Self) -> bool {
        self.styles == other.styles
    }
}

impl Default for StyleSheet {
    fn default() -> Self {
        Self::new(Styles::default())
    }
}

impl StyleSheet {
    pub fn new(styles: Styles) -> Self {
        let resolved = Arc::new(ResolvedStyles::of(&styles, next_generation()));
        Self { styles, resolved }
    }

    pub fn styles(&self) -> &Styles {
        &self.styles
    }

    pub fn resolved(&self) -> &Arc<ResolvedStyles> {
        &self.resolved
    }

    pub fn change<T>(&mut self, change: impl FnOnce(&mut Styles) -> T) -> T {
        let result = change(&mut self.styles);
        let resolved = ResolvedStyles::of(&self.styles, self.resolved.generation);
        if resolved != *self.resolved {
            self.resolved = Arc::new(ResolvedStyles {
                generation: next_generation(),
                ..resolved
            });
        }
        result
    }
}

fn next_generation() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

#[derive(Clone, Debug, PartialEq)]
struct ResolvedParagraph {
    look: ParagraphLook,
    base: StyleRef,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedBox {
    pub look: BoxLook,
    pub label: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedStyles {
    generation: u64,
    body: ParagraphLook,
    paragraphs: HashMap<StyleRef, ResolvedParagraph>,
    characters: HashMap<CharacterStyleRef, CharacterLook>,
    note: ResolvedBox,
    boxes: HashMap<BoxStyleRef, ResolvedBox>,
    tables: TableStyles,
}

impl ResolvedStyles {
    fn of(styles: &Styles, generation: u64) -> Self {
        let paragraphs = &styles.paragraphs;
        let base_of = |key| paragraphs.built_in_base(key).unwrap_or_default();
        let boxes = resolved_by_key(&styles.boxes, |key, look: BoxLook| {
            let name = || styles.boxes.name(key).map(Arc::from);
            ResolvedBox {
                label: if look.labelled {
                    look.label.clone().or_else(name)
                } else {
                    None
                },
                look,
            }
        });
        Self {
            generation,
            body: paragraphs.look(StyleRef::Body).unwrap_or_default(),
            paragraphs: resolved_by_key(paragraphs, |key, look| ResolvedParagraph {
                look,
                base: base_of(key),
            }),
            characters: resolved_by_key(&styles.characters, |_, look| look),
            note: boxes
                .get(&BoxStyleRef::Note)
                .cloned()
                .unwrap_or_else(|| unknown_box("note")),
            boxes,
            tables: styles.tables.clone(),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn paragraph(&self, style: StyleRef) -> &ParagraphLook {
        self.paragraphs
            .get(&style)
            .map_or(&self.body, |style| &style.look)
    }

    pub fn paragraph_of(&self, node: &Node) -> Cow<'_, ParagraphLook> {
        let styled = self.paragraph(node.style);
        if node.attributes.is_empty() {
            return Cow::Borrowed(styled);
        }
        let own = node.own_paragraph_changes();
        if own.is_empty() {
            Cow::Borrowed(styled)
        } else {
            Cow::Owned(own.applied_to(styled.clone()))
        }
    }

    pub fn displayed(&self, style: StyleRef) -> StyleRef {
        if self.paragraphs.contains_key(&style) {
            style
        } else {
            StyleRef::Body
        }
    }

    pub fn built_in_base(&self, style: StyleRef) -> StyleRef {
        self.paragraphs
            .get(&style)
            .map_or(StyleRef::Body, |style| style.base)
    }

    pub fn is_followed_by_body(&self, style: StyleRef) -> bool {
        let base = self.built_in_base(style);
        !matches!(
            base,
            StyleRef::Body | StyleRef::Quote | StyleRef::Footnote | StyleRef::Contents(_)
        )
    }

    pub fn is_heading(&self, style: StyleRef) -> bool {
        self.is_followed_by_body(style) && self.built_in_base(style) != StyleRef::Caption
    }

    pub fn character(&self, style: CharacterStyleRef) -> Option<&CharacterLook> {
        self.characters.get(&style)
    }

    pub fn shown<'a>(&self, own: &'a Marks) -> Cow<'a, Marks> {
        match own.style.and_then(|style| self.character(style)) {
            Some(styled) => Cow::Owned(styled.under(own)),
            None => Cow::Borrowed(own),
        }
    }

    pub fn has_box(&self, style: BoxStyleRef) -> bool {
        self.boxes.contains_key(&style)
    }

    pub fn callout(&self, callout: &Node) -> ResolvedBox {
        let named = |name| callout.attributes.get(name).and_then(Value::as_str);
        let title = named(attribute::CALLOUT_TITLE);
        let own_label = title.filter(|title| !title.is_empty()).map(Arc::from);
        if callout.is_field() {
            return ResolvedBox {
                look: BoxLook::bare(),
                label: own_label,
            };
        }
        let kind = named(attribute::CALLOUT_KIND).filter(|kind| !kind.is_empty());
        let styled = match kind.map(|kind| (kind, BoxStyleRef::from_name(kind))) {
            Some((kind, None)) => unknown_box(kind),
            Some((_, Some(key))) => self.boxes.get(&key).unwrap_or(&self.note).clone(),
            None => self.note.clone(),
        };
        let own = named(attribute::CALLOUT_COLOR).and_then(ColorChoice::from_text);
        ResolvedBox {
            look: styled.look.colored(own),
            label: own_label.or(styled.label.filter(|_| !callout.is_unknown())),
        }
    }

    pub fn box_text_at(&self, document: &Document, block: Id) -> Marks {
        let around: Vec<_> = document
            .ancestors(block)
            .filter(|node| node.is_framed())
            .collect();
        around
            .iter()
            .rev()
            .fold(Marks::default(), |outer, callout| {
                self.callout(callout).look.text_within(outer)
            })
    }

    pub fn styled_font(&self, document: &Document, node: &Node, own: &Marks) -> Arc<str> {
        let of_character_style = own
            .style
            .and_then(|style| self.character(style))
            .and_then(|look| look.font.clone());
        of_character_style
            .or_else(|| self.box_text_at(document, node.id).font)
            .unwrap_or_else(|| Arc::clone(&self.paragraph(node.style).font_family))
    }

    pub fn styled_text_size(&self, document: &Document, node: &Node, own: &Marks) -> f64 {
        let points = |tenths: u16| f64::from(tenths) / TENTHS_OF_A_POINT;
        let of_character_style = own
            .style
            .and_then(|style| self.character(style))
            .and_then(|look| look.size_tenths);
        if let Some(tenths) = of_character_style {
            return points(tenths);
        }
        let size = self.paragraph(node.style).font_size;
        match self.box_text_at(document, node.id).size_tenths {
            Some(tenths) => size * points(tenths) / self.body.font_size,
            None => size,
        }
    }

    pub fn tables(&self) -> &TableStyles {
        &self.tables
    }

    pub fn table(&self, key: &str) -> &Arc<TableStyle> {
        self.tables.style(key)
    }
}

fn resolved_by_key<K: StyleKind, T>(
    styles: &StyleFamily<K>,
    ready: impl Fn(K::Key, K::Look) -> T,
) -> HashMap<K::Key, T>
where
    K::Key: Hash,
{
    styles
        .keys()
        .filter_map(|key| Some((key, ready(key, styles.look(key)?))))
        .collect()
}

fn unknown_box(name: &str) -> ResolvedBox {
    ResolvedBox {
        look: BoxLook::of(NamedColor::Purple, BoxEdge::Start, true),
        label: Some(readable(name).into()),
    }
}
