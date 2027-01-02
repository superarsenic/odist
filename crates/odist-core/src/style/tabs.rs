use serde_json::{Map, Value};
use std::sync::Arc;

pub const FURTHEST_TAB_STOP: f64 = 1584.0;
pub const MOST_TAB_STOPS: usize = 64;
pub const USUAL_TAB_DISTANCE: f64 = 36.0;

const SAME_PLACE: f64 = 0.05;
const HUNDREDTHS: f64 = 100.0;
const PLACE: &str = "at";
const KIND: &str = "kind";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabKind {
    #[default]
    Start,
    Center,
    End,
    Decimal,
}

impl TabKind {
    pub const ALL: [Self; 4] = [Self::Start, Self::Center, Self::End, Self::Decimal];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
            Self::Decimal => "decimal",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Start => Self::Center,
            Self::Center => Self::End,
            Self::End => Self::Decimal,
            Self::Decimal => Self::Start,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabStop {
    pub at: f64,
    pub kind: TabKind,
}

impl TabStop {
    fn is_at(self, place: f64) -> bool {
        (self.at - place).abs() < SAME_PLACE
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabStops(Arc<[TabStop]>);

impl TabStops {
    pub fn new(stops: impl IntoIterator<Item = TabStop>) -> Self {
        let mut kept: Vec<TabStop> = Vec::new();
        for stop in stops {
            if !stop.at.is_finite() || stop.at < SAME_PLACE {
                continue;
            }
            let at = stop.at.min(FURTHEST_TAB_STOP);
            let at = (at * HUNDREDTHS).round() / HUNDREDTHS;
            kept.retain(|known| !known.is_at(at));
            kept.push(TabStop { at, ..stop });
        }
        kept.sort_by(|one, other| one.at.total_cmp(&other.at));
        kept.truncate(MOST_TAB_STOPS);
        Self(kept.into())
    }

    pub fn all(&self) -> &[TabStop] {
        &self.0
    }

    pub fn at(&self, place: f64) -> Option<TabStop> {
        self.0.iter().copied().find(|stop| stop.is_at(place))
    }

    #[must_use]
    pub fn with(&self, stop: TabStop) -> Self {
        Self::new(self.0.iter().copied().chain([stop]))
    }

    #[must_use]
    pub fn without(&self, place: f64) -> Self {
        Self::new(self.0.iter().copied().filter(|stop| !stop.is_at(place)))
    }

    pub fn to_value(&self) -> Value {
        let written = |stop: &TabStop| {
            let mut fields = Map::new();
            fields.insert(PLACE.into(), number(stop.at));
            if stop.kind != TabKind::Start {
                fields.insert(KIND.into(), stop.kind.name().into());
            }
            Value::from(fields)
        };
        self.0.iter().map(written).collect()
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let stops = value.as_array()?.iter().filter_map(|stop| {
            let kind = stop[KIND].as_str().and_then(TabKind::from_name);
            Some(TabStop {
                at: stop[PLACE].as_f64()?,
                kind: kind.unwrap_or_default(),
            })
        });
        Some(Self::new(stops))
    }
}

fn number(place: f64) -> Value {
    if place.fract() == 0.0 {
        (place as i64).into()
    } else {
        place.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn places(stops: &TabStops) -> Vec<f64> {
        stops.all().iter().map(|stop| stop.at).collect()
    }

    #[test]
    fn stops_stand_in_order_and_once_at_each_place() {
        let start = |at| TabStop {
            at,
            kind: TabKind::Start,
        };
        let stops = [200.0, 72.0, 0.0, -5.0, f64::NAN, 9000.0].map(start);
        let stops = TabStops::new(stops);
        assert_eq!(places(&stops), [72.0, 200.0, FURTHEST_TAB_STOP]);
        let changed = stops.with(TabStop {
            at: 72.0,
            kind: TabKind::End,
        });
        assert_eq!(places(&changed), places(&stops));
        assert_eq!(changed.at(72.0).unwrap().kind, TabKind::End);
        assert_eq!(places(&changed.without(72.0)), [200.0, FURTHEST_TAB_STOP]);
        let many = (1..200).map(|index| start(f64::from(index)));
        assert_eq!(TabStops::new(many).all().len(), MOST_TAB_STOPS);
    }

    #[test]
    fn stops_are_written_and_read_again() {
        let written = json!([{"at": 72}, {"at": 200.5, "kind": "end"}]);
        let stops = TabStops::from_value(&written).unwrap();
        assert_eq!(stops.to_value(), written);
        let broken = json!([{"kind": "end"}, 4, {"at": 30, "kind": "unknown"}]);
        let stops = TabStops::from_value(&broken).unwrap();
        assert_eq!(stops.to_value(), json!([{"at": 30}]));
        assert_eq!(TabStops::from_value(&json!("72")), None);
    }
}
