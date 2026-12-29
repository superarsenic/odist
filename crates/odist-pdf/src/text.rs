use crate::drawing::fill_of;
use crate::fonts::{Typeface, Typefaces};
use crate::page::Sheet;
use crate::readings::Readings;
use crate::surfaces::draw_unseen;
use krilla::geom::{Point, Transform};
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::text::{GlyphId, KrillaGlyph};
use odist_scene::{GlyphRun, Turn};
use std::ops::{Range, RangeInclusive};

const BOLD_GROWTH: f32 = 1.0 / 24.0;
const SIZES: RangeInclusive<f32> = 0.001..=10_000.0;
const FURTHEST_GLYPH: f32 = 100_000.0;
const STEEPEST_SLANT: f32 = 60.0;
const MISSING_GLYPH: u32 = 0;
const NOTHING_SEEN: &str = "\u{200B}";
const NON_JOINERS: [char; 2] = ['\u{200C}', '\u{200D}'];

pub(crate) fn write_run(
    surface: &mut Surface<'_>,
    sheet: &Sheet,
    run: &GlyphRun,
    typefaces: &mut Typefaces,
) {
    if !sheet.holds(run.origin) || !can_be_written(run) {
        return;
    }
    let ids = run.glyphs.iter().map(|glyph| glyph.glyph);
    let Some(typeface) = typefaces.get(&run.font, ids) else {
        return;
    };
    let readings = Readings::of(run);
    let shown = shown_glyphs(run, typeface, &readings);
    if shown.is_empty() {
        return;
    }
    let pieces = shown.chunk_by(|left, right| left.is_hidden == right.is_hidden);
    let size = sheet.length(run.size);
    let origin = sheet.place(run.origin);
    if typeface.why_drawn.is_none() {
        for piece in pieces.clone() {
            let glyphs = placed_after_each_other(piece, run.size);
            name_characters(surface, typeface, &readings.text, &glyphs);
        }
    }

    let fill = fill_of(run.color);
    let is_thickened = run.font.embolden && !typeface.is_colored;
    let outline = is_thickened.then(|| Stroke {
        paint: fill.paint.clone(),
        opacity: fill.opacity,
        width: size * BOLD_GROWTH,
        line_join: LineJoin::Round,
        ..Stroke::default()
    });

    let slant = if typeface.is_colored {
        0.0
    } else {
        run.font.slant_degrees.to_radians().tan()
    };
    let is_straight = slant == 0.0 && run.turn == Turn::None;
    let start = if is_straight {
        origin
    } else {
        surface.push_transform(&placement(origin, run.turn, slant));
        Point::default()
    };
    for piece in pieces {
        let is_hidden = piece[0].is_hidden;
        surface.set_fill(Some(if is_hidden {
            unseen(&fill)
        } else {
            fill.clone()
        }));
        surface.set_stroke(outline.clone().filter(|_| !is_hidden));
        let start = Point::from_xy(start.x + sheet.length(piece[0].x), start.y);
        let glyphs = placed_after_each_other(piece, run.size);
        typeface.draw(surface, start, &glyphs, &readings.text, size);
    }
    if !is_straight {
        surface.pop();
    }
}

fn unseen(fill: &Fill) -> Fill {
    Fill {
        opacity: NormalizedF32::ZERO,
        ..fill.clone()
    }
}

fn can_be_written(run: &GlyphRun) -> bool {
    let mut glyphs = run.glyphs.iter();
    let is_near = |distance: f32| distance.abs() <= FURTHEST_GLYPH;
    SIZES.contains(&run.size)
        && run.font.slant_degrees.abs() <= STEEPEST_SLANT
        && glyphs.all(|glyph| is_near(glyph.x) && is_near(glyph.y))
}

fn placement(origin: Point, turn: Turn, slant: f32) -> Transform {
    match turn {
        Turn::None => Transform::from_row(1.0, 0.0, -slant, 1.0, origin.x, origin.y),
        Turn::Up => Transform::from_row(0.0, -1.0, 1.0, slant, origin.x, origin.y),
        Turn::Down => Transform::from_row(0.0, 1.0, -1.0, -slant, origin.x, origin.y),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ShownGlyph {
    glyph: u32,
    x: f32,
    y: f32,
    reading: Range<usize>,
    is_hidden: bool,
}

fn shown_glyphs(run: &GlyphRun, typeface: &mut Typeface, readings: &Readings) -> Vec<ShownGlyph> {
    let space = typeface.glyph_of(' ');
    let glyph_for = |glyph: u32, reading: &str| match space {
        Some(space) if glyph == MISSING_GLYPH && reading == " " => space,
        _ => glyph,
    };
    let mut shown: Vec<ShownGlyph> = run
        .glyphs
        .iter()
        .zip(&readings.of_glyphs)
        .filter(|(glyph, reading)| !reading.is_empty() && typeface.shows(glyph.glyph))
        .map(|(glyph, reading)| ShownGlyph {
            glyph: glyph_for(glyph.glyph, &readings.text[reading.clone()]),
            x: glyph.x,
            y: glyph.y,
            reading: reading.clone(),
            is_hidden: false,
        })
        .collect();
    replace_blank_glyphs(&mut shown, typeface, &readings.text);
    let clusters = shown.chunk_by(|left, right| left.reading == right.reading);
    if clusters.clone().all(|cluster| cluster.len() == 1) {
        return shown;
    }
    let filler = typeface.filler();
    clusters
        .flat_map(|cluster| in_reading_order(cluster, run.size, typeface, filler))
        .collect()
}

fn replace_blank_glyphs(shown: &mut [ShownGlyph], typeface: &mut Typeface, text: &str) {
    for glyph in shown {
        let mut characters = text[glyph.reading.clone()].chars();
        let (Some(character), None) = (characters.next(), characters.next()) else {
            continue;
        };
        let is_visible = !character.is_whitespace() && !NON_JOINERS.contains(&character);
        if !is_visible || !typeface.is_blank(glyph.glyph) {
            continue;
        }
        let usual = typeface.glyph_of(character);
        if let Some(usual) = usual.filter(|&usual| usual != glyph.glyph) {
            glyph.glyph = usual;
            glyph.is_hidden = true;
        }
    }
}

fn in_reading_order(
    cluster: &[ShownGlyph],
    size: f32,
    typeface: &Typeface,
    filler: Option<u32>,
) -> Vec<ShownGlyph> {
    let mut glyphs = cluster.to_vec();
    if cluster.len() == 1 {
        return glyphs;
    }
    let width = |glyph: &ShownGlyph| typeface.width_of(glyph.glyph) * size;
    let widest = (0..cluster.len())
        .rev()
        .max_by(|&one, &other| width(&cluster[one]).total_cmp(&width(&cluster[other])))
        .unwrap_or(0);
    glyphs[..=widest].rotate_right(1);
    if let Some(filler) = filler {
        let end = cluster[widest].x + width(&cluster[widest]);
        glyphs.push(ShownGlyph {
            glyph: filler,
            x: end - typeface.width_of(filler) * size,
            y: 0.0,
            reading: cluster[widest].reading.clone(),
            is_hidden: false,
        });
    }
    glyphs
}

fn placed_after_each_other(shown: &[ShownGlyph], size: f32) -> Vec<KrillaGlyph> {
    let following = shown.iter().skip(1).map(|glyph| glyph.x);
    let last = shown.last().map(|glyph| glyph.x);
    shown
        .iter()
        .zip(following.chain(last))
        .map(|(glyph, next_x)| {
            let advance = (next_x - glyph.x) / size;
            let raised = -glyph.y / size;
            KrillaGlyph::new(
                GlyphId::new(glyph.glyph),
                advance,
                0.0,
                raised,
                0.0,
                glyph.reading.clone(),
                None,
            )
        })
        .collect()
}

fn name_characters(
    surface: &mut Surface<'_>,
    typeface: &mut Typeface,
    text: &str,
    glyphs: &[KrillaGlyph],
) {
    for cluster in glyphs.chunk_by(|left, right| left.text_range == right.text_range) {
        let reading = &text[cluster[0].text_range.clone()];
        let is_clear = cluster.len() == 1 && typeface.reads(cluster[0].glyph_id.to_u32(), reading);
        if is_clear {
            continue;
        }
        if cluster.len() > 1
            && let Some(filler) = typeface.filler()
            && typeface.reads(filler, NOTHING_SEEN)
        {
            let named = 0..NOTHING_SEEN.len();
            name(surface, typeface, (filler, named), NOTHING_SEEN);
        }
        for (start, character) in reading.char_indices() {
            if let Some(glyph) = typeface.unnamed_glyph_of(character) {
                let named = start..start + character.len_utf8();
                typeface.reads(glyph, &reading[named.clone()]);
                name(surface, typeface, (glyph, named), reading);
            }
        }
        typeface.reads(cluster[0].glyph_id.to_u32(), reading);
    }
}

fn name(
    surface: &mut Surface<'_>,
    typeface: &mut Typeface,
    (glyph, named): (u32, Range<usize>),
    text: &str,
) {
    let glyph = KrillaGlyph::new(GlyphId::new(glyph), 0.0, 0.0, 0.0, 0.0, named, None);
    draw_unseen(surface, |elsewhere| {
        typeface.draw(elsewhere, Point::default(), &[glyph], text, 1.0);
    });
}
