use super::commands::EditorCommand;
use super::notice::Refusal;
use super::page::Page;
use odist_core::edit::{self, ParagraphValue};
use odist_core::style::{ParagraphLook, TENTHS_OF_A_POINT, TabStops, within_text_sizes};
use odist_core::{
    Alignment, CharacterStyleRef, ColorChoice, Id, Look, Marks, NamedColor, Node, OBJECT_CHARACTER,
    Selection, StyleRef, attribute,
};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Formatting {
    pub look: Look,
    pub font: Option<Arc<str>>,
    pub font_of_style: Arc<str>,
    pub size: Option<f64>,
    pub color: Shared<ColorChoice>,
    pub highlight: Shared<ColorChoice>,
    pub character: Shared<CharacterStyleRef>,
    pub style: StyleRef,
    pub alignment: Alignment,
    pub keeps_with_next: bool,
    pub columns: Option<u8>,
    pub has_own_marks: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shared<T> {
    #[default]
    None,
    Mixed,
    Every(T),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormattingPlace {
    document: Id,
    revision: u64,
    styles: u64,
    selection: Selection,
    typing: Option<Marks>,
}

struct Common<T>(Option<Option<T>>);

impl<T: PartialEq> Common<T> {
    const NOTHING_SEEN: Self = Self(None);

    fn is_mixed(&self) -> bool {
        matches!(self.0, Some(None))
    }

    fn see(&mut self, value: impl FnOnce() -> T) {
        if self.is_mixed() {
            return;
        }
        let value = value();
        self.0 = match self.0.take() {
            Some(Some(former)) if former != value => Some(None),
            _ => Some(Some(value)),
        };
    }

    fn found(self) -> Option<T> {
        self.0.flatten()
    }
}

impl<T: PartialEq> Common<Option<T>> {
    fn shared(self) -> Shared<T> {
        match self.0 {
            Some(None) => Shared::Mixed,
            Some(Some(Some(value))) => Shared::Every(value),
            None | Some(Some(None)) => Shared::None,
        }
    }
}

impl Formatting {
    pub fn is_on(&self, command: EditorCommand) -> bool {
        let is_color = |shown, color: Option<NamedColor>| {
            shown == color.map_or(Shared::None, |name| Shared::Every(ColorChoice::Named(name)))
        };
        match command {
            EditorCommand::Toggle(look) => self.look.contains(look),
            EditorCommand::Color(color) => is_color(self.color, color),
            EditorCommand::Highlight(color) => is_color(self.highlight, color),
            EditorCommand::Align(alignment) => self.alignment == alignment,
            EditorCommand::KeepWithNext => self.keeps_with_next,
            EditorCommand::Columns(columns) => self.columns == columns,
            EditorCommand::ApplyStyle(style) => self.style == style,
            EditorCommand::CharacterStyle(Some(style)) => self.character == Shared::Every(style),
            _ => false,
        }
    }
}

impl Page {
    pub fn formatting_place(&self) -> FormattingPlace {
        FormattingPlace {
            document: self.document().id(),
            revision: self.revision(),
            styles: self.styles().generation(),
            selection: self.selection(),
            typing: self.selection().is_empty().then(|| self.typing_marks()),
        }
    }

    pub fn formatting(&self) -> Formatting {
        let Some(node) = self.document().node(self.selection().caret.node) else {
            return Formatting::default();
        };
        let paragraph = self.styles().paragraph_of(node);
        let mut font = Common::NOTHING_SEEN;
        let mut size = Common::NOTHING_SEEN;
        let mut color = Common::NOTHING_SEEN;
        let mut highlight = Common::NOTHING_SEEN;
        let mut has_own_marks = false;
        self.each_marks(|node, marks| {
            font.see(|| self.font_of(node, marks));
            size.see(|| self.size_of(node, marks));
            color.see(|| marks.color);
            highlight.see(|| marks.highlight);
            has_own_marks |=
                marks.look_only() != Marks::default().with_content_of(marks).look_only();
        });
        Formatting {
            look: self.look(),
            font: font.found(),
            font_of_style: self
                .styles()
                .styled_font(self.document(), node, &self.typing_marks()),
            size: size.found(),
            color: color.shared(),
            highlight: highlight.shared(),
            character: self.character_style(),
            style: self.styles().displayed(node.style),
            alignment: paragraph.alignment,
            keeps_with_next: paragraph.keep_with_next,
            columns: node.columns(),
            has_own_marks,
        }
    }

    pub fn character_style(&self) -> Shared<CharacterStyleRef> {
        let is_known = |style: &CharacterStyleRef| self.styles().character(*style).is_some();
        let mut shown = Common::NOTHING_SEEN;
        self.each_marks(|_, marks| shown.see(|| marks.style.filter(is_known)));
        shown.shared()
    }

    pub fn set_character_style(&mut self, style: Option<CharacterStyleRef>) -> Result<(), Refusal> {
        self.change_formatting(&|_, marks| Marks {
            style,
            ..marks.clone()
        })
    }

    pub fn is_on(&self, command: EditorCommand) -> bool {
        self.formatting().is_on(command)
    }

    fn each_marks(&self, mut see: impl FnMut(&Node, &Marks)) {
        let (document, selection) = (self.document(), self.selection());
        let mut has_text = false;
        for span in document.selected_spans(selection) {
            let Some(node) = document.node(span.node) else {
                continue;
            };
            let Some(text) = node.text().filter(|_| !selection.is_empty()) else {
                continue;
            };
            for run in text.runs_between(span.from, span.to) {
                has_text = true;
                see(node, &run.marks);
            }
        }
        if let Some(node) = document.node(selection.caret.node).filter(|_| !has_text) {
            see(node, &self.typing_marks());
        }
    }

    fn font_of(&self, node: &Node, marks: &Marks) -> Arc<str> {
        let own = marks.font.clone();
        own.unwrap_or_else(|| self.styles().styled_font(self.document(), node, marks))
    }

    fn size_of(&self, node: &Node, marks: &Marks) -> f64 {
        marks.size_tenths.map_or_else(
            || self.styles().styled_text_size(self.document(), node, marks),
            |tenths| f64::from(tenths) / TENTHS_OF_A_POINT,
        )
    }

    pub fn displayed_style(&self) -> StyleRef {
        let node = self.document().node(self.selection().caret.node);
        node.map(|node| self.styles().displayed(node.style))
            .unwrap_or_default()
    }

    pub fn sample_of(&self, style: StyleRef) -> Option<String> {
        const LONGEST_SAMPLE: usize = 200;
        let mut texts = self
            .document()
            .paragraphs()
            .filter(|node| self.styles().displayed(node.style) == style)
            .filter_map(|node| node.text());
        texts.find_map(|text| {
            let letters = text.as_str().chars();
            let letters = letters.filter(|letter| *letter != OBJECT_CHARACTER);
            let sample: String = letters.take(LONGEST_SAMPLE).collect();
            let sample = sample.trim();
            (!sample.is_empty()).then(|| sample.to_owned())
        })
    }

    pub fn paragraph_look(&self) -> Option<ParagraphLook> {
        let node = self.document().node(self.selection().caret.node)?;
        Some(self.styles().paragraph_of(node).into_owned())
    }

    pub fn has_own_paragraph_values(&self) -> bool {
        let node = self.document().node(self.selection().caret.node);
        node.is_some_and(|node| {
            let mut names = attribute::PARAGRAPH_FORMAT.iter();
            names.any(|name| node.attributes.get(name).is_some())
        })
    }

    pub fn selected_look(&self) -> Option<ParagraphLook> {
        edit::selected_look(self.document(), self.selection(), self.styles())
    }

    pub fn adopt_style(&mut self, style: StyleRef) -> Result<(), Refusal> {
        let look = self.styles().paragraph(style);
        let edit = edit::adopt_style(self.document(), self.selection(), style, look);
        self.commit(edit)
    }

    pub fn set_paragraph_value(&mut self, value: ParagraphValue) -> Result<(), Refusal> {
        let edit =
            edit::set_paragraph_value(self.document(), self.selection(), value, self.styles());
        self.commit(edit)
    }

    pub fn set_tab_stops(&mut self, stops: &TabStops) -> Result<(), Refusal> {
        let change = |_: &TabStops| stops.clone();
        let (document, selection) = (self.document(), self.selection());
        let edit = edit::change_tab_stops(document, selection, self.styles(), &change);
        self.commit(edit)
    }

    pub fn fonts_in_chapter(&self) -> Vec<Arc<str>> {
        let mut fonts: Vec<Arc<str>> = Vec::new();
        for text in self.document().paragraphs().filter_map(|node| node.text()) {
            for font in text.runs().iter().filter_map(|run| run.marks.font.as_ref()) {
                if !fonts.contains(font) {
                    fonts.push(Arc::clone(font));
                }
            }
        }
        fonts
    }

    pub fn set_font(&mut self, family: &str) -> Result<(), Refusal> {
        let family = family.trim();
        if family.is_empty() {
            return Ok(());
        }
        let wanted: Arc<str> = family.into();
        let (document, styles) = (self.document().clone(), self.shared_styles());
        self.change_formatting(&|node, marks| Marks {
            font: (styles.styled_font(&document, node, marks) != wanted)
                .then(|| Arc::clone(&wanted)),
            ..marks.clone()
        })
    }

    pub fn set_text_size(&mut self, points: f64) -> Result<(), Refusal> {
        self.change_text_size(|_| points)
    }

    pub(super) fn change_text_size(&mut self, wanted: impl Fn(f64) -> f64) -> Result<(), Refusal> {
        let (document, styles) = (self.document().clone(), self.shared_styles());
        self.change_formatting(&|node, marks| {
            let styled = styles.styled_text_size(&document, node, marks);
            let own = marks.size_tenths;
            let size = own.map_or(styled, |tenths| f64::from(tenths) / TENTHS_OF_A_POINT);
            let tenths = |points: f64| (points * TENTHS_OF_A_POINT).round() as u16;
            let wanted = tenths(within_text_sizes(wanted(size)));
            Marks {
                size_tenths: (wanted != tenths(styled)).then_some(wanted),
                ..marks.clone()
            }
        })
    }

    pub fn set_color(&mut self, color: Option<ColorChoice>) -> Result<(), Refusal> {
        self.change_formatting(&|_, marks| Marks {
            color,
            ..marks.clone()
        })
    }

    pub fn set_highlight(&mut self, highlight: Option<ColorChoice>) -> Result<(), Refusal> {
        self.change_formatting(&|_, marks| Marks {
            highlight,
            ..marks.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_common_until_another_one_is_seen() {
        let common = |values: &[u8]| {
            let mut common = Common::NOTHING_SEEN;
            for value in values {
                common.see(|| *value);
            }
            common.found()
        };
        assert_eq!(common(&[]), None);
        assert_eq!(common(&[3, 3]), Some(3));
        assert_eq!(common(&[3, 4]), None);
        assert_eq!(common(&[3, 4, 4]), None);
    }
}
