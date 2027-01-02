use crate::breaking::SMALLEST_DIFFERENCE;
use std::ops::Range;
use std::sync::Arc;

const USUAL_DISTANCE: f32 = 48.0;
const SHORTEST_DISTANCE: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabAlignment {
    #[default]
    Start,
    Center,
    End,
    Decimal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabPlace {
    pub at: f32,
    pub alignment: TabAlignment,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tabs {
    pub places: Arc<[TabPlace]>,
    pub distance: f32,
    pub before_text: f32,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            places: Arc::from([]),
            distance: USUAL_DISTANCE,
            before_text: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Following {
    pub(crate) width: f32,
    pub(crate) until_decimal: f32,
}

impl Tabs {
    fn next(&self, x: f32, hangs_from: Option<f32>) -> TabPlace {
        let is_ahead = |at: f32| at > x + SMALLEST_DIFFERENCE;
        let own = self.places.iter().copied().find(|place| is_ahead(place.at));
        let hanging = hangs_from.filter(|at| is_ahead(*at)).map(|at| TabPlace {
            at,
            alignment: TabAlignment::Start,
        });
        match (own, hanging) {
            (Some(own), Some(hanging)) if hanging.at < own.at => hanging,
            (Some(own), _) => own,
            (None, Some(hanging)) => hanging,
            (None, None) => {
                let distance = self.distance.max(SHORTEST_DISTANCE);
                let passed = ((x + SMALLEST_DIFFERENCE) / distance).floor();
                TabPlace {
                    at: (passed + 1.0) * distance,
                    alignment: TabAlignment::Start,
                }
            }
        }
    }

    pub(crate) fn width(
        &self,
        x: f32,
        (line_end, hangs_from): (f32, Option<f32>),
        following: Following,
        least: f32,
    ) -> f32 {
        let room = (line_end - x).max(0.0);
        let place = self.next(x, hangs_from);
        let before = match place.alignment {
            TabAlignment::Start => 0.0,
            TabAlignment::Center => following.width / 2.0,
            TabAlignment::End => following.width,
            TabAlignment::Decimal => following.until_decimal,
        };
        let at = if place.alignment == TabAlignment::End {
            place.at.min(line_end)
        } else {
            place.at
        };
        (at - before - x).max(least).min(room)
    }
}

pub(crate) fn text_after(text: &str, tab: usize) -> Range<usize> {
    let start = tab + 1;
    let rest = &text[start..];
    let ends = |letter: char| letter == '\t' || letter == '\n' || letter == odist_core::LINE_BREAK;
    start..start + rest.find(ends).unwrap_or(rest.len())
}

pub(crate) fn decimal_in(text: &str) -> usize {
    let Some(first) = text.find(|letter: char| letter.is_ascii_digit()) else {
        return text.len();
    };
    let is_in_number = |letter: char| {
        letter.is_ascii_digit() || matches!(letter, '.' | ',' | '\u{a0}' | '\u{202f}')
    };
    let after = &text[first..];
    let end = after
        .find(|letter| !is_in_number(letter))
        .unwrap_or(after.len());
    let number = after[..end].trim_end_matches(|letter: char| !letter.is_ascii_digit());
    first + number.rfind(['.', ',']).unwrap_or(number.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_stand_at_their_last_separator() {
        for (text, before) in [
            ("12.50", "12"),
            ("1,234.5 kg", "1,234"),
            ("-3,75.", "-3"),
            ("€ 17", "€ 17"),
            ("about 5 m", "about 5"),
            ("none", "none"),
        ] {
            assert_eq!(&text[..decimal_in(text)], before, "{text}");
        }
    }

    #[test]
    fn a_tab_goes_to_the_next_place_and_then_by_the_usual_distance() {
        let tabs = Tabs {
            places: [30.0, 110.0]
                .map(|at| TabPlace {
                    at,
                    alignment: TabAlignment::Start,
                })
                .into(),
            distance: 50.0,
            before_text: 0.0,
        };
        let next = |x, hangs_from| tabs.next(x, hangs_from).at;
        assert_eq!(next(0.0, None), 30.0);
        assert_eq!(next(30.0, None), 110.0);
        assert_eq!(next(110.0, None), 150.0);
        assert_eq!(next(150.0, None), 200.0);
        assert_eq!(next(40.0, Some(60.0)), 60.0);
        assert_eq!(next(60.0, Some(60.0)), 110.0);
        assert_eq!(next(115.0, Some(120.0)), 120.0);
    }
}
