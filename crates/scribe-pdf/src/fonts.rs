use crate::panics::unless_it_panics;
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use krilla::{Data, geom::Point};
use scribe_scene::FontData;
use std::collections::{HashMap, HashSet};
use swash::scale::ScaleContext;
use swash::{FontRef, StringId, Variation};

const FORBIDDEN: u16 = 0x0002;
const PERMISSIONS: u16 = 0x000F;
const NO_PARTS: u16 = 0x0100;
const ONLY_BITMAPS: u16 = 0x0200;
const PLACE_OF_PERMISSIONS: usize = 8;
const COLOR_TABLES: [&[u8; 4]; 4] = [b"CBDT", b"sbix", b"COLR", b"SVG "];
const HALVINGS: u32 = 40;
const TRIAL_SIZE: f32 = 10.0;

const FILLERS: [char; 5] = ['\u{200B}', '\u{2009}', '\u{200A}', '\u{2002}', '\u{2003}'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyDrawn {
    EmbeddingForbidden,
    CannotBeEmbedded,
    Unreadable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnFont {
    pub name: String,
    pub why: WhyDrawn,
}

pub(crate) struct Typeface {
    source: FontData,
    pub(crate) font: Font,
    pub(crate) name: String,
    pub(crate) is_colored: bool,
    pub(crate) glyph_count: u16,
    pub(crate) why_drawn: Option<WhyDrawn>,
    read_as: HashMap<u32, String>,
    named: HashSet<char>,
    blank: HashMap<u32, bool>,
}

impl Typeface {
    fn new(source: &FontData, glyphs: &[u32]) -> Option<Self> {
        let bytes = source.bytes.as_ref().as_ref();
        let read = FontRef::from_index(bytes, source.index as usize)?;
        let settings: Vec<(Tag, f32)> = read
            .variations()
            .zip(&*source.coordinates)
            .map(|(axis, &wanted)| (Tag::new(&axis.tag().to_be_bytes()), setting(&axis, wanted)))
            .collect();
        let data = Data::from(source.bytes.clone());
        let font = Font::new_variable(data, source.index, &settings)?;
        let glyph_count = read.metrics(&[]).glyph_count;
        let known = glyphs
            .iter()
            .filter(|&&glyph| glyph < u32::from(glyph_count));
        let why_drawn = if is_forbidden(&read) {
            Some(WhyDrawn::EmbeddingForbidden)
        } else if !can_be_embedded(&font, known) {
            Some(WhyDrawn::CannotBeEmbedded)
        } else {
            None
        };
        let mut typeface = Self {
            source: source.clone(),
            font,
            name: name_of(&read),
            is_colored: COLOR_TABLES
                .iter()
                .any(|table| read.table(u32::from_be_bytes(**table)).is_some()),
            glyph_count,
            why_drawn,
            read_as: HashMap::new(),
            named: HashSet::new(),
            blank: HashMap::new(),
        };
        typeface.try_out(glyphs);
        Some(typeface)
    }

    fn try_out(&mut self, glyphs: &[u32]) {
        self.filler();
        for &glyph in glyphs {
            self.width_of(glyph);
            self.is_blank(glyph);
        }
    }

    fn read(&self) -> Option<FontRef<'_>> {
        let bytes = self.source.bytes.as_ref().as_ref();
        FontRef::from_index(bytes, self.source.index as usize)
    }

    pub(crate) fn glyph_of(&self, character: char) -> Option<u32> {
        let glyph = self.read()?.charmap().map(character);
        (glyph != 0 && glyph < self.glyph_count).then_some(u32::from(glyph))
    }

    pub(crate) fn filler(&mut self) -> Option<u32> {
        let space = self.glyph_of(' ');
        let others = FILLERS.iter().filter_map(|&filler| self.glyph_of(filler));
        let others: Vec<u32> = others.filter(|&other| Some(other) != space).collect();
        others.into_iter().find(|&other| self.is_blank(other))
    }

    pub(crate) fn width_of(&self, glyph: u32) -> f32 {
        let (Some(font), Ok(glyph)) = (self.read(), u16::try_from(glyph)) else {
            return 0.0;
        };
        let metrics = font.glyph_metrics(&self.source.coordinates);
        metrics.advance_width(glyph) / f32::from(metrics.units_per_em().max(1))
    }

    pub(crate) fn is_blank(&mut self, glyph: u32) -> bool {
        if let Some(&known) = self.blank.get(&glyph) {
            return known;
        }
        let is_blank = !self.is_colored && !self.has_outline(glyph);
        self.blank.insert(glyph, is_blank);
        is_blank
    }

    fn has_outline(&self, glyph: u32) -> bool {
        let (Some(font), Ok(glyph)) = (self.read(), u16::try_from(glyph)) else {
            return false;
        };
        let mut context = ScaleContext::new();
        let mut scaler = context.builder(font).build();
        let outline = scaler.scale_outline(glyph);
        outline.is_some_and(|outline| !outline.points().is_empty())
    }

    pub(crate) fn reads(&mut self, glyph: u32, text: &str) -> bool {
        match self.read_as.get(&glyph) {
            Some(known) => known == text,
            None => {
                self.read_as.insert(glyph, text.to_owned());
                true
            }
        }
    }

    pub(crate) fn unnamed_glyph_of(&mut self, character: char) -> Option<u32> {
        if !self.named.insert(character) {
            return None;
        }
        let glyph = self.glyph_of(character)?;
        let is_unnamed = !self.read_as.contains_key(&glyph);
        is_unnamed.then_some(glyph)
    }

    fn has_source(&self, font: &FontData) -> bool {
        self.source.key == font.key
            && self.source.index == font.index
            && self.source.coordinates == font.coordinates
    }
}

fn setting(axis: &Variation<'_>, wanted: i16) -> f32 {
    let (mut low, mut high) = (axis.min_value(), axis.max_value());
    if axis.normalize(axis.default_value()) == wanted {
        return axis.default_value();
    }
    for _ in 0..HALVINGS {
        let middle = low + (high - low) / 2.0;
        if axis.normalize(middle) < wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

fn is_forbidden(font: &FontRef<'_>) -> bool {
    let permissions = font
        .table(u32::from_be_bytes(*b"OS/2"))
        .and_then(|table| table.get(PLACE_OF_PERMISSIONS..PLACE_OF_PERMISSIONS + 2))
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0, u16::from_be_bytes);
    permissions & PERMISSIONS == FORBIDDEN || permissions & (NO_PARTS | ONLY_BITMAPS) != 0
}

fn can_be_embedded<'a>(font: &Font, glyphs: impl Iterator<Item = &'a u32>) -> bool {
    let glyphs: Vec<KrillaGlyph> = glyphs
        .map(|&glyph| KrillaGlyph::new(GlyphId::new(glyph), 1.0, 0.0, 0.0, 0.0, 0..1, None))
        .collect();
    let mut trial = krilla::Document::new();
    let mut page = trial.start_page();
    let mut surface = page.surface();
    let start = Point::from_xy(0.0, TRIAL_SIZE);
    surface.draw_glyphs(start, &glyphs, font.clone(), " ", TRIAL_SIZE, false);
    surface.finish();
    page.finish();
    trial.finish().is_ok()
}

fn name_of(font: &FontRef<'_>) -> String {
    let names = font.localized_strings();
    [StringId::Full, StringId::Family, StringId::PostScript]
        .into_iter()
        .filter_map(|id| names.find_by_id(id, Some("en")))
        .map(|name| name.chars().collect::<String>())
        .find(|name| !name.is_empty())
        .unwrap_or_default()
}

#[derive(Default)]
pub(crate) struct Typefaces {
    known: Vec<Typeface>,
    unreadable: Vec<FontData>,
}

impl Typefaces {
    pub(crate) fn get(
        &mut self,
        font: &FontData,
        glyphs: impl Iterator<Item = u32>,
    ) -> Option<&mut Typeface> {
        let known = self.known.iter().position(|known| known.has_source(font));
        if let Some(index) = known {
            return self.known.get_mut(index);
        }
        if self.unreadable.contains(font) {
            return None;
        }
        let glyphs: Vec<u32> = glyphs.collect();
        let Some(typeface) = unless_it_panics(|| Typeface::new(font, &glyphs)).flatten() else {
            self.unreadable.push(font.clone());
            return None;
        };
        self.known.push(typeface);
        self.known.last_mut()
    }

    pub(crate) fn drawn(&self) -> Vec<DrawnFont> {
        let mut drawn: Vec<DrawnFont> = Vec::new();
        for typeface in &self.known {
            let Some(why) = typeface.why_drawn else {
                continue;
            };
            let name = typeface.name.clone();
            let entry = DrawnFont { name, why };
            if !drawn.contains(&entry) {
                drawn.push(entry);
            }
        }
        if !self.unreadable.is_empty() {
            drawn.push(DrawnFont {
                name: String::new(),
                why: WhyDrawn::Unreadable,
            });
        }
        drawn
    }

    pub(crate) fn name_of(&self, font: &Font) -> String {
        let known = self.known.iter().find(|known| known.font == *font);
        known.map_or_else(String::new, |known| known.name.clone())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::setting;
    use swash::FontRef;

    #[test]
    fn a_setting_is_found_for_every_coordinate_of_an_axis() {
        let file = include_bytes!("../../scribe-text/fonts/JetBrainsMono.ttf");
        let font = FontRef::from_index(file, 0).unwrap();
        let axis = font.variations().next().unwrap();
        assert_eq!(setting(&axis, 0), axis.default_value());
        for wanted in [
            400.0,
            500.0,
            612.5,
            700.0,
            axis.min_value(),
            axis.max_value(),
        ] {
            let coordinate = axis.normalize(wanted);
            let found = setting(&axis, coordinate);
            assert_eq!(axis.normalize(found), coordinate);
            assert!((found - wanted).abs() < 0.2, "{found} {wanted}");
        }
        assert!(setting(&axis, i16::MAX) <= axis.max_value());
        assert!(setting(&axis, i16::MIN) >= axis.min_value());
    }
}
