use super::{BorderChange, BorderLine, Edges, LineKind, Rgb, SharedLook};

pub const THINNEST: f64 = 0.25;
pub const THICKEST: f64 = 12.0;
pub const WIDTH_STEP: f64 = 0.25;

const WIDTHS_PER_POINT: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderEdit {
    pub edges: Edges,
    pub change: BorderChange,
    pub pen: BorderLine,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BorderAction {
    Choose(Edges),
    Add(Edges),
    Draw(LineKind),
    Erase,
    EraseAll,
    SetWidth(f64),
    Thicker,
    Thinner,
    Color(Option<Rgb>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BorderChoice {
    edges: Edges,
    pen: BorderLine,
    look: SharedLook,
}

impl Default for BorderChoice {
    fn default() -> Self {
        Self {
            edges: Edges::ALL,
            pen: BorderLine {
                kind: LineKind::Solid,
                width: 1.0,
                color: None,
            },
            look: SharedLook::default(),
        }
    }
}

impl BorderChoice {
    pub fn edges(&self) -> Edges {
        self.edges
    }

    pub fn width(&self) -> f64 {
        self.pen.width
    }

    pub fn shown_width(&self) -> Option<f64> {
        if self.look.kind == Some(LineKind::NoLine) {
            Some(self.pen.width)
        } else {
            self.look.width
        }
    }

    pub fn shown_kind(&self) -> Option<LineKind> {
        self.look.kind
    }

    pub fn shown_color(&self) -> Option<Option<Rgb>> {
        if self.look.kind == Some(LineKind::NoLine) {
            Some(self.pen.color)
        } else {
            self.look.color
        }
    }

    pub fn is_chosen(&self, edges: Edges) -> bool {
        if self.edges.is_preset() {
            edges == self.edges
        } else {
            !edges.is_empty() && self.edges.contains(edges)
        }
    }

    pub fn see(&mut self, look: SharedLook) {
        self.look = look;
        if look.kind == Some(LineKind::NoLine) {
            return;
        }
        self.pen = BorderLine {
            kind: look.kind.unwrap_or(self.pen.kind),
            width: look.width.unwrap_or(self.pen.width),
            color: look.color.unwrap_or(self.pen.color),
        };
    }

    pub fn act(&mut self, action: BorderAction) -> BorderEdit {
        match action {
            BorderAction::Choose(edges) => self.choose(edges),
            BorderAction::Add(edges) => self.choose(self.with(edges)),
            BorderAction::Draw(LineKind::NoLine) | BorderAction::Erase => self.erase(self.edges),
            BorderAction::EraseAll => self.erase(Edges::ALL),
            BorderAction::Draw(kind) => {
                self.pen.kind = kind;
                self.edit(BorderChange::Kind)
            }
            BorderAction::SetWidth(width) => self.set_width(width),
            BorderAction::Thicker => self.set_width(self.pen.width + WIDTH_STEP),
            BorderAction::Thinner => self.set_width(self.pen.width - WIDTH_STEP),
            BorderAction::Color(color) => {
                self.pen.color = color;
                self.edit(BorderChange::Color)
            }
        }
    }

    fn with(&self, edges: Edges) -> Edges {
        if self.edges.is_preset() {
            return edges;
        }
        let combined = self.edges.toggled(edges);
        if combined.is_empty() { edges } else { combined }
    }

    fn choose(&mut self, edges: Edges) -> BorderEdit {
        self.edges = edges;
        self.edit(BorderChange::Missing)
    }

    fn set_width(&mut self, width: f64) -> BorderEdit {
        let rounded = (width * WIDTHS_PER_POINT).round() / WIDTHS_PER_POINT;
        self.pen.width = rounded.clamp(THINNEST, THICKEST);
        self.edit(BorderChange::Width)
    }

    fn erase(&mut self, edges: Edges) -> BorderEdit {
        self.edges = edges;
        BorderEdit {
            edges,
            change: BorderChange::Everything,
            pen: BorderLine::NO_LINE,
        }
    }

    fn edit(&self, change: BorderChange) -> BorderEdit {
        BorderEdit {
            edges: self.edges,
            change,
            pen: self.pen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb(0xc00000);

    fn solid(width: f64, color: Option<Rgb>) -> BorderLine {
        BorderLine {
            kind: LineKind::Solid,
            width,
            color,
        }
    }

    #[test]
    fn choosing_edges_draws_only_missing_lines() {
        let mut choice = BorderChoice::default();
        let edit = choice.act(BorderAction::Choose(Edges::TOP));
        assert_eq!(
            (edit.edges, edit.change),
            (Edges::TOP, BorderChange::Missing)
        );
        let red = solid(2.0, Some(RED));
        assert_eq!(edit.change.apply(red, edit.pen), red);
        assert_eq!(
            edit.change.apply(BorderLine::NO_LINE, edit.pen),
            solid(1.0, None)
        );
    }

    #[test]
    fn a_preset_is_replaced_and_single_edges_are_combined() {
        let mut choice = BorderChoice::default();
        assert_eq!(choice.act(BorderAction::Add(Edges::TOP)).edges, Edges::TOP);
        assert_eq!(
            choice.act(BorderAction::Add(Edges::BOTTOM)).edges,
            Edges::TOP | Edges::BOTTOM
        );
        assert!(choice.is_chosen(Edges::TOP) && choice.is_chosen(Edges::BOTTOM));
        assert!(!choice.is_chosen(Edges::LEFT) && !choice.is_chosen(Edges::ALL));
        assert_eq!(
            choice.act(BorderAction::Add(Edges::TOP)).edges,
            Edges::BOTTOM
        );
        assert_eq!(
            choice.act(BorderAction::Add(Edges::BOTTOM)).edges,
            Edges::BOTTOM
        );
    }

    #[test]
    fn a_preset_marks_only_its_own_button() {
        let choice = BorderChoice::default();
        assert!(choice.is_chosen(Edges::ALL));
        assert!(!choice.is_chosen(Edges::OUTSIDE) && !choice.is_chosen(Edges::TOP));
        assert!(!choice.is_chosen(Edges::NONE));
    }

    #[test]
    fn single_changes_keep_the_rest_of_a_line() {
        let mut choice = BorderChoice::default();
        let line = solid(3.0, Some(RED));
        let edit = choice.act(BorderAction::Draw(LineKind::Double));
        assert_eq!(
            edit.change.apply(line, edit.pen),
            BorderLine {
                kind: LineKind::Double,
                ..line
            }
        );
        let edit = choice.act(BorderAction::SetWidth(0.5));
        assert_eq!(edit.change.apply(line, edit.pen), solid(0.5, Some(RED)));
        let edit = choice.act(BorderAction::Color(None));
        assert_eq!(edit.change.apply(line, edit.pen), solid(3.0, None));
    }

    #[test]
    fn erasing_keeps_the_pen_for_the_next_line() {
        let mut choice = BorderChoice::default();
        choice.act(BorderAction::Choose(Edges::TOP));
        choice.act(BorderAction::Color(Some(RED)));
        let edit = choice.act(BorderAction::Draw(LineKind::NoLine));
        assert_eq!((edit.edges, edit.pen), (Edges::TOP, BorderLine::NO_LINE));
        choice.see(SharedLook::of([BorderLine::NO_LINE]));
        assert_eq!(choice.shown_kind(), Some(LineKind::NoLine));
        assert_eq!(choice.shown_color(), Some(Some(RED)));
        assert_eq!(choice.shown_width(), Some(1.0));
        let edit = choice.act(BorderAction::Choose(Edges::TOP));
        assert_eq!(edit.pen, solid(1.0, Some(RED)));
        assert_eq!(choice.act(BorderAction::EraseAll).edges, Edges::ALL);
    }

    #[test]
    fn the_pen_follows_the_lines_that_are_seen() {
        let mut choice = BorderChoice::default();
        let double = BorderLine {
            kind: LineKind::Double,
            ..solid(2.0, Some(RED))
        };
        choice.see(SharedLook::of([double, double]));
        assert_eq!(choice.act(BorderAction::Choose(Edges::LEFT)).pen, double);
        choice.see(SharedLook::of([double, solid(2.0, None)]));
        assert_eq!((choice.shown_kind(), choice.shown_color()), (None, None));
        assert_eq!(choice.shown_width(), Some(2.0));
        choice.see(SharedLook::of([double, solid(1.0, None)]));
        assert_eq!(choice.shown_width(), None);
        assert_eq!(choice.act(BorderAction::Choose(Edges::LEFT)).pen, double);
    }

    #[test]
    fn thickness_stays_in_its_range_and_on_hundredths() {
        let mut choice = BorderChoice::default();
        choice.act(BorderAction::SetWidth(0.3333));
        assert_eq!(choice.width(), 0.33);
        choice.act(BorderAction::Thinner);
        assert_eq!(choice.width(), THINNEST);
        choice.act(BorderAction::SetWidth(99.0));
        choice.act(BorderAction::Thicker);
        assert_eq!(choice.width(), THICKEST);
    }

    #[test]
    fn colour_codes_need_six_digits() {
        assert_eq!(Rgb::from_code(" #C00000 "), Some(RED));
        assert_eq!(Rgb::from_code("c00000"), Some(RED));
        for wrong in ["", "#c00", "#c000000", "#+c0000", "#ж00000"] {
            assert_eq!(Rgb::from_code(wrong), None, "{wrong}");
        }
        assert_eq!(Rgb(0x1f).code(), "#00001f");
    }
}
