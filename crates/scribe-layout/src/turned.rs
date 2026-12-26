use crate::blocks::Blocks;
use crate::grid::share_above;
use crate::picture::{Picture, is_picture, line_of_body_text, tallest_in_text};
use crate::units::layout_units;
use crate::written::{Room, Source, UNWRAPPED, WrittenParagraph, text_look};
use scribe_core::{
    Alignment, Id, Node, NodeKind, ResolvedStyles, TextDirection, VerticalAlignment,
};
use scribe_scene::{Point, Rectangle, Turn, TurnedBox};
use scribe_text::Typesetter;

pub(crate) const LONGEST_LINE_WITHOUT_PAGES: f32 = 600.0;
const SHORTEST_LINE: f32 = 8.0;
const LINE_SLACK: f32 = 1.0;
const LINE_GROWTH: f32 = 1.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turning {
    turn: Turn,
    chosen_length: Option<f32>,
    longest: f32,
    alignment: VerticalAlignment,
}

impl Turning {
    pub(crate) fn of(cell: &Node, chosen_height: f32, longest: f32, padding: f32) -> Option<Self> {
        let turn = match cell.text_direction() {
            TextDirection::Across => return None,
            TextDirection::Upwards => Turn::Up,
            TextDirection::Downwards => Turn::Down,
        };
        Some(Self {
            turn,
            chosen_length: (chosen_height > 0.0)
                .then(|| (chosen_height - padding).max(SHORTEST_LINE)),
            longest: (longest - padding).max(SHORTEST_LINE),
            alignment: cell.vertical_alignment(),
        })
    }

    pub(crate) fn estimated_length(&self, written: f32, size: f32) -> f32 {
        written.max(size).min(self.longest)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TurnedText {
    boxed: TurnedBox,
    across: f32,
    thickness: f32,
    share_above: f32,
}

impl TurnedText {
    pub(crate) fn length(&self) -> f32 {
        self.boxed.line_length
    }

    pub(crate) fn turn(&self) -> Turn {
        self.boxed.turn
    }

    pub(crate) fn place(&self, area: Rectangle) -> Rectangle {
        let placed = self.boxed.place(area);
        Rectangle {
            x: placed.x + self.across,
            ..placed
        }
    }

    pub(crate) fn locate(&self, placed: Point) -> Point {
        self.boxed.locate(Point {
            x: placed.x - self.across,
            ..placed
        })
    }

    fn is_reached(&self, x: f32) -> bool {
        if self.boxed.turn == Turn::Up {
            x >= self.across
        } else {
            x <= self.across + self.boxed.height
        }
    }
}

pub(crate) fn write_turned(
    typesetter: &mut Typesetter,
    styles: &ResolvedStyles,
    sources: &[Source<'_>],
    (room, turning): (&Room, &Turning),
) -> Vec<WrittenParagraph> {
    let spaces: Vec<(f32, f32)> = spaces_around(styles, sources, room);
    let mut write_all =
        |length: f32| write_lines(typesetter, styles, sources, (room, length), &spaces);
    let unwrapped = write_all(UNWRAPPED);
    let needed = std::iter::zip(sources, &unwrapped).map(|(source, written)| {
        Picture::of(source.node)
            .map_or_else(|| written.unwrapped_width(), |picture| picture.pixels.width)
    });
    let needed = needed.fold(SHORTEST_LINE, f32::max) + LINE_SLACK;
    let longest = needed.min(turning.longest);
    let mut length = turning
        .chosen_length
        .map_or(longest, |chosen| chosen.min(longest));
    let shortest = turning.chosen_length.unwrap_or(SHORTEST_LINE);
    let mut is_final = false;
    loop {
        let mut written = write_all(length);
        let heights = written.iter().map(|text| text.layout().height());
        let thicknesses: Vec<f32> = std::iter::zip(heights, &spaces)
            .map(|(height, (before, after))| before + height + after)
            .collect();
        let thickness: f32 = thicknesses.iter().sum();
        if !is_final && thickness > room.width && length < longest {
            length = (length * LINE_GROWTH).min(longest);
            continue;
        }
        let filled = length_filled_by(sources, &written, length).max(shortest);
        if !is_final && filled < length {
            length = filled;
            is_final = true;
            continue;
        }
        let spare = (room.width - thickness).max(0.0);
        let mut used = spare * share_above(turning.alignment);
        for (index, text) in written.iter_mut().enumerate() {
            let height = text.layout().height();
            let before = used + spaces[index].0;
            let look = styles.paragraph_of(sources[index].node);
            text.turn(TurnedText {
                boxed: TurnedBox {
                    turn: turning.turn,
                    line_length: length,
                    height,
                },
                across: if turning.turn == Turn::Up {
                    before
                } else {
                    room.width - before - height
                },
                thickness: thicknesses[index],
                share_above: share_of_spare(
                    look.alignment,
                    text.layout().is_right_to_left(),
                    turning.turn,
                ),
            });
            used += thicknesses[index];
        }
        return written;
    }
}

fn length_filled_by(sources: &[Source<'_>], written: &[WrittenParagraph], length: f32) -> f32 {
    if !written.iter().any(|text| !text.objects().is_empty()) {
        return length;
    }
    let filled = std::iter::zip(sources, written).map(|(source, text)| {
        let picture = Picture::of(source.node).zip(text.objects().first());
        picture.map_or_else(
            || text.unwrapped_width() + LINE_SLACK,
            |(picture, shown)| picture.column_for(shown.area.width),
        )
    });
    filled.fold(SHORTEST_LINE, f32::max)
}

fn write_lines(
    typesetter: &mut Typesetter,
    styles: &ResolvedStyles,
    sources: &[Source<'_>],
    (around, length): (&Room, f32),
    spaces: &[(f32, f32)],
) -> Vec<WrittenParagraph> {
    let mut room = Room {
        width: length,
        ..around.clone()
    };
    let shortest = line_of_body_text(styles);
    let in_text = Room {
        tallest_picture: Some(tallest_in_text(styles, around.width)),
        ..room.clone()
    };
    room.tallest_picture = Some(shortest);
    let mut write = |source: &Source<'_>, room: &Room| {
        WrittenParagraph::new(typesetter, styles, source.clone(), room)
    };
    let mut written: Vec<WrittenParagraph> = sources
        .iter()
        .map(|source| {
            write(
                source,
                if is_picture(source.node) {
                    &room
                } else {
                    &in_text
                },
            )
        })
        .collect();
    let pictures = written.iter().filter(|text| text.is_picture()).count();
    if pictures == 0 {
        return written;
    }
    let taken = std::iter::zip(&written, spaces).map(|(text, (before, after))| {
        let height = if text.is_picture() {
            0.0
        } else {
            text.layout().height()
        };
        before + height + after
    });
    let left_over = around.width - taken.sum::<f32>();
    room.tallest_picture = Some((left_over / pictures as f32).max(shortest));
    for (text, source) in written.iter_mut().zip(sources) {
        if text.is_picture() {
            *text = write(source, &room);
        }
    }
    written
}

fn spaces_around(styles: &ResolvedStyles, sources: &[Source<'_>], room: &Room) -> Vec<(f32, f32)> {
    let is_in_list = |index: Option<usize>| {
        let source = index.and_then(|index| sources.get(index));
        source.is_some_and(|source| source.node.list().is_some())
    };
    let last = sources.len().saturating_sub(1);
    let spaces = sources.iter().enumerate().map(|(index, source)| {
        let look = text_look(styles, styles.paragraph_of(source.node), &room.text);
        let continues = |beside: Option<usize>| is_in_list(Some(index)) && is_in_list(beside);
        let space = |length: f64, is_hidden: bool| {
            if is_hidden { 0.0 } else { layout_units(length) }
        };
        (
            space(
                look.space_before,
                index == 0 || continues(index.checked_sub(1)),
            ),
            space(
                look.space_after,
                index == last || continues(Some(index + 1)),
            ),
        )
    });
    spaces.collect()
}

fn share_of_spare(alignment: Alignment, right_to_left: bool, turn: Turn) -> f32 {
    if alignment == Alignment::Center {
        return 0.5;
    }
    let is_at_line_end = (alignment == Alignment::End) != right_to_left;
    if is_at_line_end == (turn == Turn::Down) {
        1.0
    } else {
        0.0
    }
}

impl Blocks {
    pub(crate) fn holds_only_text(&self, cell: Id) -> bool {
        self.stack(Some(cell))
            .is_some_and(|stack| stack.children().iter().all(|child| self.is_text(*child)))
    }

    pub(crate) fn turned_cell_of(&self, paragraph: Id) -> Option<Id> {
        self.area_of(paragraph)?.room.turned?;
        self.parent_of(paragraph)
            .filter(|_| self.is_text(paragraph))
    }

    pub(crate) fn is_turned_cell(&self, id: Id) -> bool {
        self.node(id)
            .is_some_and(|node| node.kind == NodeKind::Cell)
            && self
                .area_of(id)
                .is_some_and(|area| area.room.turned.is_some())
    }

    pub(crate) fn turned_text(&self, paragraph: Id) -> Option<&TurnedText> {
        self.written(paragraph)?.turned()
    }

    pub(crate) fn thickness_of_turned(&self, cell: Id) -> f32 {
        let paragraphs = self.stack(Some(cell)).into_iter();
        let paragraphs = paragraphs.flat_map(|stack| stack.children());
        let turned = paragraphs.filter_map(|id| self.turned_text(*id));
        turned.map(|text| text.thickness).sum()
    }

    pub(crate) fn share_above_turned(&self, paragraph: Id) -> f32 {
        self.turned_text(paragraph)
            .map_or(0.0, |turned| turned.share_above)
    }

    pub(crate) fn drop_of_turned(&self, paragraph: Id) -> f64 {
        let share = self.share_above_turned(paragraph);
        if share == 0.0 {
            return 0.0;
        }
        let spare = self
            .turned_cell_of(paragraph)
            .map_or(0.0, |cell| self.spare_of(cell));
        spare * f64::from(share)
    }

    pub(crate) fn turned_at(&self, cell: Id, x: f32) -> Option<(usize, Id)> {
        let paragraphs = self.stack(Some(cell))?.children().iter().copied();
        let is_reached = |id: Id| {
            let inside = x - self.left_of(id);
            self.turned_text(id)
                .is_some_and(|turned| turned.is_reached(inside))
        };
        let mut paragraphs = paragraphs.enumerate();
        let first = paragraphs.next()?;
        let reached = paragraphs.rfind(|(_, id)| is_reached(*id));
        Some(reached.unwrap_or(first))
    }
}
