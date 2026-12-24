use scribe_core::{CharacterStyleRef, Look, MAX_HEADING_LEVEL, StyleRef};
use scribe_text::{BUNDLED_FIXED_WIDTH, BUNDLED_SERIF, LineSpacing, TextAlignment};
use std::collections::HashMap;
use std::sync::Arc;

const BODY_SIZE: f32 = 18.0;
const QUOTE_INDENT: f32 = 2.0 * BODY_SIZE;

#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphLook {
    pub family: Arc<str>,
    pub size: f32,
    pub look: Look,
    pub letter_spacing: f32,
    pub alignment: TextAlignment,
    pub line_spacing: LineSpacing,
    pub space_before: f32,
    pub space_after: f32,
    pub indent_start: f32,
    pub indent_end: f32,
    pub first_line_indent: f32,
}

impl Default for ParagraphLook {
    fn default() -> Self {
        Self {
            family: BUNDLED_SERIF.into(),
            size: BODY_SIZE,
            look: Look::default(),
            letter_spacing: 0.0,
            alignment: TextAlignment::Start,
            line_spacing: LineSpacing::default(),
            space_before: 0.0,
            space_after: 0.0,
            indent_start: 0.0,
            indent_end: 0.0,
            first_line_indent: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterLook {
    pub look: Look,
    pub family: Option<Arc<str>>,
    pub size: Option<f32>,
    pub letter_spacing: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks {
    pub body: ParagraphLook,
    pub paragraphs: HashMap<StyleRef, ParagraphLook>,
    pub characters: HashMap<CharacterStyleRef, CharacterLook>,
}

impl Looks {
    pub fn fixed() -> Self {
        let headings = [
            (32.0, 28.0, 12.0),
            (26.0, 24.0, 10.0),
            (22.0, 20.0, 8.0),
            (20.0, 16.0, 8.0),
            (18.0, 14.0, 6.0),
            (16.0, 14.0, 6.0),
        ];
        let quote = ParagraphLook {
            look: Look::ITALIC,
            indent_start: QUOTE_INDENT,
            indent_end: QUOTE_INDENT,
            ..shaped(BODY_SIZE, false, 6.0, 6.0)
        };
        let paragraphs = (1..=MAX_HEADING_LEVEL)
            .map(StyleRef::Heading)
            .zip(headings.map(|(size, before, after)| shaped(size, true, before, after)))
            .chain([
                (StyleRef::Title, shaped(40.0, true, 8.0, 6.0)),
                (StyleRef::Subtitle, shaped(22.0, false, 0.0, 22.0)),
                (StyleRef::Caption, shaped(15.0, true, 12.0, 6.0)),
                (StyleRef::Quote, quote),
                (StyleRef::Footnote, shaped(15.0, false, 0.0, 3.0)),
            ])
            .collect();
        let of_look = |look| CharacterLook {
            look,
            ..CharacterLook::default()
        };
        let code = CharacterLook {
            family: Some(BUNDLED_FIXED_WIDTH.into()),
            ..CharacterLook::default()
        };
        let characters = [
            (CharacterStyleRef::Emphasis, of_look(Look::ITALIC)),
            (CharacterStyleRef::Strong, of_look(Look::BOLD)),
            (CharacterStyleRef::Code, code),
        ];
        Self {
            body: ParagraphLook::default(),
            paragraphs,
            characters: characters.into(),
        }
    }

    pub fn paragraph(&self, style: StyleRef) -> &ParagraphLook {
        self.paragraphs.get(&style).unwrap_or(&self.body)
    }

    pub fn character(&self, style: Option<CharacterStyleRef>) -> Option<&CharacterLook> {
        self.characters.get(&style?)
    }
}

fn shaped(size: f32, bold: bool, space_before: f32, space_after: f32) -> ParagraphLook {
    ParagraphLook {
        size,
        look: if bold { Look::BOLD } else { Look::default() },
        space_before,
        space_after,
        ..ParagraphLook::default()
    }
}
