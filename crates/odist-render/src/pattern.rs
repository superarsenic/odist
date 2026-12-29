use crate::device::DeviceRectangle;
use odist_scene::LinePattern;

const DASH_LENGTH: i32 = 3;
const DASH_GAP: i32 = 2;
const DOT_LENGTH: i32 = 1;
const DOT_GAP: i32 = 1;
const DOUBLE_LINE_PARTS: i32 = 3;
const WAVE_PARTS: i32 = 3;

#[derive(Clone, Copy)]
struct Rule {
    area: DeviceRectangle,
    horizontal: bool,
}

impl Rule {
    fn new(area: DeviceRectangle) -> Self {
        Self {
            area,
            horizontal: area.width >= area.height,
        }
    }

    fn length(&self) -> i32 {
        if self.horizontal {
            self.area.width
        } else {
            self.area.height
        }
    }

    fn thickness(&self) -> i32 {
        if self.horizontal {
            self.area.height
        } else {
            self.area.width
        }
    }

    fn piece(&self, along: i32, across: i32, length: i32, thickness: i32) -> DeviceRectangle {
        let Self { area, horizontal } = self;
        if *horizontal {
            DeviceRectangle::new(area.x + along, area.y + across, length, thickness)
        } else {
            DeviceRectangle::new(area.x + across, area.y + along, thickness, length)
        }
    }
}

pub fn pieces_of(area: DeviceRectangle, pattern: LinePattern) -> Vec<DeviceRectangle> {
    let rule = Rule::new(area);
    match pattern {
        LinePattern::Double => double(rule),
        LinePattern::Dashed => interrupted(rule, DASH_LENGTH, DASH_GAP),
        LinePattern::Dotted => interrupted(rule, DOT_LENGTH, DOT_GAP),
        LinePattern::Wavy => wavy(rule),
    }
}

fn double(rule: Rule) -> Vec<DeviceRectangle> {
    let thickness = rule.thickness().max(DOUBLE_LINE_PARTS);
    let start = (rule.thickness() - thickness).div_euclid(2);
    let line = (thickness + 1) / DOUBLE_LINE_PARTS;
    vec![
        rule.piece(0, start, rule.length(), line),
        rule.piece(0, start + thickness - line, rule.length(), line),
    ]
}

fn wavy(rule: Rule) -> Vec<DeviceRectangle> {
    let line = (rule.thickness() / WAVE_PARTS).max(1);
    let depth = (rule.thickness() - line).max(1);
    let mut pieces = Vec::new();
    let mut start = 0;
    let across = |along: i32| {
        let phase = along % (2 * depth);
        phase.min(2 * depth - phase)
    };
    for along in 1..=rule.length() {
        if along == rule.length() || across(along) != across(start) {
            pieces.push(rule.piece(start, across(start), along - start, line));
            start = along;
        }
    }
    pieces
}

fn interrupted(rule: Rule, piece: i32, gap: i32) -> Vec<DeviceRectangle> {
    let length = rule.length();
    let thickness = rule.thickness();
    let piece = (piece * thickness).min(length);
    let gap = gap * thickness;
    let count = ((length + gap) / (piece + gap)).max(1);
    let stride = f64::from(length - piece) / f64::from((count - 1).max(1));
    (0..count)
        .map(|index| {
            let along = (f64::from(index) * stride).round() as i32;
            rule.piece(along, 0, piece, thickness)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::pieces_of;
    use crate::device::DeviceRectangle;
    use odist_scene::LinePattern;

    #[test]
    fn dashes_reach_both_ends_of_the_line() {
        let pieces = pieces_of(DeviceRectangle::new(10, 20, 100, 2), LinePattern::Dashed);
        assert_eq!(pieces.first(), Some(&DeviceRectangle::new(10, 20, 6, 2)));
        assert_eq!(pieces.last().map(DeviceRectangle::right), Some(110));
        assert_eq!(pieces.len(), 10);
    }

    #[test]
    fn dots_are_square_and_run_down_an_upright_line() {
        let pieces = pieces_of(DeviceRectangle::new(5, 0, 1, 9), LinePattern::Dotted);
        let expected: Vec<_> = (0..5)
            .map(|dot| DeviceRectangle::new(5, dot * 2, 1, 1))
            .collect();
        assert_eq!(pieces, expected);
    }

    #[test]
    fn a_thin_double_line_still_shows_its_gap() {
        assert_eq!(
            pieces_of(DeviceRectangle::new(0, 10, 50, 1), LinePattern::Double),
            [
                DeviceRectangle::new(0, 9, 50, 1),
                DeviceRectangle::new(0, 11, 50, 1)
            ]
        );
        assert_eq!(
            pieces_of(DeviceRectangle::new(0, 10, 50, 6), LinePattern::Double),
            [
                DeviceRectangle::new(0, 10, 50, 2),
                DeviceRectangle::new(0, 14, 50, 2)
            ]
        );
    }

    #[test]
    fn a_wave_goes_up_and_down_without_gaps_and_stays_in_its_area() {
        for (height, line) in [(1, 1), (3, 1), (6, 2), (9, 3)] {
            let area = DeviceRectangle::new(10, 20, 40, height);
            let pieces = pieces_of(area, LinePattern::Wavy);
            let covered: i32 = pieces.iter().map(|piece| piece.width).sum();
            assert_eq!(covered, 40);
            for pair in pieces.windows(2) {
                assert_eq!(pair[0].right(), pair[1].x);
                assert_eq!((pair[0].y - pair[1].y).abs(), 1);
            }
            let lowest = pieces.iter().map(|piece| piece.y).max();
            assert_eq!(lowest, Some(20 + (height - line).max(1)));
            assert!(pieces.iter().all(|piece| piece.height == line));
        }
    }

    #[test]
    fn a_line_shorter_than_a_dash_is_drawn_once() {
        assert_eq!(
            pieces_of(DeviceRectangle::new(0, 0, 4, 3), LinePattern::Dashed),
            [DeviceRectangle::new(0, 0, 4, 3)]
        );
    }
}
