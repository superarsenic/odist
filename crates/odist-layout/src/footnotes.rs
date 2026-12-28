use crate::document_layout::DocumentLayout;
use crate::markers::{ink_end, without_underline};
use crate::written::WrittenParagraph;
use odist_core::{CharOffset, Document, Id, Node, NodeKind, NotePlace, Numbers, Position};
use odist_scene::{Point, Rectangle};
use odist_text::{LayoutStyle, LineSpacing, ObjectBox, ParagraphLayout, TextAlignment, Typesetter};
use std::sync::Arc;

pub(crate) const NOTES_GAP: f32 = 28.0;
const RULE_SHARE: f32 = 0.3;
const RULE_THICKNESS: f32 = 1.0;
const MARK_SIZE: f32 = 0.62;
const MARK_RISE: f32 = 0.33;
const MARK_MARGIN: f32 = 0.05;
const CLICK_MARGIN: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NoteMark {
    pub(crate) note: Id,
    pub(crate) number: u32,
    pub(crate) offset: CharOffset,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counted {
    pub(crate) in_list: Option<u32>,
    pub(crate) of_note: Option<u32>,
    pub(crate) marks: Vec<NoteMark>,
}

impl Counted {
    pub(crate) fn of(document: &Document, numbers: &Numbers, node: &Node) -> Self {
        Self {
            in_list: numbers.list_number(node.id),
            of_note: numbers.footnote_starting_at(document, node.id),
            marks: marks_in(node, numbers),
        }
    }

    pub(crate) fn number_at(&self, offset: CharOffset) -> Option<u32> {
        let marks = self.marks.iter();
        let mut at_offset = marks.filter(|mark| mark.offset == offset);
        at_offset.next().map(|mark| mark.number)
    }
}

pub(crate) fn holds_marks(node: &Node) -> bool {
    let runs = node.text().map_or(&[][..], |text| text.runs());
    runs.iter().any(|run| run.marks.object.is_some())
}

fn marks_in(node: &Node, numbers: &Numbers) -> Vec<NoteMark> {
    let mut marks = Vec::new();
    let mut start = 0;
    for run in node.text().map_or(&[][..], |text| text.runs()) {
        let end = start + run.length;
        let object = run.marks.object.as_ref();
        if let Some(note) = object.and_then(|object| object.footnote())
            && let Some(number) = numbers.footnote(note)
        {
            marks.extend((start..end).map(|offset| NoteMark {
                note,
                number,
                offset: CharOffset(offset),
            }));
        }
        start = end;
    }
    marks
}

pub(crate) fn write_mark(
    typesetter: &mut Typesetter,
    style: &LayoutStyle,
    number: u32,
    em: f32,
) -> (Arc<ParagraphLayout>, ObjectBox) {
    let style = LayoutStyle {
        size: MARK_SIZE * em,
        line_spacing: LineSpacing::default(),
        alignment: TextAlignment::Start,
        first_line_indent: 0.0,
        look: without_underline(style.look),
        ..style.clone()
    };
    let label = typesetter.lay_out(&number.to_string(), &style, &[], None);
    let line = label.lines().first();
    let boxed = ObjectBox {
        width: line.and_then(ink_end).unwrap_or(0.0) + MARK_MARGIN * em,
        ascent: line.map_or(0.0, |line| line.baseline) + MARK_RISE * em,
        descent: 0.0,
    };
    (Arc::new(label), boxed)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct NotesRule {
    pub(crate) left: f32,
    pub(crate) top: f64,
    pub(crate) width: f32,
}

impl DocumentLayout {
    pub fn set_note_place(&mut self, place: NotePlace) {
        if self.note_place == place {
            return;
        }
        self.note_place = place;
        if self.sheet.paper().is_some() {
            self.blocks.flow_in_pages(true, place);
            self.lay_out_everything_again();
        }
    }

    pub fn note_place(&self) -> NotePlace {
        self.note_place
    }

    pub(crate) fn notes_rules(&self) -> Vec<NotesRule> {
        let middle = f64::from(NOTES_GAP) / 2.0;
        let rule = |(left, top): (f32, f64)| NotesRule {
            left,
            top,
            width: self.settings.columns.width(1) * RULE_SHARE,
        };
        let (Some(paper), Some(flow)) = (self.sheet.paper(), self.blocks.flow()) else {
            let top = self.notes().and_then(|notes| self.blocks.top_of(notes));
            let top = top.map(|top| self.sheet.top_margin() + top + middle);
            return top.map(|top| rule((0.0, top))).into_iter().collect();
        };
        if self.note_place == NotePlace::FootOfPage {
            let tops = self.visible_pages().filter_map(|page| {
                let top = flow.top_of_notes(page)?;
                let place = paper.text_top(page) + f64::from(top) - middle;
                (top >= NOTES_GAP).then(|| (paper.page_left(page), place))
            });
            return tops.map(rule).collect();
        }
        let place = self.notes().and_then(|notes| self.start_on_paper(notes));
        let rule = place.map(|start| NotesRule {
            left: start.x,
            top: start.top + middle,
            width: start.width * RULE_SHARE,
        });
        rule.into_iter().collect()
    }

    fn notes(&self) -> Option<Id> {
        let last = self.blocks.items().children().last();
        last.copied()
            .filter(|id| self.blocks.is_kind(*id, &NodeKind::Notes))
    }

    pub fn notes_rule_areas(&self) -> Vec<Rectangle> {
        let rules = self.notes_rules().into_iter();
        let seen = rules.map(|rule| {
            let top = (rule.top - self.top) as f32;
            Rectangle::new(rule.left, top, rule.width, RULE_THICKNESS)
        });
        seen.collect()
    }

    pub fn footnote_mark_area(&mut self, position: Position) -> Option<Rectangle> {
        let written = self.paragraph(position.node)?;
        let object = written.object_at(position.offset)?;
        object.kind.note()?;
        self.object_area(&written, position.node, object)
    }

    pub fn footnote_mark_at(&mut self, point: Point) -> Option<Id> {
        let node = self.hit_test(point)?.node;
        let written = self.paragraph(node)?;
        let mut marks = written.objects().iter().filter_map(|object| {
            let note = object.kind.note()?;
            Some((note, self.object_area(&written, node, object)?))
        });
        marks
            .find(|(_, area)| area.contains(point))
            .map(|(note, _)| note)
    }

    pub fn footnote_number_area(&mut self, paragraph: Id) -> Option<Rectangle> {
        let written = self.paragraph(paragraph)?;
        let area = written.place(written.note_number()?.area);
        self.area_beside_first_line(paragraph, area)
    }

    pub fn footnote_number_at(&mut self, point: Point) -> Option<Id> {
        let node = self.hit_test(point)?.node;
        let area = self.footnote_number_area(node)?;
        let around = Rectangle {
            x: area.x - CLICK_MARGIN,
            width: area.width + 2.0 * CLICK_MARGIN,
            ..area
        };
        let note = self.document.footnote_holding(node);
        note.filter(|_| around.contains(point))
    }

    fn object_area(
        &self,
        written: &WrittenParagraph,
        node: Id,
        object: &crate::written::WrittenObject,
    ) -> Option<Rectangle> {
        self.area_on_line(written, node, object.line, object.area)
    }

    pub(crate) fn area_on_line(
        &self,
        written: &WrittenParagraph,
        node: Id,
        line: usize,
        area: Rectangle,
    ) -> Option<Rectangle> {
        let area = written.place(area);
        let place = self.line_place(node, line)?;
        Some(Rectangle {
            x: place.x + self.blocks.left_of(node) + area.x,
            y: (place.text_top + f64::from(area.y) - self.top) as f32,
            ..area
        })
    }
}
