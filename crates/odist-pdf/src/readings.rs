use odist_scene::GlyphRun;
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Readings {
    pub(crate) text: String,
    pub(crate) of_glyphs: Vec<Range<usize>>,
}

fn has_no_mark(character: char) -> bool {
    matches!(
        character,
        '\0'..='\u{8}'
            | '\u{A}'..='\u{1F}'
            | '\u{7F}'..='\u{9F}'
            | '\u{AD}'
            | '\u{200B}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFFC}'
    )
}

impl Readings {
    pub(crate) fn of(run: &GlyphRun) -> Self {
        let mut starts: Vec<u32> = run.clusters.to_vec();
        starts.sort_unstable();
        starts.dedup();
        let mut text = String::with_capacity(run.text.len());
        let mut ranges = vec![0..0; starts.len()];
        let mut reached = 0;
        for (index, character) in run.text.chars().enumerate() {
            while starts
                .get(reached + 1)
                .is_some_and(|&start| start as usize <= index)
            {
                reached += 1;
                ranges[reached] = text.len()..text.len();
            }
            let is_covered = starts
                .get(reached)
                .is_some_and(|&start| start as usize <= index);
            if is_covered && !has_no_mark(character) {
                text.push(if character == '\t' { ' ' } else { character });
                ranges[reached].end = text.len();
            }
        }
        let of_glyphs = (0..run.glyphs.len())
            .map(|glyph| {
                run.clusters
                    .get(glyph)
                    .and_then(|start| starts.binary_search(start).ok())
                    .map_or(0..0, |cluster| ranges[cluster].clone())
            })
            .collect();
        Self { text, of_glyphs }
    }
}

#[cfg(test)]
mod tests {
    use super::Readings;
    use odist_scene::{Color, FontData, GlyphRun, PlacedGlyph, Point, Turn};
    use std::sync::Arc;

    fn readings(text: &str, clusters: &[u32]) -> Vec<String> {
        let glyph = PlacedGlyph {
            glyph: 1,
            x: 0.0,
            y: 0.0,
        };
        let run = GlyphRun {
            font: FontData {
                key: 0,
                bytes: Arc::new([]),
                index: 0,
                coordinates: Arc::from([]),
                embolden: false,
                slant_degrees: 0.0,
            },
            size: 1.0,
            color: Color::BLACK,
            origin: Point::default(),
            turn: Turn::None,
            glyphs: vec![glyph; clusters.len()].into(),
            text: Arc::from(text),
            clusters: Arc::from(clusters),
        };
        let readings = Readings::of(&run);
        let of_glyphs = readings.of_glyphs.into_iter();
        of_glyphs
            .map(|range| readings.text[range].to_owned())
            .collect()
    }

    #[test]
    fn a_glyph_stands_for_the_text_up_to_the_next_cluster() {
        assert_eq!(readings("office", &[0, 1, 4, 5]), ["o", "ffi", "c", "e"]);
        assert_eq!(
            readings("e\u{301}a", &[0, 0, 2]),
            ["e\u{301}", "e\u{301}", "a"]
        );
        assert_eq!(readings("אבג", &[2, 1, 0]), ["ג", "ב", "א"]);
    }

    #[test]
    fn characters_without_a_mark_are_not_read() {
        assert_eq!(readings("a\u{200B}b\u{AD}\u{2028}", &[0, 2]), ["a", "b"]);
        assert_eq!(readings("\u{AD}a", &[0, 1]), ["", "a"]);
        assert_eq!(readings("👩\u{200D}🚀", &[0]), ["👩\u{200D}🚀"]);
    }

    #[test]
    fn clusters_outside_the_text_read_as_nothing() {
        assert_eq!(readings("ab", &[1, 9]), ["b", ""]);
        assert_eq!(readings("", &[0]), [""]);
    }
}
