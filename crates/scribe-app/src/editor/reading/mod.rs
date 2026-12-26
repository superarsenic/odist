mod area;
mod pieces;

use super::page::Page;
use area::{Area, centre_of};
use gpui::A11ySubtreeBuilder;
use gpui::accesskit::{Node, NodeId, Rect, Role, TextDirection, TextPosition, TextSelection};
use pieces::{Described, Piece, pieces_of};
use scribe_core::{
    CharOffset, Id, NodeKind, Picture, Position, ResolvedStyles, Selection, StyleRef, Text,
};
use scribe_layout::{WrittenParagraph, custom_block_label};
use scribe_scene::{Point, Rectangle};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

const HORIZONTAL_LINE: &str = "Horizontal line";
const PARAGRAPHS_AHEAD: usize = 150;
const CHARACTERS_AHEAD_PER_FRAME: u32 = 3000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Places {
    InPieces,
    CountedFromStart,
}

impl Places {
    pub const OF_THIS_SYSTEM: Self = if cfg!(target_os = "linux") {
        Self::CountedFromStart
    } else {
        Self::InPieces
    };
}

pub struct Reader {
    places: Places,
    area: Option<Area>,
    revision: u64,
    known: HashMap<Id, Arc<ReadParagraph>>,
}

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

#[derive(Default)]
pub struct Reading {
    paragraphs: Vec<Shown>,
    selection: Option<TextSelection>,
    is_unfinished: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnScreen {
    pub origin: Point,
    pub scale: f32,
}

impl Reader {
    pub fn new(places: Places) -> Self {
        Self {
            places,
            area: None,
            revision: 0,
            known: HashMap::new(),
        }
    }

    pub fn read(&mut self, page: &mut Page) -> Reading {
        let centre = centre_of(page);
        let area = self.next_area(page, centre);
        let left = self.area.replace(area).filter(|left| *left != area);
        if left.is_some() && self.places == Places::CountedFromStart {
            return Reading {
                is_unfinished: true,
                ..Reading::default()
            };
        }
        let range = area.range(page.document()).unwrap_or_default();
        let paragraphs = range
            .clone()
            .filter_map(|index| {
                let (id, read) = self.paragraph(page, index)?;
                Some(Shown {
                    id,
                    heading: heading_level(page, id),
                    areas: line_areas(page, id, &read),
                    read,
                })
            })
            .collect();
        let mut reading = Reading {
            paragraphs,
            selection: None,
            is_unfinished: self.prepare_ahead(page, &range),
        };
        reading.selection = reading.selection_of(page);
        reading
    }

    fn next_area(&mut self, page: &Page, centre: usize) -> Area {
        let document = page.document();
        let is_edited = std::mem::replace(&mut self.revision, page.revision()) != page.revision();
        let area = self
            .area
            .filter(|area| !is_edited || !area.is_long(document));
        if let Some(area) = area.filter(|area| area.serves(document, centre)) {
            return area;
        }
        let grown = area
            .filter(|_| self.places == Places::CountedFromStart)
            .and_then(|area| area.grown(document, centre));
        grown.unwrap_or_else(|| Area::around(document, centre))
    }

    fn prepare_ahead(&mut self, page: &mut Page, area: &Range<usize>) -> bool {
        let count = page.document().block_count();
        let near =
            area.start.saturating_sub(PARAGRAPHS_AHEAD)..(area.end + PARAGRAPHS_AHEAD).min(count);
        self.known.retain(|id, _| {
            let index = page.document().block_index(*id);
            index.is_some_and(|index| near.contains(&index))
        });
        let mut characters = 0;
        for index in (area.end..near.end).chain((near.start..area.start).rev()) {
            let is_known = page
                .document()
                .block_at(index)
                .is_some_and(|block| self.known.contains_key(&block.id));
            if is_known {
                continue;
            }
            if characters >= CHARACTERS_AHEAD_PER_FRAME {
                return true;
            }
            if let Some((_, read)) = self.paragraph(page, index) {
                characters += read.written.layout().len().0;
            }
        }
        false
    }

    fn paragraph(&mut self, page: &mut Page, index: usize) -> Option<(Id, Arc<ReadParagraph>)> {
        let id = page.document().block_at(index)?.id;
        let is_followed = index + 1 < page.document().block_count();
        let read = read_paragraph(page, self.known.remove(&id), id, is_followed)?;
        self.known.insert(id, Arc::clone(&read));
        Some((id, read))
    }
}

impl Reading {
    pub fn is_unfinished(&self) -> bool {
        self.is_unfinished
    }

    fn selection_of(&self, page: &Page) -> Option<TextSelection> {
        let Selection { anchor, caret } = page.selection();
        if !self.paragraphs.iter().any(|shown| shown.id == caret.node) {
            return None;
        }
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
        let label = page
            .document()
            .node(id)
            .and_then(|node| custom_block_label(node).or_else(|| description_of(node)));
        Arc::new(ReadParagraph {
            pieces: match label {
                Some(label) => vec![Piece::of_label(&label, is_followed)],
                None => pieces_of(
                    written.layout(),
                    &objects_in(page, id, &written),
                    is_followed,
                ),
            },
            written,
            is_followed,
        })
    }))
}

fn description_of(node: &scribe_core::Node) -> Option<String> {
    if node.kind == NodeKind::HorizontalLine {
        return Some(HORIZONTAL_LINE.to_owned());
    }
    let description = Picture::of_block(node)?.description;
    (!description.is_empty()).then_some(description)
}

fn objects_in(page: &Page, id: Id, written: &WrittenParagraph) -> Described {
    let text = page.document().node(id).and_then(|node| node.text());
    let mut offset = 0;
    let mut described = Described::new();
    for run in text.map_or(&[][..], Text::runs) {
        let covered = offset..offset + run.length;
        offset += run.length;
        let object = run.marks.object.as_deref();
        let description = object.and_then(|object| {
            let number = |note| page.layout().numbers().footnote(note);
            object.footnote().and_then(number).map_or_else(
                || Some(Picture::of_object(object)?.description),
                |number| Some(format!("footnote {number}")),
            )
        });
        if let Some(description) = description.filter(|text| !text.is_empty()) {
            let places = covered.map(|place| written.shown_offset(CharOffset(place)));
            described.extend(places.map(|place| (place, description.clone())));
        }
    }
    described
}

fn line_areas(page: &mut Page, id: Id, read: &ReadParagraph) -> Vec<Rectangle> {
    let lines = 0..read.written.layout().lines().len();
    lines
        .filter_map(|line| page.layout_mut().line_area(id, line))
        .map(|line| line.area)
        .collect()
}

fn heading_level(page: &Page, id: Id) -> Option<usize> {
    level_of(page.styles(), page.document().node(id)?.style)
}

fn level_of(styles: &ResolvedStyles, style: StyleRef) -> Option<usize> {
    match styles.built_in_base(style) {
        StyleRef::Title => Some(1),
        base => Some(usize::from(base.heading_level())).filter(|level| *level > 0),
    }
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
    use super::area::PARAGRAPHS_IN_AREA;
    use super::{Places, Reader, Reading, level_of, piece_id};
    use crate::editor::{EditorCommand, EditorView, Page};
    use gpui::accesskit::{ActionData, TextPosition, TextSelection};
    use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
    use scribe_core::{
        CharOffset, Content, Document, DocumentParts, Id, Node, NodeKind, Position, Selection,
        StyleRef, StyleSheet, Text,
    };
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
        Reader::new(Places::InPieces).read(page)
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
    fn an_empty_block_of_an_unknown_kind_is_read_by_its_label() {
        let unknown = NodeKind::Unknown("acme.ttrpg/portrait".into());
        let nodes = vec![
            Node::paragraph(Text::plain("one")),
            Node::new(unknown, Content::Text(Text::plain(""))),
        ];
        let id = nodes[1].id;
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        let document = Document::from_parts(parts).unwrap();
        let mut page = Page::new(document, Typesetter::with_bundled_fonts());
        let position = Position::new(id, 0);
        page.select(Selection::at(position));
        let reading = read(&mut page);
        assert_eq!(
            reading.paragraphs[1].read.pieces[0].text,
            "portrait (acme.ttrpg)"
        );
        let shown = reading.selection.unwrap();
        assert_eq!(reading.position(&shown.focus), Some(position));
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

    fn shown(reading: &Reading) -> Vec<Id> {
        reading.paragraphs.iter().map(|shown| shown.id).collect()
    }

    fn finish(reader: &mut Reader, page: &mut Page) -> Reading {
        loop {
            let reading = reader.read(page);
            if !reading.is_unfinished() {
                return reading;
            }
        }
    }

    #[test]
    fn a_short_chapter_is_read_as_a_whole() {
        let (mut page, ids) = page(&vec!["river"; PARAGRAPHS_IN_AREA]);
        for caret in [0, PARAGRAPHS_IN_AREA - 1] {
            page.select(Selection::at(Position::new(ids[caret], 0)));
            assert_eq!(shown(&read(&mut page)), ids);
        }
    }

    #[test]
    fn a_long_chapter_is_read_around_the_caret() {
        let (mut page, ids) = page(&vec!["river"; 1000]);
        let mut reader = Reader::new(Places::InPieces);
        for (caret, area) in [
            (0, 0..300),
            (199, 0..300),
            (200, 50..350),
            (150, 50..350),
            (149, 0..300),
            (999, 700..1000),
        ] {
            page.select(Selection::at(Position::new(ids[caret], 3)));
            let reading = reader.read(&mut page);
            assert_eq!(shown(&reading), ids[area]);
            let focus = reading.selection.unwrap().focus;
            assert_eq!(reading.position(&focus), Some(page.selection().caret));
        }
    }

    #[test]
    fn the_area_stays_one_piece_and_follows_the_view() {
        let (mut page, ids) = page(&vec!["river"; 1000]);
        let mut reader = Reader::new(Places::InPieces);
        reader.read(&mut page);
        let end = page.layout().content_height();
        page.layout_mut().scroll_to(end);
        let reading = reader.read(&mut page);
        assert_eq!(shown(&reading), ids[700..]);
        assert_eq!(reading.selection, None);
        page.layout_mut().scroll_to(0.0);
        let reading = reader.read(&mut page);
        assert_eq!(shown(&reading), ids[..300]);
        assert!(reading.selection.is_some());
    }

    #[test]
    fn reading_line_by_line_reaches_the_end() {
        let (mut page, ids) = page(&vec!["The river ran straight through the city."; 1000]);
        let mut reader = Reader::new(Places::InPieces);
        for pair in ids.windows(2) {
            page.layout_mut()
                .reveal(Position::new(pair[0], 0), 0.0, 0.0);
            let area = shown(&reader.read(&mut page));
            assert!(area.contains(&pair[1]));
        }
        assert_eq!(page.selection().caret, Position::new(ids[0], 0));
    }

    #[test]
    fn a_new_paragraph_leaves_the_ends_of_the_area_alone() {
        let (mut page, ids) = page(&vec!["river"; 1000]);
        let mut reader = Reader::new(Places::InPieces);
        page.select(Selection::at(Position::new(ids[500], 2)));
        let before = shown(&reader.read(&mut page));
        page.run(EditorCommand::BreakParagraph).unwrap();
        let after = shown(&reader.read(&mut page));
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!((after[0], after.last()), (before[0], before.last()));
    }

    #[test]
    fn a_selection_that_starts_outside_the_area_is_shortened() {
        let (mut page, ids) = page(&vec!["river"; 1000]);
        page.select(Selection {
            anchor: Position::new(ids[0], 2),
            caret: Position::new(ids[600], 3),
        });
        let selection = read(&mut page).selection.unwrap();
        assert_eq!(selection.anchor.node, piece_id(ids[450], 0));
        assert_eq!(selection.anchor.character_index, 0);
        assert_eq!(selection.focus.node, piece_id(ids[600], 0));
        assert_eq!(selection.focus.character_index, 3);
    }

    #[test]
    fn one_empty_frame_stands_between_two_areas_where_texts_are_compared() {
        let (mut page, ids) = page(&vec!["river"; 1000]);
        let mut reader = Reader::new(Places::CountedFromStart);
        assert_eq!(shown(&reader.read(&mut page)), ids[..300]);
        page.select(Selection::at(Position::new(ids[600], 0)));
        let between = reader.read(&mut page);
        assert!(between.paragraphs.is_empty() && between.is_unfinished());
        assert_eq!(shown(&reader.read(&mut page)), ids[450..750]);
    }

    #[test]
    fn counted_places_stay_while_reading_goes_forward() {
        let (mut page, ids) = page(&vec!["river"; 1000]);
        let mut reader = Reader::new(Places::CountedFromStart);
        for id in &ids {
            page.select(Selection::at(Position::new(*id, 0)));
            let reading = finish(&mut reader, &mut page);
            assert_eq!(reading.paragraphs[0].id, ids[0]);
            assert!(reading.selection.is_some());
        }
        page.write(None, "!").unwrap();
        assert_eq!(shown(&finish(&mut reader, &mut page)), ids[700..]);
    }

    #[test]
    fn the_next_paragraphs_are_prepared_over_several_frames() {
        let long = "The river ran straight through the city. ".repeat(10);
        let (mut page, ids) = page(&vec![long.as_str(); 1000]);
        let mut reader = Reader::new(Places::InPieces);
        assert!(reader.read(&mut page).is_unfinished());
        assert!(reader.known.len() < 320);
        finish(&mut reader, &mut page);
        assert_eq!(reader.known.len(), 450);
        assert!(reader.known.contains_key(&ids[449]));
    }

    #[test]
    fn own_styles_count_as_the_heading_they_are_based_on() {
        let mut sheet = StyleSheet::default();
        let [verse, label] = [StyleRef::Heading(2), StyleRef::Caption].map(|base| {
            let own = StyleRef::Custom(Id::generate());
            assert!(sheet.change(|styles| styles.paragraphs.add(own, "Own", Some(base))));
            own
        });
        let styles = sheet.resolved();
        assert_eq!(level_of(styles, verse), Some(2));
        assert_eq!(level_of(styles, label), None);
        assert_eq!(level_of(styles, StyleRef::Title), Some(1));
        assert_eq!(level_of(styles, StyleRef::Body), None);
    }

    #[test]
    fn unchanged_paragraphs_are_not_read_again() {
        let (mut page, ids) = page(&["one", "two"]);
        let mut reader = Reader::new(Places::InPieces);
        let first = reader.read(&mut page);
        page.select(Selection::at(Position::new(ids[1], 3)));
        page.write(None, "!").unwrap();
        let second = reader.read(&mut page);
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
