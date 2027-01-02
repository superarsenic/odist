use crate::fallback::{BUNDLED_FAMILIES, Fallbacks};
use crate::fonts::{BUNDLED_EMOJI, Fonts};
use odist_scene::FontData;
use parley::setting::Tag;
use parley::{
    FontFamily, FontFamilyName, FontFeature, FontFeatures, FontStyle, FontWeight, GenericFamily,
    Layout, LayoutContext, Run, TextStyle, WhiteSpaceCollapse,
};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

const PROBE_SIZE: f32 = 1000.0;
const PROBE_TEXT: &str = " ";
pub(crate) const MISSING_GLYPH: u32 = 0;
const SMALL_CAPS: [FontFeature; 1] = [FontFeature::new(Tag::new(b"smcp"), 1)];
const FINGERPRINTED_BYTES: usize = 4096;
const HASH_START: u64 = 0xCBF2_9CE4_8422_2325;
const HASH_FACTOR: u64 = 0x0000_0100_0000_01B3;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FaceRequest {
    pub(crate) family: Arc<str>,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) emoji: bool,
    pub(crate) fallback: Option<Arc<str>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShapingChoice {
    pub(crate) size: f32,
    pub(crate) letter_spacing: f32,
    pub(crate) small_caps: bool,
    pub(crate) keeps_spaces: bool,
}

impl ShapingChoice {
    fn plain(size: f32) -> Self {
        Self {
            size,
            letter_spacing: 0.0,
            small_caps: false,
            keeps_spaces: false,
        }
    }
}

impl FaceRequest {
    pub(crate) fn text_style(&self, choice: ShapingChoice) -> TextStyle<'_, 'static, ()> {
        TextStyle {
            font_family: FontFamily::List(Cow::Owned(self.families())),
            font_size: choice.size,
            font_weight: if self.bold {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            },
            font_style: if self.italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            },
            font_features: if choice.small_caps {
                FontFeatures::from(&SMALL_CAPS)
            } else {
                FontFeatures::empty()
            },
            letter_spacing: choice.letter_spacing,
            overflow_wrap: parley::OverflowWrap::Anywhere,
            white_space_collapse: if choice.keeps_spaces {
                WhiteSpaceCollapse::BreakSpaces
            } else {
                WhiteSpaceCollapse::Preserve
            },
            ..TextStyle::default()
        }
    }

    fn families(&self) -> Vec<FontFamilyName<'_>> {
        let emoji = [
            FontFamilyName::named(BUNDLED_EMOJI),
            FontFamilyName::Generic(GenericFamily::Emoji),
        ];
        let fallback = self.fallback.as_deref().map(FontFamilyName::named);
        let wanted = GenericFamily::parse(&self.family).map_or_else(
            || FontFamilyName::named(&self.family),
            FontFamilyName::Generic,
        );
        emoji
            .into_iter()
            .filter(|_| self.emoji)
            .chain(fallback)
            .chain([wanted])
            .chain(BUNDLED_FAMILIES.map(FontFamilyName::named))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FaceMetrics {
    pub(crate) key: u64,
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    pub(crate) underline_offset: f32,
    pub(crate) underline_thickness: f32,
    pub(crate) strike_offset: f32,
    pub(crate) strike_thickness: f32,
}

impl FaceMetrics {
    const UNAVAILABLE: Self = Self {
        key: 0,
        ascent: 0.8,
        descent: 0.2,
        underline_offset: 0.1,
        underline_thickness: 0.05,
        strike_offset: -0.28,
        strike_thickness: 0.05,
    };
}

#[derive(Clone)]
struct KnownFont {
    blob: u64,
    font: FontData,
}

#[derive(Clone)]
pub(crate) struct Faces {
    pub(crate) fonts: Fonts,
    pub(crate) shaping: LayoutContext<()>,
    metrics: HashMap<FaceRequest, FaceMetrics>,
    spaces: HashMap<FaceRequest, u32>,
    small_caps: HashMap<(FaceRequest, char), bool>,
    known: Vec<KnownFont>,
    pub(crate) fallbacks: Fallbacks,
}

impl Faces {
    pub(crate) fn new(fonts: Fonts) -> Self {
        Self {
            fallbacks: Fallbacks::new(&fonts),
            fonts,
            shaping: LayoutContext::new(),
            metrics: HashMap::new(),
            spaces: HashMap::new(),
            small_caps: HashMap::new(),
            known: Vec::new(),
        }
    }

    pub(crate) fn metrics(&mut self, request: &FaceRequest) -> FaceMetrics {
        let own = FaceRequest {
            fallback: None,
            ..request.clone()
        };
        if let Some(metrics) = self.metrics.get(&own) {
            return *metrics;
        }
        let layout = self.probe(&own, ShapingChoice::plain(PROBE_SIZE), PROBE_TEXT);
        let metrics = first_run(&layout).map_or(FaceMetrics::UNAVAILABLE, |run| {
            measured(&run, self.font_data(&run).key)
        });
        self.metrics.insert(own, metrics);
        metrics
    }

    pub(crate) fn draws_small_capital(&mut self, request: &FaceRequest, letter: char) -> bool {
        let key = (request.clone(), letter);
        if let Some(&known) = self.small_caps.get(&key) {
            return known;
        }
        let text = letter.to_string();
        let plain = ShapingChoice::plain(PROBE_SIZE);
        let small = ShapingChoice {
            small_caps: true,
            ..plain
        };
        let ordinary = glyph_ids(&self.probe(request, plain, &text));
        let changed = glyph_ids(&self.probe(request, small, &text)) != ordinary;
        self.small_caps.insert(key, changed);
        changed
    }

    pub(crate) fn space_glyph(&mut self, request: &FaceRequest) -> u32 {
        if let Some(&known) = self.spaces.get(request) {
            return known;
        }
        let shaped = self.probe(request, ShapingChoice::plain(PROBE_SIZE), " ");
        let glyph = glyph_ids(&shaped).first().copied().unwrap_or(MISSING_GLYPH);
        self.spaces.insert(request.clone(), glyph);
        glyph
    }

    pub(crate) fn font_data(&mut self, run: &Run<'_, ()>) -> FontData {
        let source = run.font();
        let blob = source.data.id();
        let embolden = run.synthesis().embolden();
        let slant_degrees = run.synthesis().skew().unwrap_or(0.0);
        let coordinates = run.normalized_coords();
        let known = self.known.iter().find(|known| {
            known.blob == blob
                && known.font.index == source.index
                && known.font.embolden == embolden
                && known.font.slant_degrees == slant_degrees
                && known.font.coordinates.len() == coordinates.len()
                && std::iter::zip(&*known.font.coordinates, coordinates)
                    .all(|(&left, right)| left == right.to_bits())
        });
        if let Some(known) = known {
            return known.font.clone();
        }
        let font = FontData {
            key: fingerprint(source.data.data()),
            bytes: source.data.clone().into_raw_parts().0,
            index: source.index,
            coordinates: coordinates
                .iter()
                .map(|coordinate| coordinate.to_bits())
                .collect(),
            embolden,
            slant_degrees,
        };
        self.known.push(KnownFont {
            blob,
            font: font.clone(),
        });
        font
    }

    fn probe(&mut self, request: &FaceRequest, choice: ShapingChoice, text: &str) -> Layout<()> {
        let mut builder = self
            .shaping
            .style_run_builder(&mut self.fonts.context, 1.0, false);
        let style = builder.push_style(request.text_style(choice), None);
        builder.push_style_run(style, 0..text.len());
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        layout
    }
}

fn measured(run: &Run<'_, ()>, key: u64) -> FaceMetrics {
    let metrics = run.font_metrics();
    let em = run.font_size();
    FaceMetrics {
        key,
        ascent: metrics.ascent / em,
        descent: metrics.descent / em,
        underline_offset: -metrics.underline_offset / em,
        underline_thickness: metrics.underline_size / em,
        strike_offset: -metrics.strikethrough_offset / em,
        strike_thickness: metrics.strikethrough_size / em,
    }
}

fn first_run<'a>(layout: &'a Layout<()>) -> Option<Run<'a, ()>> {
    layout.lines().next()?.runs().next()
}

fn glyph_ids(layout: &Layout<()>) -> Vec<u32> {
    layout
        .lines()
        .flat_map(|line| line.runs())
        .flat_map(|run| run.clusters())
        .flat_map(|cluster| cluster.glyphs())
        .map(|glyph| glyph.id)
        .collect()
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let start = &bytes[..bytes.len().min(FINGERPRINTED_BYTES)];
    let length = bytes.len().to_le_bytes();
    start.iter().chain(&length).fold(HASH_START, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(HASH_FACTOR)
    })
}

#[cfg(test)]
mod tests {
    use super::{FaceRequest, Faces};
    use crate::{BUNDLED_SERIF, FontSources, Fonts};

    fn serif() -> FaceRequest {
        FaceRequest {
            family: BUNDLED_SERIF.into(),
            bold: false,
            italic: false,
            emoji: false,
            fallback: None,
        }
    }

    #[test]
    fn font_keys_are_the_same_in_every_collection() {
        let key = || {
            Faces::new(Fonts::new(FontSources::Bundled))
                .metrics(&serif())
                .key
        };
        assert_eq!(key(), key());
        let mut faces = Faces::new(Fonts::new(FontSources::Bundled));
        let bold = FaceRequest {
            bold: true,
            ..serif()
        };
        assert_ne!(faces.metrics(&bold).key, key());
    }

    #[test]
    fn small_capitals_are_looked_up_letter_by_letter() {
        let mut faces = Faces::new(Fonts::new(FontSources::Bundled));
        assert!(faces.draws_small_capital(&serif(), 'a'));
        assert!(!faces.draws_small_capital(&serif(), 'A'));
        let fixed = FaceRequest {
            family: crate::BUNDLED_FIXED_WIDTH.into(),
            ..serif()
        };
        assert!(!faces.draws_small_capital(&fixed, 'a'));
    }
}
