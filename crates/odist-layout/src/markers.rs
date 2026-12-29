use crate::document_layout::DocumentLayout;
use crate::places::Shown;
use crate::written::WrittenParagraph;
use odist_core::{Id, ListItem, ListKind, Look};
use odist_scene::{Point, Rectangle};
use odist_text::{LayoutLine, LayoutStyle, ParagraphLayout, TextAlignment, Typesetter};

const GAP: f32 = 0.45;
const BOX_SIDE: f32 = 0.8;
const BOX_DESCENT: f32 = 0.08;
const BOX_LINE: f32 = 0.07;
const THINNEST_BOX_LINE: f32 = 1.0;
const CLICK_MARGIN: f32 = 4.0;
const RING: &str = "◦";
const RING_SIZE: f32 = 1.25;
const MIDDLE_OF_BULLETS: f32 = 0.36;
const TICK_SIZE: f32 = 0.8;
const TICK_RISE: f32 = 0.13;
const TICK: &str = "\u{2713}";

#[derive(Debug)]
pub(crate) enum Sign {
    Label(ParagraphLayout),
    TaskBox { line: f32, tick: Option<Tick> },
}

#[derive(Debug)]
pub(crate) struct Tick {
    pub(crate) layout: ParagraphLayout,
    pub(crate) place: Point,
}

const DOTS: &str = " .";
const FEWEST_DOTS: f32 = 2.0;

#[derive(Debug)]
pub(crate) struct Marker {
    pub(crate) sign: Sign,
    pub(crate) area: Rectangle,
}

impl Marker {
    pub(crate) fn of_note(
        text: &ParagraphLayout,
        typesetter: &mut Typesetter,
        style: &LayoutStyle,
        (number, further_out): (u32, f32),
    ) -> Option<Self> {
        let style = LayoutStyle {
            alignment: TextAlignment::Start,
            first_line_indent: 0.0,
            look: without_underline(style.look),
            ..style.clone()
        };
        let first = text.lines().first()?;
        let label = typesetter.lay_out(&number.to_string(), &style, &[], None);
        let line = label.lines().first()?;
        let width = ink_end(line).unwrap_or(0.0);
        let gap = GAP * style.size + further_out;
        let x = if text.is_right_to_left() {
            ink_end(first).unwrap_or(text.caret(first.start).x) + gap
        } else {
            let start = first.runs.first().map(|run| run.x);
            start.unwrap_or(text.caret(first.start).x) - gap - width
        };
        let area = Rectangle::new(x, first.baseline - line.baseline, width, line.height);
        Some(Self {
            sign: Sign::Label(label),
            area,
        })
    }

    pub(crate) fn of_page(
        text: &ParagraphLayout,
        typesetter: &mut Typesetter,
        style: &LayoutStyle,
        (number, last_line): (&str, usize),
        ((left, right), starts_right): ((f32, f32), bool),
    ) -> Vec<Self> {
        let style = LayoutStyle {
            alignment: TextAlignment::Start,
            first_line_indent: 0.0,
            look: without_underline(style.look),
            ..style.clone()
        };
        let Some(line) = text.lines().get(last_line) else {
            return Vec::new();
        };
        let mut label = |text: &str| {
            let layout = typesetter.lay_out(text, &style, &[], None);
            let first = layout.lines().first()?;
            let (width, baseline, height) = (ink_end(first)?, first.baseline, first.height);
            let place = move |x: f32| Rectangle::new(x, line.baseline - baseline, width, height);
            Some((layout, width, place))
        };
        let Some((number, width, place)) = label(number) else {
            return Vec::new();
        };
        let gap = GAP * style.size;
        let number_at = if starts_right { left } else { right - width };
        let mut markers = vec![Self {
            sign: Sign::Label(number),
            area: place(number_at),
        }];
        let (from, to) = if starts_right {
            let start = line.runs.first().map_or(right, |run| run.x);
            (left + width + gap, start - gap)
        } else {
            (ink_end(line).unwrap_or(left) + gap, right - width - gap)
        };
        let Some((_, ten_dots, _)) = label(&DOTS.repeat(10)) else {
            return markers;
        };
        let count = ((to - from) * 10.0 / ten_dots).floor();
        if count >= FEWEST_DOTS
            && let Some((dots, width, place)) = label(&DOTS.repeat(count as usize))
        {
            let x = if starts_right { from } else { to - width };
            let dots = Self {
                sign: Sign::Label(dots),
                area: place(x),
            };
            markers.insert(0, dots);
        }
        markers
    }

    pub(crate) fn beside(
        text: &ParagraphLayout,
        typesetter: &mut Typesetter,
        style: &LayoutStyle,
        (item, number): (ListItem, Option<u32>),
    ) -> Option<Self> {
        let style = LayoutStyle {
            alignment: TextAlignment::Start,
            first_line_indent: 0.0,
            look: without_underline(style.look),
            ..style.clone()
        };
        let first = text.lines().first()?;
        let placed = |y: f32, width: f32, height: f32| {
            let gap = GAP * style.size;
            let x = if text.is_right_to_left() {
                ink_end(first).unwrap_or(text.caret(first.start).x) + gap
            } else {
                let start = first.runs.first().map(|run| run.x);
                start.unwrap_or(text.caret(first.start).x) - gap - width
            };
            Rectangle::new(x, y, width, height)
        };
        if item.kind == ListKind::Task {
            let side = BOX_SIDE * style.size;
            let top = first.baseline + BOX_DESCENT * style.size - side;
            let area = placed(top, side, side);
            let line = (BOX_LINE * style.size).max(THINNEST_BOX_LINE);
            let tick = item.checked.then(|| {
                let tick = LayoutStyle {
                    size: TICK_SIZE * style.size,
                    ..style.clone()
                };
                let layout = typesetter.lay_out(TICK, &tick, &[], None);
                Tick::in_box(layout, area, TICK_RISE * style.size)
            });
            return Some(Self {
                sign: Sign::TaskBox { line, tick },
                area,
            });
        }
        let label = item.label(number);
        if label.is_empty() {
            return None;
        }
        let scale = if label == RING { RING_SIZE } else { 1.0 };
        let sized = LayoutStyle {
            size: scale * style.size,
            ..style.clone()
        };
        let lowered = MIDDLE_OF_BULLETS * (sized.size - style.size);
        let label = typesetter.lay_out(&label, &sized, &[], None);
        let line = label.lines().first()?;
        let width = ink_end(line).unwrap_or(0.0);
        let area = placed(first.baseline + lowered - line.baseline, width, line.height);
        Some(Self {
            sign: Sign::Label(label),
            area,
        })
    }
}

impl Tick {
    fn in_box(layout: ParagraphLayout, area: Rectangle, above_bottom: f32) -> Self {
        let line = layout.lines().first();
        let (width, baseline) = line.map_or((0.0, 0.0), |line| {
            (ink_end(line).unwrap_or(0.0), line.baseline)
        });
        let place = Point {
            x: area.x + (area.width - width) / 2.0,
            y: area.bottom() - above_bottom - baseline,
        };
        Self { layout, place }
    }
}

pub(crate) fn ink_end(line: &LayoutLine) -> Option<f32> {
    line.runs.last().map(|run| run.x + run.width)
}

pub(crate) fn without_underline(look: Look) -> Look {
    [Look::BOLD, Look::ITALIC, Look::ALL_CAPS, Look::SMALL_CAPS]
        .into_iter()
        .filter(|flag| look.contains(*flag))
        .fold(Look::default(), |all, flag| all | flag)
}

impl Shown {
    pub(crate) fn leading_markers(&self) -> impl Iterator<Item = (&Marker, Rectangle)> {
        let markers = [self.written.marker(), self.written.note_number()];
        let markers = markers.into_iter().flatten();
        markers
            .filter(|_| self.lines.start == 0)
            .map(|marker| (marker, self.place(marker.area)))
    }

    pub(crate) fn page_numbers(&self) -> impl Iterator<Item = (&Marker, Rectangle)> {
        let entries = self.written.contents().into_iter();
        let entries = entries.flat_map(|contents| &contents.entries);
        let shown = entries.filter(|entry| {
            let last = entry.lines.end.checked_sub(1);
            last.is_some_and(|line| self.lines.contains(&line))
        });
        shown
            .flat_map(|entry| &entry.page_number)
            .map(|marker| (marker, self.place(marker.area)))
    }
}

impl DocumentLayout {
    pub fn marker_area(&mut self, paragraph: Id) -> Option<Rectangle> {
        let written = self.paragraph(paragraph)?;
        self.area_beside_first_line(paragraph, marker_in(&written)?)
    }

    pub(crate) fn area_beside_first_line(
        &self,
        paragraph: Id,
        inside: Rectangle,
    ) -> Option<Rectangle> {
        let place = self.line_place(paragraph, 0)?;
        let top = place.text_top + f64::from(inside.y) - self.top;
        Some(Rectangle {
            x: place.x + self.blocks.left_of(paragraph) + inside.x,
            y: top as f32,
            ..inside
        })
    }

    pub fn task_at(&mut self, point: Point) -> Option<Id> {
        let node = self.hit_test(point)?.node;
        let item = self.document.node(node)?.list()?;
        let area = self
            .marker_area(node)
            .filter(|_| item.kind == ListKind::Task)?;
        let around = Rectangle::new(
            area.x - CLICK_MARGIN,
            area.y - CLICK_MARGIN,
            area.width + 2.0 * CLICK_MARGIN,
            area.height + 2.0 * CLICK_MARGIN,
        );
        around.contains(point).then_some(node)
    }
}

fn marker_in(written: &WrittenParagraph) -> Option<Rectangle> {
    Some(written.place(written.marker()?.area))
}
