use odist_scene::{LinePattern, PatternedLine, Rectangle};

const DASH_LENGTH: f32 = 3.0;
const DASH_GAP: f32 = 2.0;
const DOT_LENGTH: f32 = 1.0;
const DOT_GAP: f32 = 1.0;
const DOUBLE_LINE_PARTS: f32 = 3.0;
const MOST_PIECES: f32 = 20_000.0;

pub(crate) fn pieces_of(line: &PatternedLine) -> Vec<Rectangle> {
    match line.pattern {
        LinePattern::Double => double(line.area),
        LinePattern::Dashed => interrupted(line.area, DASH_LENGTH, DASH_GAP),
        LinePattern::Dotted => interrupted(line.area, DOT_LENGTH, DOT_GAP),
        LinePattern::Wavy => vec![line.area],
    }
}

fn is_horizontal(area: Rectangle) -> bool {
    area.width >= area.height
}

fn double(area: Rectangle) -> Vec<Rectangle> {
    if is_horizontal(area) {
        let height = area.height / DOUBLE_LINE_PARTS;
        let upper = Rectangle { height, ..area };
        let y = area.bottom() - height;
        vec![upper, Rectangle { y, ..upper }]
    } else {
        let width = area.width / DOUBLE_LINE_PARTS;
        let left = Rectangle { width, ..area };
        let x = area.right() - width;
        vec![left, Rectangle { x, ..left }]
    }
}

fn interrupted(area: Rectangle, piece: f32, gap: f32) -> Vec<Rectangle> {
    let horizontal = is_horizontal(area);
    let (length, thickness) = if horizontal {
        (area.width, area.height)
    } else {
        (area.height, area.width)
    };
    if !(thickness > 0.0 && length.is_finite()) {
        return Vec::new();
    }
    let piece = (piece * thickness).min(length);
    let gap = gap * thickness;
    let count = ((length + gap) / (piece + gap))
        .floor()
        .clamp(1.0, MOST_PIECES);
    let stride = (length - piece) / (count - 1.0).max(1.0);
    (0..count as u32)
        .map(|index| {
            let along = index as f32 * stride;
            if horizontal {
                Rectangle::new(area.x + along, area.y, piece, thickness)
            } else {
                Rectangle::new(area.x, area.y + along, thickness, piece)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::pieces_of;
    use odist_scene::{Color, LinePattern, PatternedLine, Rectangle};

    fn pieces(area: Rectangle, pattern: LinePattern) -> Vec<Rectangle> {
        pieces_of(&PatternedLine {
            area,
            color: Color::BLACK,
            pattern,
        })
    }

    #[test]
    fn dashes_begin_and_end_with_the_line() {
        let dashes = pieces(Rectangle::new(10.0, 20.0, 100.0, 2.0), LinePattern::Dashed);
        assert_eq!(dashes.len(), 10);
        assert_eq!(dashes[0], Rectangle::new(10.0, 20.0, 6.0, 2.0));
        assert!((dashes[9].right() - 110.0).abs() < 0.001);
    }

    #[test]
    fn dots_of_an_upright_line_stand_below_each_other() {
        let dots = pieces(Rectangle::new(5.0, 0.0, 1.0, 9.0), LinePattern::Dotted);
        assert_eq!(dots.len(), 5);
        assert_eq!(dots[1], Rectangle::new(5.0, 2.0, 1.0, 1.0));
    }

    #[test]
    fn a_double_line_leaves_its_middle_free() {
        let area = Rectangle::new(0.0, 10.0, 50.0, 6.0);
        assert_eq!(
            pieces(area, LinePattern::Double),
            [
                Rectangle::new(0.0, 10.0, 50.0, 2.0),
                Rectangle::new(0.0, 14.0, 50.0, 2.0)
            ]
        );
        assert_eq!(
            pieces(Rectangle::new(0.0, 0.0, 6.0, 50.0), LinePattern::Double)[1],
            Rectangle::new(4.0, 0.0, 2.0, 50.0)
        );
    }

    #[test]
    fn a_line_without_thickness_or_end_makes_no_endless_list() {
        assert!(pieces(Rectangle::new(0.0, 0.0, 50.0, 0.0), LinePattern::Dotted).is_empty());
        let endless = Rectangle::new(0.0, 0.0, f32::INFINITY, 1.0);
        assert!(pieces(endless, LinePattern::Dotted).is_empty());
        let thin = Rectangle::new(0.0, 0.0, 1e9, 1e-9);
        assert!(pieces(thin, LinePattern::Dotted).len() <= 20_000);
    }
}
