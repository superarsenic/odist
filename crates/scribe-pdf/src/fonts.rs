use crate::panics::unless_it_panics;
use crate::surfaces::{draw_on_page, draw_unseen};
use crate::tables::Tables;
use crate::tamed::tamed;
use krilla::Data;
use krilla::geom::{Point, Transform};
use krilla::page::PageSettings;
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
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
const MISSING_GLYPH: u32 = 0;
const TRIAL_SIZE: f32 = 10.0;
const MOST_POINTS: usize = 1 << 18;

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
    directory: usize,
    font: Font,
    pub(crate) name: String,
    pub(crate) is_colored: bool,
    pub(crate) glyph_count: u16,
    pub(crate) why_drawn: Option<WhyDrawn>,
    read_as: HashMap<u32, String>,
    named: HashSet<char>,
    points: HashMap<u32, Option<usize>>,
    drawable: Vec<Option<bool>>,
    leaves_glyphs_out: bool,
}

impl Typeface {
    fn new(source: &FontData, glyphs: &[u32]) -> Option<Self> {
        let index = source.index as usize;
        let directory = FontRef::from_index(source.bytes.as_ref().as_ref(), index)?.offset;
        let directory = directory as usize;
        let source = tamed(source, directory)?;
        let bytes = source.bytes.clone();
        let read = FontRef::from_index(bytes.as_ref().as_ref(), index)?;
        let settings: Vec<(Tag, f32)> = read
            .variations()
            .zip(&*source.coordinates)
            .map(|(axis, &wanted)| (Tag::new(&axis.tag().to_be_bytes()), setting(&axis, wanted)))
            .collect();
        let data = Data::from(source.bytes.clone());
        let font = Font::new_variable(data, source.index, &settings)?;
        let glyph_count = read.metrics(&[]).glyph_count;
        let is_forbidden = is_forbidden(&read);
        let mut typeface = Self {
            directory,
            font,
            name: name_of(&read),
            is_colored: COLOR_TABLES
                .iter()
                .any(|table| read.table(u32::from_be_bytes(**table)).is_some()),
            glyph_count,
            why_drawn: is_forbidden.then_some(WhyDrawn::EmbeddingForbidden),
            read_as: HashMap::new(),
            named: HashSet::new(),
            points: HashMap::new(),
            drawable: vec![None; usize::from(glyph_count)],
            leaves_glyphs_out: false,
            source,
        };
        let known: Vec<u32> = glyphs
            .iter()
            .copied()
            .filter(|&glyph| typeface.can_draw(glyph))
            .collect();
        let can_be_embedded = !is_forbidden
            && typeface.tables().can_be_cut()
            && typeface.points_in(MISSING_GLYPH).is_some()
            && can_be_embedded(&typeface.font, &known);
        if !can_be_embedded {
            typeface.is_only_drawn();
        }
        typeface.try_out(&known);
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

    fn tables(&self) -> Tables<'_> {
        Tables::new(self.source.bytes.as_ref().as_ref(), self.directory)
    }

    fn is_only_drawn(&mut self) {
        self.why_drawn.get_or_insert(WhyDrawn::CannotBeEmbedded);
    }

    pub(crate) fn can_draw(&mut self, glyph: u32) -> bool {
        let place = glyph as usize;
        match self.drawable.get(place) {
            None => return false,
            Some(&Some(known)) => return known,
            Some(None) => {}
        }
        let can_be_drawn = self.is_small_enough(glyph) && can_be_drawn(&self.font, glyph);
        self.drawable[place] = Some(can_be_drawn);
        can_be_drawn
    }

    fn is_small_enough(&mut self, glyph: u32) -> bool {
        let layers = self.tables().layers_of(glyph);
        let mut parts = std::iter::once(glyph).chain(layers.into_iter().map(u32::from));
        let points = parts.try_fold(0, |sum, part| {
            Some(sum + 1 + self.points_in(part)?).filter(|&sum| sum <= MOST_POINTS)
        });
        points.is_some()
    }

    pub(crate) fn shows(&mut self, glyph: u32) -> bool {
        let is_shown = self.can_draw(glyph);
        self.leaves_glyphs_out |= !is_shown && glyph < u32::from(self.glyph_count);
        is_shown
    }

    #[allow(clippy::disallowed_methods)]
    pub(crate) fn draw(
        &mut self,
        surface: &mut Surface<'_>,
        start: Point,
        glyphs: &[KrillaGlyph],
        text: &str,
        size: f32,
    ) {
        let mut ids = glyphs.iter().map(|glyph| glyph.glyph_id.to_u32());
        if ids.all(|glyph| self.can_draw(glyph)) {
            let is_drawn = self.why_drawn.is_some();
            surface.draw_glyphs(start, glyphs, self.font.clone(), text, size, is_drawn);
        }
    }

    pub(crate) fn glyph_of(&mut self, character: char) -> Option<u32> {
        let glyph = u32::from(self.read()?.charmap().map(character));
        (glyph != 0 && self.can_draw(glyph)).then_some(glyph)
    }

    pub(crate) fn filler(&mut self) -> Option<u32> {
        let space = self.glyph_of(' ');
        FILLERS.iter().find_map(|&filler| {
            let other = self.glyph_of(filler)?;
            (Some(other) != space && self.is_blank(other)).then_some(other)
        })
    }

    pub(crate) fn width_of(&self, glyph: u32) -> f32 {
        let (Some(font), Ok(glyph)) = (self.read(), u16::try_from(glyph)) else {
            return 0.0;
        };
        let metrics = font.glyph_metrics(&self.source.coordinates);
        metrics.advance_width(glyph) / f32::from(metrics.units_per_em().max(1))
    }

    pub(crate) fn is_blank(&mut self, glyph: u32) -> bool {
        !self.is_colored && matches!(self.points_in(glyph), None | Some(0))
    }

    fn points_in(&mut self, glyph: u32) -> Option<usize> {
        if let Some(&known) = self.points.get(&glyph) {
            return known;
        }
        let points = unless_it_panics(|| self.count_points(glyph)).flatten();
        self.points.insert(glyph, points);
        points
    }

    fn count_points(&self, glyph: u32) -> Option<usize> {
        if !self.tables().has_outlines() {
            return Some(0);
        }
        let mut context = ScaleContext::new();
        let mut scaler = context.builder(self.read()?).build();
        let outline = scaler.scale_outline(u16::try_from(glyph).ok()?)?;
        Some(outline.points().len())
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

    fn is_mistaken_for(&self, other: &Self) -> bool {
        self.why_drawn.is_none()
            && self.font == other.font
            && self.source.bytes.as_ref().as_ref() != other.source.bytes.as_ref().as_ref()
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

fn trial_glyph(glyph: u32) -> KrillaGlyph {
    KrillaGlyph::new(GlyphId::new(glyph), 1.0, 0.0, 0.0, 0.0, 0..1, None)
}

#[allow(clippy::disallowed_methods)]
fn can_be_drawn(font: &Font, glyph: u32) -> bool {
    let units = font.units_per_em();
    let upright = Transform::from_scale(1.0, -1.0);
    let draw_as_embedded = |surface: &mut Surface<'_>| {
        surface.push_transform(&upright);
        let glyphs = [trial_glyph(glyph)];
        surface.draw_glyphs(Point::default(), &glyphs, font.clone(), " ", units, true);
        surface.pop();
    };
    let draw = |surface: &mut Surface<'_>| draw_unseen(surface, draw_as_embedded);
    let mut trial = krilla::Document::new();
    let work = || draw_on_page(&mut trial, PageSettings::default(), draw, |_| {});
    units > 0.0 && unless_it_panics(work).is_some()
}

#[allow(clippy::disallowed_methods)]
fn can_be_embedded(font: &Font, glyphs: &[u32]) -> bool {
    let glyphs: Vec<KrillaGlyph> = glyphs.iter().copied().map(trial_glyph).collect();
    let mut trial = krilla::Document::new();
    let start = Point::from_xy(0.0, TRIAL_SIZE);
    let draw = |surface: &mut Surface<'_>| {
        surface.draw_glyphs(start, &glyphs, font.clone(), " ", TRIAL_SIZE, false);
    };
    draw_on_page(&mut trial, PageSettings::default(), draw, |_| {});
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
        let Some(mut typeface) = unless_it_panics(|| Typeface::new(font, &glyphs)).flatten() else {
            self.unreadable.push(font.clone());
            return None;
        };
        if self
            .known
            .iter()
            .any(|known| known.is_mistaken_for(&typeface))
        {
            typeface.is_only_drawn();
        }
        self.known.push(typeface);
        self.known.last_mut()
    }

    pub(crate) fn drawn(&self) -> Vec<DrawnFont> {
        let mut drawn: Vec<DrawnFont> = Vec::new();
        for typeface in &self.known {
            let leaves_out = typeface.leaves_glyphs_out.then_some(WhyDrawn::Unreadable);
            for why in typeface.why_drawn.into_iter().chain(leaves_out) {
                let name = typeface.name.clone();
                let entry = DrawnFont { name, why };
                if !drawn.contains(&entry) {
                    drawn.push(entry);
                }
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
