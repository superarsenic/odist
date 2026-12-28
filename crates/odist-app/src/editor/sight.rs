use gpui::{App, Global};
use odist_layout::{DocumentLayout, Paper, RoomBeside};
use odist_scene::Point;
use odist_workspace::{LARGEST_ZOOM, SMALLEST_ZOOM};

const WIDEST_COLUMN: f32 = 700.0;
const NARROWEST_COLUMN: f32 = 100.0;
const AROUND_PAGES: f32 = 28.0;
const LEAST_IN_SIGHT: f32 = 120.0;
const SAME_ZOOM: f64 = 0.0001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom(pub f64);

impl Global for Zoom {}

impl Default for Zoom {
    fn default() -> Self {
        Self(1.0)
    }
}

impl Zoom {
    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    pub fn is_same(self, other: Self) -> bool {
        (self.0 - other.0).abs() < SAME_ZOOM
    }

    pub fn scale(self) -> f32 {
        self.0 as f32
    }
}

#[derive(Clone, Copy)]
struct Fitted {
    zoom: Zoom,
    former_zoom: Zoom,
    former_side: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Covered {
    pub left: f32,
    pub right: f32,
}

impl Covered {
    fn is_nothing(self) -> bool {
        self.left + self.right == 0.0
    }
}

pub struct Sight {
    width: f32,
    height: f32,
    zoom: Zoom,
    side: Option<f32>,
    furthest_side: f32,
    beyond: f64,
    covered: Covered,
    side_when_uncovered: Option<f32>,
    fitted: Option<Fitted>,
    room: RoomBeside,
}

impl Sight {
    pub fn with_zoom(zoom: Zoom) -> Self {
        Self {
            width: 0.0,
            height: 0.0,
            zoom,
            side: None,
            furthest_side: 0.0,
            beyond: 0.0,
            covered: Covered::default(),
            side_when_uncovered: None,
            fitted: None,
            room: RoomBeside {
                left: AROUND_PAGES,
                right: AROUND_PAGES,
            },
        }
    }

    pub fn leave_room(&mut self, room: RoomBeside) {
        self.room = room;
    }

    pub fn zoom(&self) -> Zoom {
        self.zoom
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        self.width = width;
        self.height = height;
    }

    pub fn layout_height(&self) -> f32 {
        self.height / self.zoom.scale()
    }

    pub fn column_width(&self) -> f32 {
        self.shown_column_width() / self.zoom.scale()
    }

    pub fn gap_between_pages(&self) -> f32 {
        AROUND_PAGES / self.zoom.scale()
    }

    pub fn origin(&self, paper: Option<&Paper>) -> Point {
        let left = self.resting_left(paper) - self.side(paper);
        Point {
            x: left / self.zoom.scale() + paper.map_or(0.0, |paper| paper.margin_left),
            y: -self.beyond as f32,
        }
    }

    fn shown_column_width(&self) -> f32 {
        let widest = (WIDEST_COLUMN * self.zoom.scale()).max(NARROWEST_COLUMN);
        (self.width - self.room.left - self.room.right).clamp(NARROWEST_COLUMN, widest)
    }

    fn sheet_width(&self, paper: Option<&Paper>) -> f32 {
        paper.map_or_else(
            || self.shown_column_width(),
            |paper| paper.row_width() * self.zoom.scale(),
        )
    }

    fn resting_left(&self, paper: Option<&Paper>) -> f32 {
        let sheet = self.sheet_width(paper);
        let centred = ((self.width - sheet) / 2.0).floor();
        let around = self.around_sheet(paper);
        let latest = self.width - self.covered.right - sheet - around.right;
        centred.min(latest).max(self.covered.left + around.left)
    }

    fn around_sheet(&self, paper: Option<&Paper>) -> RoomBeside {
        if paper.is_some() {
            return self.room;
        }
        let beside = self.width - self.shown_column_width();
        if beside >= self.room.left + self.room.right {
            return self.room;
        }
        let beside_column = (beside / 2.0).floor();
        RoomBeside {
            left: beside_column.clamp(0.0, self.room.left),
            right: beside_column.clamp(0.0, self.room.right),
        }
    }

    fn widest_side(&self, paper: Option<&Paper>) -> f32 {
        if paper.is_none() && self.covered.is_nothing() {
            return 0.0;
        }
        let covered = self.covered.left + self.covered.right;
        let around = self.around_sheet(paper);
        let wanted = self.sheet_width(paper) + around.left + around.right + covered;
        (wanted - self.width).max(0.0)
    }

    fn usual_side(&self, paper: Option<&Paper>) -> f32 {
        let text_at_the_edge = paper.map_or(0.0, |paper| paper.margin_left * self.zoom.scale());
        (self.widest_side(paper) / 2.0).min(text_at_the_edge)
    }

    fn side(&self, paper: Option<&Paper>) -> f32 {
        self.side.unwrap_or_else(|| self.usual_side(paper))
    }

    fn move_to_side(&mut self, side: f32, paper: Option<&Paper>) {
        let resting = self.resting_left(paper);
        let furthest_right = (resting - self.width + self.covered.right + LEAST_IN_SIGHT).min(0.0);
        let furthest_left =
            (resting + self.sheet_width(paper) - self.covered.left - LEAST_IN_SIGHT)
                .max(self.widest_side(paper))
                .max(furthest_right);
        self.side = Some(side.clamp(furthest_right, furthest_left));
    }

    pub fn settle(&mut self, paper: Option<&Paper>) {
        let former = self.furthest_side;
        self.furthest_side = self.widest_side(paper);
        let Some(side) = self.side else {
            return;
        };
        let was_dragged_out = side < 0.0 || side > former;
        if was_dragged_out {
            self.move_to_side(side, paper);
        } else if self.furthest_side == 0.0 || former == 0.0 {
            self.side = None;
        } else {
            self.side = Some(side / former * self.furthest_side);
        }
    }

    pub fn set_zoom(&mut self, zoom: Zoom) {
        self.zoom = zoom;
        if self.fitted.is_some_and(|fitted| !fitted.zoom.is_same(zoom)) {
            self.fitted = None;
        }
    }

    pub fn zoom_to_width(&self, paper: Option<&Paper>) -> Zoom {
        let fitting = paper.map_or(1.0, |paper| {
            let covered = self.covered.left + self.covered.right;
            let around = self.room.left + self.room.right;
            f64::from((self.width - covered - around) / paper.row_width())
        });
        Zoom(fitting.clamp(SMALLEST_ZOOM, LARGEST_ZOOM))
    }

    pub fn fit_width_or_go_back(&mut self, paper: Option<&Paper>) -> (Zoom, Option<f32>) {
        if let Some(fitted) = self.fitted.take() {
            return (fitted.former_zoom, fitted.former_side);
        }
        let zoom = self.zoom_to_width(paper);
        if !zoom.is_same(self.zoom) {
            self.fitted = Some(Fitted {
                zoom,
                former_zoom: self.zoom,
                former_side: self.side,
            });
        }
        (zoom, None)
    }

    pub fn put_side(&mut self, side: Option<f32>, paper: Option<&Paper>) {
        match side {
            Some(side) => self.move_to_side(side, paper),
            None => self.side = None,
        }
    }

    pub fn cover(&mut self, covered: Covered, paper: Option<&Paper>) {
        if self.covered.is_nothing() {
            self.side_when_uncovered = self.side;
        }
        self.covered = covered;
        if covered.is_nothing() {
            self.side = self.side_when_uncovered.take();
        }
        if let Some(side) = self.side {
            self.move_to_side(side, paper);
        }
        self.furthest_side = self.widest_side(paper);
    }

    pub fn sideways(&self, paper: Option<&Paper>) -> (f32, f32) {
        (self.side(paper), self.widest_side(paper))
    }

    pub fn covered(&self) -> Covered {
        self.covered
    }

    pub fn centre(&mut self, paper: Option<&Paper>) {
        self.side_when_uncovered = None;
        let furthest = self.widest_side(paper);
        self.side = (furthest > 0.0).then_some(furthest / 2.0);
        self.beyond = 0.0;
    }

    pub fn return_to_ends(&mut self) {
        self.beyond = 0.0;
    }

    pub fn drag(&mut self, x: f32, y: f32, layout: &mut DocumentLayout, paper: Option<&Paper>) {
        self.move_to_side(self.side(paper) - x, paper);
        let reach = f64::from((self.height - LEAST_IN_SIGHT).max(0.0) / self.zoom.scale());
        let top = layout.top() + self.beyond - f64::from(y / self.zoom.scale());
        let top = top.clamp(-reach, furthest_top(layout) + reach);
        self.show_from(top, layout);
    }

    pub fn scroll(&mut self, x: f32, y: f32, layout: &mut DocumentLayout, paper: Option<&Paper>) {
        if x != 0.0 {
            let side = towards_content(self.side(paper), x, self.widest_side(paper));
            self.move_to_side(side, paper);
        }
        let distance = f64::from(y / self.zoom.scale());
        if self.beyond == 0.0 {
            layout.scroll_by(distance);
            return;
        }
        let top = layout.top() + self.beyond;
        let furthest = furthest_top(layout);
        let reached = (top + distance).clamp(top.min(0.0), top.max(furthest));
        self.show_from(reached, layout);
    }

    pub fn keep_place_beyond_ends(&mut self, layout: &mut DocumentLayout) {
        if self.beyond != 0.0 {
            self.show_from(layout.top() + self.beyond, layout);
        }
    }

    fn show_from(&mut self, top: f64, layout: &mut DocumentLayout) {
        let inside = top.clamp(0.0, furthest_top(layout));
        layout.scroll_to(inside);
        self.beyond = top - inside;
    }

    pub fn put_line_at(&mut self, line: f32, place: f32, layout: &mut DocumentLayout) {
        self.show_from(layout.top() + f64::from(line - place), layout);
    }

    pub fn shows_lines_from(&self, top: f32, bottom: f32) -> bool {
        let beyond = self.beyond as f32;
        top - beyond >= 0.0 && bottom - beyond <= self.layout_height()
    }

    pub fn bring_sideways(&mut self, left: f32, right: f32, room: f32, paper: Option<&Paper>) {
        let scale = self.zoom.scale();
        let origin = self.origin(paper).x;
        let free = self.width - self.covered.left - self.covered.right;
        let room = (room * scale).min(free / 4.0).max(0.0);
        let furthest_left = self.covered.left + room;
        let (left, right) = ((origin + left) * scale, (origin + right) * scale);
        let furthest_right = self.width - self.covered.right - room;
        if left < furthest_left {
            self.move_to_side(self.side(paper) + left - furthest_left, paper);
        } else if right > furthest_right {
            self.move_to_side(self.side(paper) + right - furthest_right, paper);
        }
    }
}

fn furthest_top(layout: &DocumentLayout) -> f64 {
    (layout.content_height() - layout.view_height()).max(0.0)
}

fn towards_content(current: f32, change: f32, furthest: f32) -> f32 {
    (current + change).clamp(current.min(0.0), current.max(furthest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use odist_core::PageSetup;
    use odist_layout::Arrangement;

    fn sight(width: f32, zoom: f64) -> Sight {
        let mut sight = Sight::with_zoom(Zoom(zoom));
        sight.resize(width, 600.0);
        sight.settle(Some(&paper()));
        sight
    }

    fn paper() -> Paper {
        Paper::new(&PageSetup::default())
    }

    fn page_left(sight: &Sight) -> f32 {
        let paper = paper();
        (sight.origin(Some(&paper)).x - paper.margin_left) * sight.zoom.scale()
    }

    #[test]
    fn a_page_is_centred_and_a_wide_one_starts_with_its_text() {
        let paper = paper();
        assert_eq!(page_left(&sight(1000.0, 1.0)), {
            ((1000.0 - paper.width) / 2.0).floor()
        });
        let narrow = sight(500.0, 1.0);
        let text_left = narrow.origin(Some(&paper)).x;
        assert!(
            (AROUND_PAGES - 1.0..100.0).contains(&text_left),
            "{text_left}"
        );
    }

    #[test]
    fn a_page_fitted_to_the_width_leaves_the_same_room_on_both_sides() {
        let paper = paper();
        let mut fitted = sight(500.0, 1.0);
        let (zoom, side) = fitted.fit_width_or_go_back(Some(&paper));
        fitted.set_zoom(zoom);
        fitted.put_side(side, Some(&paper));
        fitted.settle(Some(&paper));
        let left = page_left(&fitted);
        let right = left + paper.width * zoom.scale();
        assert!((left - AROUND_PAGES).abs() < 1.0);
        assert!((500.0 - right - AROUND_PAGES).abs() < 1.0);
    }

    #[test]
    fn facing_pages_are_fitted_and_centred_together() {
        let first_is_alone = true;
        let paper = paper().arranged(Arrangement::Facing { first_is_alone });
        let mut fitted = sight(1000.0, 1.0);
        fitted.settle(Some(&paper));
        let (zoom, side) = fitted.fit_width_or_go_back(Some(&paper));
        fitted.set_zoom(zoom);
        fitted.put_side(side, Some(&paper));
        fitted.settle(Some(&paper));
        let text_left = fitted.origin(Some(&paper)).x;
        let left = (text_left - paper.margin_left) * zoom.scale();
        let right = left + paper.row_width() * zoom.scale();
        assert!(paper.row_width() > 2.0 * paper.width);
        assert!((left - AROUND_PAGES).abs() < 1.0);
        assert!((1000.0 - right - AROUND_PAGES).abs() < 1.0);
    }

    #[test]
    fn a_page_moves_only_while_something_covers_it_and_comes_back() {
        let paper = paper();
        let mut roomy = sight(2000.0, 1.0);
        let alone = page_left(&roomy);
        let right = Covered {
            left: 0.0,
            right: 380.0,
        };
        roomy.cover(right, Some(&paper));
        assert_eq!(page_left(&roomy), alone);

        let mut tight = sight(1200.0, 1.0);
        let alone = page_left(&tight);
        tight.cover(right, Some(&paper));
        let end = page_left(&tight) + paper.width;
        assert!(end <= 1200.0 - 380.0 && page_left(&tight) < alone);
        tight.cover(Covered::default(), Some(&paper));
        assert_eq!(page_left(&tight), alone);

        let mut moved = sight(800.0, 2.0);
        moved.put_side(Some(100.0), Some(&paper));
        let before = page_left(&moved);
        moved.cover(right, Some(&paper));
        moved.put_side(Some(400.0), Some(&paper));
        moved.cover(Covered::default(), Some(&paper));
        assert_eq!(page_left(&moved), before);
    }

    #[test]
    fn a_page_is_fitted_between_what_covers_the_view() {
        let paper = paper();
        let mut fitted = sight(1200.0, 1.0);
        let covered = Covered {
            left: 200.0,
            right: 380.0,
        };
        fitted.cover(covered, Some(&paper));
        let (zoom, side) = fitted.fit_width_or_go_back(Some(&paper));
        fitted.set_zoom(zoom);
        fitted.put_side(side, Some(&paper));
        fitted.settle(Some(&paper));
        let left = page_left(&fitted);
        let right = left + paper.width * zoom.scale();
        assert!((left - 200.0 - AROUND_PAGES).abs() < 1.0);
        assert!((1200.0 - 380.0 - right - AROUND_PAGES).abs() < 1.0);
    }

    #[test]
    fn a_page_moved_sideways_keeps_its_share_and_comes_back_when_it_fits() {
        let paper = paper();
        let mut moved = sight(800.0, 2.0);
        let furthest = moved.widest_side(Some(&paper));
        moved.put_side(Some(furthest / 4.0), Some(&paper));
        moved.set_zoom(Zoom(3.0));
        moved.settle(Some(&paper));
        let share = moved.side(Some(&paper)) / moved.widest_side(Some(&paper));
        assert!((share - 0.25).abs() < 0.001);
        moved.set_zoom(Zoom(0.5));
        moved.settle(Some(&paper));
        assert_eq!(page_left(&moved), page_left(&sight(800.0, 0.5)));
    }

    #[test]
    fn a_part_of_the_page_always_stays_in_sight() {
        let paper = paper();
        let mut moved = sight(1000.0, 1.0);
        moved.put_side(Some(9_000.0), Some(&paper));
        let right = page_left(&moved) + paper.width;
        assert!((right - LEAST_IN_SIGHT).abs() < 0.01);
        moved.put_side(Some(-9_000.0), Some(&paper));
        assert!((page_left(&moved) - (1000.0 - LEAST_IN_SIGHT)).abs() < 0.01);
    }

    #[test]
    fn numbers_beside_the_page_have_room_when_it_is_fitted_or_the_window_is_tight() {
        let paper = paper();
        let numbers = RoomBeside {
            left: 68.0,
            right: 28.0,
        };
        let mut fitted = sight(900.0, 1.0);
        fitted.leave_room(numbers);
        fitted.settle(Some(&paper));
        assert!((page_left(&fitted) - numbers.left).abs() < 10.0);
        let (zoom, side) = fitted.fit_width_or_go_back(Some(&paper));
        fitted.set_zoom(zoom);
        fitted.put_side(side, Some(&paper));
        fitted.settle(Some(&paper));
        let left = page_left(&fitted);
        let right = left + paper.width * zoom.scale();
        assert!((left - numbers.left).abs() < 1.0);
        assert!((900.0 - right - numbers.right).abs() < 1.0);
    }

    #[test]
    fn text_without_pages_grows_wider_only_as_far_as_the_window() {
        const SIDE_MARGIN: f32 = 32.0;
        let mut sight = sight(2000.0, 1.0);
        sight.leave_room(RoomBeside {
            left: SIDE_MARGIN,
            right: SIDE_MARGIN,
        });
        assert_eq!(sight.column_width(), WIDEST_COLUMN);
        sight.set_zoom(Zoom(2.0));
        assert_eq!(sight.column_width(), WIDEST_COLUMN);
        sight.set_zoom(Zoom(4.0));
        assert_eq!(sight.column_width(), (2000.0 - 2.0 * SIDE_MARGIN) / 4.0);
    }
}
