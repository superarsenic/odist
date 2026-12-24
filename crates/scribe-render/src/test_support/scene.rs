use scribe_scene::{Color, FontData, GlyphRun, PlacedGlyph, Point, Turn};

const ADVANCE: f32 = 12.0;

pub fn run_of(font: FontData, glyphs: &[u32]) -> GlyphRun {
    let placed = glyphs.iter().zip(0u8..).map(|(glyph, index)| PlacedGlyph {
        glyph: *glyph,
        x: f32::from(index) * ADVANCE,
        y: 0.0,
    });
    GlyphRun {
        font,
        size: 10.0,
        color: Color::BLACK,
        origin: Point { x: 10.0, y: 20.0 },
        turn: Turn::None,
        glyphs: placed.collect(),
        text: "".into(),
        clusters: [].into(),
    }
}
