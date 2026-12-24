mod pieces;

use super::page::Page;
use gpui::A11ySubtreeBuilder;
use gpui::accesskit::{Node, NodeId, Rect, Role, TextDirection, TextPosition, TextSelection};
use pieces::{Piece, pieces_of};
use scribe_core::{CharOffset, Id, Position, Selection, StyleRef};
use scribe_layout::WrittenParagraph;
use scribe_scene::{Point, Rectangle};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

const PARAGRAPHS_AROUND_CARET: usize = 150;
const PARAGRAPHS_AROUND_VIEW: usize = 50;

#[derive(Default)]
pub struct ReadingCache(HashMap<Id, Arc<ReadParagraph>>);

struct ReadParagraph {
    written: Arc<WrittenParagraph>,
    is_followed: bool,
    pieces: Vec<Piece>,
}

struct Shown {
    id: Id,
    heading: Option<usize>,
    read: Arc<ReadParagraph>,
    areas: Vec<Rectangle>,
}

pub struct Reading {
    paragraphs: Vec<Shown>,
    selection: Option<TextSelection>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnScreen {
    pub origin: Point,
    pub scale: f32,
}

impl Reading {
    pub fn of(page: &mut Page, cache: &mut ReadingCache) -> Self {
        let blocks = blocks_near(page);
        let ids: Vec<Id> = blocks
            .iter()
            .filter_map(|index| page.document().block_at(*index))
            .map(|block| block.id)
            .collect();
        let last = page.document().last_block().map(|block| block.id);
        let mut kept = HashMap::with_capacity(ids.len());
        let paragraphs: Vec<Shown> = ids
            .into_iter()
            .filter_map(|id| {
                let is_followed = Some(id) != last;
                let read = read_paragraph(page, cache.0.remove(&id), id, is_followed)?;
                kept.insert(id, Arc::clone(&read));
                Some(Shown {
                    id,
                    heading: heading_level(page, id),
                    areas: line_areas(page, id, &read),
                    read,
                })
            })
            .collect();
        cache.0 = kept;
        let mut reading = Self {
            paragraphs,
            selection: None,
        };
        reading.selection = reading.selection_of(page);
        reading
    }

    fn selection_of(&self, page: &Page) -> Option<TextSelection> {
        let Selection { anchor, caret } = page.selection();
        if page.composed_text().is_some() {
            let cursor = page.input_text().selected.start;
            let place = self.place(page, caret.node, |_| cursor)?;
            return Some(TextSelection {
                anchor: place,
                focus: place,
            });
        }
        let place = |position: Position| {
            self.place(page, position.node, |written| {
                written.shown_offset(position.offset)
            })
        };
        Some(TextSelection {
            anchor: place(anchor)?,
            focus: place(caret)?,
        })
    }

    fn place(
        &self,
        page: &Page,
        node: Id,
        offset_in: impl Fn(&WrittenParagraph) -> CharOffset,
    ) -> Option<TextPosition> {
        let document = page.document();
        let is_before =
            |shown: &Shown| document.compare_nodes(shown.id, node) == Some(Ordering::Less);
        let following = self.paragraphs.partition_point(is_before);
        let Some(shown) = self.paragraphs.get(following) else {
            let shown = self.paragraphs.last()?;
            let piece = shown.read.pieces.len().checked_sub(1)?;
            return Some(TextPosition {
                node: piece_id(shown.id, piece),
                character_index: shown.read.pieces[piece].character_lengths.len(),
            });
        };
        let offset = if shown.id == node {
            offset_in(&shown.read.written)
        } else {
            CharOffset(0)
        };
        let pieces = &shown.read.pieces;
        let piece = pieces
            .partition_point(|piece| piece.first() <= offset)
            .saturating_sub(1);
        Some(TextPosition {
            node: piece_id(shown.id, piece),
            character_index: pieces.get(piece)?.index_of(offset),
        })
    }

    pub fn position(&self, place: &TextPosition) -> Option<Position> {
        let (index, piece) = self.found(place.node)?;
        let shown = &self.paragraphs[index];
        if piece.is_behind_paragraph(place.character_index)
            && let Some(next) = self.paragraphs.get(index + 1)
        {
            return Some(Position::new(next.id, 0));
        }
        let offset = piece.offset_at(place.character_index);
        Some(Position {
            node: shown.id,
            offset: shown.read.written.document_offset(offset),
        })
    }

    fn found(&self, node: NodeId) -> Option<(usize, &Piece)> {
        self.paragraphs
            .iter()
            .enumerate()
            .find_map(|(index, shown)| {
                let mut pieces = shown.read.pieces.iter().enumerate();
                let found = pieces.find(|(number, _)| piece_id(shown.id, *number) == node);
                found.map(|(_, piece)| (index, piece))
            })
    }

    pub fn starts(&self) -> impl Iterator<Item = (NodeId, Position)> {
        self.paragraphs.iter().flat_map(|shown| {
            let written = &shown.read.written;
            let pieces = shown.read.pieces.iter().enumerate();
            pieces.map(|(number, piece)| {
                let position = Position {
                    node: shown.id,
                    offset: written.document_offset(piece.first()),
                };
                (piece_id(shown.id, number), position)
            })
        })
    }

    pub fn describe(&self, on_screen: OnScreen, tree: &mut A11ySubtreeBuilder) {
        for shown in &self.paragraphs {
            if let Some(level) = shown.heading {
                tree.push_child(heading_id(shown.id), shown.heading_node(level, on_screen));
            }
            for number in 0..shown.read.pieces.len() {
                let id = piece_id(shown.id, number);
                tree.push_child(id, shown.piece_node(number, on_screen));
            }
        }
        if let Some(selection) = self.selection {
            tree.parent_node().set_text_selection(selection);
        }
    }
}

impl Shown {
    fn heading_node(&self, level: usize, on_screen: OnScreen) -> Node {
        let mut node = Node::new(Role::Heading);
        node.set_level(level);
        node.set_label(self.read.written.layout().shown_text());
        if let Some(area) = self.areas.iter().copied().reduce(around) {
            node.set_bounds(on_screen.rect(area));
        }
        node
    }

    fn piece_node(&self, number: usize, on_screen: OnScreen) -> Node {
        let pieces = &self.read.pieces;
        let piece = &pieces[number];
        let mut node = Node::new(Role::TextRun);
        node.set_text_direction(if piece.is_right_to_left {
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        });
        node.set_value(piece.text.as_str());
        node.set_character_lengths(piece.character_lengths.as_slice());
        node.set_word_starts(piece.word_starts.as_slice());
        let scaled =
            |lengths: &[f32]| -> Vec<f32> { lengths.iter().map(|x| x * on_screen.scale).collect() };
        node.set_character_positions(scaled(&piece.positions));
        node.set_character_widths(scaled(&piece.widths));
        if let Some(line) = self.areas.get(piece.line) {
            node.set_bounds(on_screen.rect(Rectangle {
                x: line.x + piece.left,
                width: piece.right - piece.left,
                ..*line
            }));
        }
        let is_on_line = |other: &usize| {
            pieces
                .get(*other)
                .is_some_and(|other| other.line == piece.line)
        };
        if let Some(previous) = number.checked_sub(1).filter(is_on_line) {
            node.set_previous_on_line(piece_id(self.id, previous));
        }
        if let Some(next) = Some(number + 1).filter(is_on_line) {
            node.set_next_on_line(piece_id(self.id, next));
        }
        node
    }
}

impl OnScreen {
    fn rect(&self, area: Rectangle) -> Rect {
        let scaled = |length: f32| f64::from(length) * f64::from(self.scale);
        Rect {
            x0: scaled(self.origin.x + area.x),
            y0: scaled(self.origin.y + area.y),
            x1: scaled(self.origin.x + area.right()),
            y1: scaled(self.origin.y + area.bottom()),
        }
    }
}

fn read_paragraph(
    page: &mut Page,
    known: Option<Arc<ReadParagraph>>,
    id: Id,
    is_followed: bool,
) -> Option<Arc<ReadParagraph>> {
    let written = page.layout_mut().paragraph(id)?;
    let known = known
        .filter(|read| read.is_followed == is_followed && Arc::ptr_eq(&read.written, &written));
    Some(known.unwrap_or_else(|| {
        Arc::new(ReadParagraph {
            pieces: pieces_of(written.layout(), is_followed),
            written,
            is_followed,
        })
    }))
}

fn line_areas(page: &mut Page, id: Id, read: &ReadParagraph) -> Vec<Rectangle> {
    let lines = 0..read.written.layout().lines().len();
    lines
        .filter_map(|line| page.layout_mut().line_area(id, line))
        .map(|line| line.area)
        .collect()
}

fn heading_level(page: &Page, id: Id) -> Option<usize> {
    match page.document().node(id)?.style {
        StyleRef::Title => Some(1),
        style => Some(usize::from(style.heading_level())).filter(|level| *level > 0),
    }
}

fn blocks_near(page: &mut Page) -> BTreeSet<usize> {
    let count = page.document().block_count();
    let caret = page.selection().caret.node;
    let shown = page.layout_mut().hit_test(Point { x: 0.0, y: 0.0 });
    let around = |node: Id, distance: usize| -> Range<usize> {
        let index = page.document().block_index(node).unwrap_or_default();
        index.saturating_sub(distance)..(index + distance).min(count)
    };
    let near_view = shown.map_or(0..0, |place| around(place.node, PARAGRAPHS_AROUND_VIEW));
    around(caret, PARAGRAPHS_AROUND_CARET)
        .chain(near_view)
        .collect()
}

fn around(one: Rectangle, other: Rectangle) -> Rectangle {
    let (left, top) = (one.x.min(other.x), one.y.min(other.y));
    Rectangle::new(
        left,
        top,
        one.right().max(other.right()) - left,
        one.bottom().max(other.bottom()) - top,
    )
}

fn heading_id(id: Id) -> NodeId {
    numbered(("scribe heading", id))
}

fn piece_id(id: Id, number: usize) -> NodeId {
    numbered(("scribe piece", id, number))
}

fn numbered(key: impl Hash) -> NodeId {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    NodeId(hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::{PARAGRAPHS_AROUND_CARET, Reading, ReadingCache, piece_id};
    use crate::editor::{EditorView, Page};
    use gpui::accesskit::{ActionData, TextPosition, TextSelection};
    use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
    use scribe_core::{CharOffset, Document, DocumentParts, Id, Node, Position, Selection, Text};
    use scribe_text::Typesetter;
    use std::sync::Arc;

    fn page(paragraphs: &[&str]) -> (Page, Vec<Id>) {
        let nodes: Vec<Node> = paragraphs
            .iter()
            .map(|text| Node::paragraph(Text::plain(text)))
            .collect();
        let ids = nodes.iter().map(|node| node.id).collect();
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        let document = Document::from_parts(parts).unwrap();
        let mut page = Page::new(document, Typesetter::with_bundled_fonts());
        page.fit(300.0, 400.0);
        (page, ids)
    }

    fn read(page: &mut Page) -> Reading {
        Reading::of(page, &mut ReadingCache::default())
    }

    #[test]
    fn every_caret_place_is_found_again() {
        let long = "The river ran straight through the city. ".repeat(5);
        let (mut page, ids) = page(&[&long, "", "שלום abc"]);
        for id in ids {
            let length = page.document().node(id).unwrap().text().unwrap().len().0;
            for offset in 0..=length {
                let position = Position::new(id, offset);
                page.select(Selection::at(position));
                let reading = read(&mut page);
                let shown = reading.selection.unwrap();
                assert_eq!(shown.anchor, shown.focus);
                assert_eq!(reading.position(&shown.focus), Some(position));
            }
        }
    }

    #[test]
    fn the_place_behind_a_line_break_is_the_next_paragraph() {
        let (mut page, ids) = page(&["one", "two"]);
        let reading = read(&mut page);
        let behind = TextPosition {
            node: piece_id(ids[0], 0),
            character_index: 4,
        };
        assert_eq!(reading.position(&behind), Some(Position::new(ids[1], 0)));
        let unknown = TextPosition {
            node: piece_id(ids[0], 9),
            character_index: 0,
        };
        assert_eq!(reading.position(&unknown), None);
    }

    #[test]
    fn a_long_chapter_is_read_around_the_caret() {
        let (mut page, ids) = page(&vec!["river"; 1000]);
        page.select(Selection {
            anchor: Position::new(ids[0], 2),
            caret: Position::new(ids[600], 3),
        });
        let reading = read(&mut page);
        let shown: Vec<Id> = reading.paragraphs.iter().map(|shown| shown.id).collect();
        assert!(shown.contains(&ids[600 - PARAGRAPHS_AROUND_CARET]));
        assert!(shown.len() < 450);
        let selection = reading.selection.unwrap();
        assert_eq!(selection.focus.node, piece_id(ids[600], 0));
        assert_eq!(selection.focus.character_index, 3);
    }

    #[test]
    fn unchanged_paragraphs_are_not_read_again() {
        let (mut page, ids) = page(&["one", "two"]);
        let mut cache = ReadingCache::default();
        let first = Reading::of(&mut page, &mut cache);
        page.select(Selection::at(Position::new(ids[1], 3)));
        page.write(None, "!").unwrap();
        let second = Reading::of(&mut page, &mut cache);
        let same = |index: usize| {
            Arc::ptr_eq(
                &first.paragraphs[index].read,
                &second.paragraphs[index].read,
            )
        };
        assert_eq!((same(0), same(1)), (true, false));
        assert_eq!(second.paragraphs[1].read.pieces[0].text, "two!");
    }

    fn opened(
        paragraphs: &[&str],
        cx: &mut TestAppContext,
    ) -> (Entity<EditorView>, VisualTestContext, Vec<Id>) {
        cx.update(crate::start::prepare).unwrap();
        let (page, ids) = page(paragraphs);
        let window = cx.open_window(size(px(800.0), px(600.0)), |window, cx| {
            EditorView::new(page, window, cx)
        });
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        (view, cx, ids)
    }

    #[gpui::test]
    fn a_screen_reader_can_select_and_write(cx: &mut TestAppContext) {
        let (view, mut cx, ids) = opened(&["one", "two"], cx);
        let place = |paragraph: usize, character_index| TextPosition {
            node: piece_id(ids[paragraph], 0),
            character_index,
        };
        let asked = [
            ActionData::SetTextSelection(TextSelection {
                anchor: place(0, 1),
                focus: place(1, 2),
            }),
            ActionData::Value("X".into()),
        ];
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.follow_screen_reader(&asked[0], window, cx);
                assert_eq!(view.page().selection().anchor, Position::new(ids[0], 1));
                assert_eq!(view.page().selection().caret, Position::new(ids[1], 2));
                view.follow_screen_reader(&asked[1], window, cx);
                assert_eq!(view.page().document().plain_text(), "oXo");
            });
        });
    }

    #[gpui::test]
    fn a_screen_reader_does_not_disturb_a_composition(cx: &mut TestAppContext) {
        let (view, mut cx, _) = opened(&["one"], cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.page_mut()
                    .compose(None, "かわ", CharOffset(2))
                    .unwrap();
                view.follow_screen_reader(&ActionData::Value("X".into()), window, cx);
                assert_eq!(view.page().composed_text(), Some("かわ"));
            });
        });
    }
}
