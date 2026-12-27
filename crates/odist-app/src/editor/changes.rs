use super::aids::Aids;
use super::comments::Writer;
use super::notice::Notice;
use super::page::Page;
use super::view::{EditorView, color};
use crate::theme::{Theme, author_color};
use gpui::{App, Context, Focusable, Window};
use odist_core::edit::{self, CHANGE, Change};
use odist_core::{AnnotationRole, AnnotationSet, CharOffset, Id, Position, Reviewer, Selection};
use odist_scene::{Fill, Frame, Layer, Rectangle};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

const LINE: f32 = 1.5;
const STRONG_LINE: f32 = 2.5;
const BAR: f32 = 2.0;
const BAR_FROM_TEXT: f32 = 12.0;
const BREAK_WIDTH: f32 = 9.0;
const STRUCK_AT: f32 = 0.58;
const TINT: f32 = 0.16;
const FAR: f32 = -1.0e6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeCommand {
    Track,
    Accept,
    Reject,
    AcceptAll,
    RejectAll,
    Next,
    Previous,
    Show,
}

impl ChangeCommand {
    pub fn called(id: &str) -> Option<Self> {
        match id.strip_prefix("editor.change.")? {
            "track" => Some(Self::Track),
            "accept" => Some(Self::Accept),
            "reject" => Some(Self::Reject),
            "acceptAll" => Some(Self::AcceptAll),
            "rejectAll" => Some(Self::RejectAll),
            "next" => Some(Self::Next),
            "previous" => Some(Self::Previous),
            "show" => Some(Self::Show),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct SeenChanges {
    revision: Option<u64>,
    list: Rc<[Change]>,
    authors: Rc<[Id]>,
}

fn authors_of(changes: &[Change]) -> Rc<[Id]> {
    let mut oldest: Vec<&Change> = changes.iter().collect();
    oldest.sort_by_key(|change| (change.created_ms, change.author));
    let mut authors = Vec::new();
    for change in oldest {
        if !authors.contains(&change.author) {
            authors.push(change.author);
        }
    }
    authors.into()
}

impl Page {
    pub fn tracked_changes(&self) -> Rc<[Change]> {
        self.look_at_changes();
        self.changed.borrow().list.clone()
    }

    fn look_at_changes(&self) {
        let mut seen = self.changed.borrow_mut();
        let revision = self.revision();
        if seen.revision != Some(revision) {
            let list: Rc<[Change]> = edit::changes(self.document()).into();
            *seen = SeenChanges {
                revision: Some(revision),
                authors: authors_of(&list),
                list,
            };
        }
    }

    pub fn change_at_caret(&self) -> Option<Id> {
        edit::change_at(self.document(), self.selection().caret)
    }

    pub fn shows_accepted(&self) -> bool {
        self.is_accepted_shown
    }

    pub(super) fn leave_accepted_view(&mut self) -> bool {
        let was_shown = self.is_accepted_shown;
        if was_shown {
            self.end_preview();
        }
        was_shown
    }

    fn show_accepted(&mut self) -> Result<(), super::Refusal> {
        let every: HashSet<Id> = self.tracked_changes().iter().map(|one| one.id).collect();
        self.preview(|document, selection| {
            edit::resolve_changes(document, selection, &every, true)
        })?;
        self.is_accepted_shown = !every.is_empty();
        Ok(())
    }

    pub fn tracks_changes(&self) -> bool {
        edit::is_tracked(self.document())
    }

    fn resolve(&mut self, chosen: &HashSet<Id>, is_accepted: bool) -> Result<(), super::Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let edit = edit::resolve_changes(document, selection, chosen, is_accepted);
        self.commit(edit)
    }

    fn resolve_here(&mut self, is_accepted: bool) -> Result<(), super::Refusal> {
        let chosen = if self.selection().is_empty() {
            self.change_at_caret().into_iter().collect()
        } else {
            edit::changes_in(self.document(), self.selection())
        };
        self.resolve(&chosen, is_accepted)
    }

    fn resolve_all(&mut self, is_accepted: bool) -> Result<(), super::Refusal> {
        let every = self.tracked_changes();
        let every = every.iter().map(|change| change.id).collect();
        self.resolve(&every, is_accepted)
    }

    fn track(&mut self) -> Result<(), super::Refusal> {
        let is_on = !self.tracks_changes();
        let edit = edit::track_changes(self.document(), self.selection(), is_on);
        self.commit_in_place(edit)
    }
}

impl EditorView {
    pub(super) fn follow_writer(&mut self, cx: &App) {
        let reviewer = Aids::of(cx).offers_review.then(|| {
            let writer = Writer::of(cx);
            Arc::new(Reviewer {
                id: writer.id,
                name: writer.name.trim().to_owned(),
            })
        });
        if self.reviewer != reviewer {
            self.page.set_reviewer(reviewer.clone());
            self.reviewer = reviewer;
        }
    }

    pub(super) fn run_on_change(
        &mut self,
        command: ChangeCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_accepted_shown = self.page.shows_accepted();
        self.accept_composition(window, cx);
        match command {
            ChangeCommand::Show if was_accepted_shown => {}
            ChangeCommand::Show => self.change(window, cx, Page::show_accepted),
            ChangeCommand::Track => self.change(window, cx, Page::track),
            ChangeCommand::Accept => self.change(window, cx, |page| page.resolve_here(true)),
            ChangeCommand::Reject => self.change(window, cx, |page| page.resolve_here(false)),
            ChangeCommand::AcceptAll => self.resolve_all_changes(true, window, cx),
            ChangeCommand::RejectAll => self.resolve_all_changes(false, window, cx),
            ChangeCommand::Next => self.go_to_next_change(true, window, cx),
            ChangeCommand::Previous => self.go_to_next_change(false, window, cx),
        }
    }

    fn resolve_all_changes(
        &mut self,
        is_accepted: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(window, cx, |page| page.resolve_all(is_accepted));
        if edit::hides_changes(self.page.document()) {
            cx.emit(Notice::HiddenChanges);
        }
    }

    pub fn resolve_change(
        &mut self,
        id: Id,
        is_accepted: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.accept_composition(window, cx);
        self.change(window, cx, |page| {
            page.resolve(&HashSet::from([id]), is_accepted)
        });
        window.focus(&self.focus_handle(cx), cx);
    }

    pub fn go_to_change(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_composition(window, cx);
        let changes = self.page.tracked_changes();
        if let Some(change) = changes.iter().find(|change| change.id == id) {
            let start = change.start;
            self.change(window, cx, |page| {
                page.select(Selection::at(start));
                page.show_caret();
                Ok(())
            });
        }
        window.focus(&self.focus_handle(cx), cx);
    }

    fn go_to_next_change(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let changes = self.page.tracked_changes();
        let caret = self.page.selection().caret;
        let order = |change: &Change| self.page.document().compare_positions(change.start, caret);
        let found = if forward {
            let mut later = changes.iter();
            let later = later.find(|change| order(change).is_some_and(Ordering::is_gt));
            later.or(changes.first())
        } else {
            let mut earlier = changes.iter().rev();
            let earlier = earlier.find(|change| order(change).is_some_and(Ordering::is_lt));
            earlier.or(changes.last())
        };
        if let Some(id) = found.map(|change| change.id) {
            self.go_to_change(id, window, cx);
        }
    }

    pub(super) fn mark_changes(&mut self, frame: &mut Frame, cx: &App) {
        self.page.look_at_changes();
        let authors = {
            let seen = self.page.changed.borrow();
            if seen.list.is_empty() {
                return;
            }
            seen.authors.clone()
        };
        let paper = Theme::of(cx).page_colors(self.page.paper().is_some()).paper;
        let strong = self.page.change_at_caret();
        let strong = [strong, self.remarks.pointed];
        for mark in self.marks_in_view() {
            let author = authors.iter().position(|author| *author == mark.author);
            let shade = author_color(author.unwrap_or(0), paper);
            let is_strong = strong.contains(&Some(mark.change));
            let areas = self.areas_of(&mark);
            let line = if is_strong { STRONG_LINE } else { LINE };
            let lines = areas.iter().filter_map(|area| match mark.role {
                AnnotationRole::Insertion => Some(Rectangle::new(
                    area.x,
                    area.bottom() - line,
                    area.width,
                    line,
                )),
                AnnotationRole::Deletion => Some(Rectangle::new(
                    area.x,
                    area.y + area.height * STRUCK_AT,
                    area.width,
                    line,
                )),
                _ => None,
            });
            let bars = areas
                .iter()
                .map(|area| Rectangle::new(-BAR_FROM_TEXT, area.y, BAR, area.height));
            let origin = self.origin();
            let fills = lines.chain(bars).map(|area| Fill {
                area: Rectangle::new(
                    area.x + origin.x,
                    area.y + origin.y,
                    area.width,
                    area.height,
                ),
                color: color(shade),
            });
            frame.layer_mut(Layer::Underlines).fills.extend(fills);
            if is_strong || mark.is_block {
                self.tint(frame, areas, shade.opacity(TINT));
            }
        }
    }

    fn marks_in_view(&self) -> Vec<Mark> {
        let document = self.page.document();
        let lines = self.page.layout().whole_lines_in_view(FAR, FAR);
        let mut seen = HashSet::new();
        let nodes = lines.into_iter().map(|line| line.node);
        let nodes = nodes.filter(|node| seen.insert(*node));
        let mut found = Vec::new();
        let mut above = HashSet::new();
        for node in nodes.filter_map(|id| document.node(id)) {
            for container in document.ancestors(node.id) {
                if !above.insert(container.id) {
                    break;
                }
                let first = document.first_block_within(container.id);
                let last = document.last_block_within(container.id);
                if let Some((first, last)) = first.zip(last) {
                    let marks = container.annotations.iter();
                    found.extend(marks.filter_map(|mark| {
                        let record = document.annotation(mark.annotation)?;
                        (&*record.kind == CHANGE).then(|| Mark {
                            change: record.id,
                            author: record.author,
                            role: mark.role,
                            anchor: Position::new(first.id, 0),
                            caret: Position::new(last.id, last.text_length()),
                            is_break: false,
                            is_block: true,
                        })
                    }));
                }
            }
            let at = |offset| Position::new(node.id, offset);
            let mut add = |marks: &AnnotationSet, from: u32, to: u32, place: Placed| {
                for mark in marks.iter() {
                    let record = document.annotation(mark.annotation);
                    let Some(record) = record.filter(|record| &*record.kind == CHANGE) else {
                        continue;
                    };
                    found.push(Mark {
                        change: record.id,
                        author: record.author,
                        role: mark.role,
                        anchor: at(from),
                        caret: at(to),
                        is_break: place == Placed::Break,
                        is_block: place == Placed::Block,
                    });
                }
            };
            let Some(text) = node.text() else {
                add(&node.annotations, 0, 0, Placed::Block);
                continue;
            };
            add(&node.annotations, 0, 0, Placed::Break);
            let mut start = 0;
            for run in text.runs() {
                let end = start + run.length;
                add(&run.marks.annotations, start, end, Placed::Text);
                start = end;
            }
        }
        found
    }

    fn areas_of(&mut self, mark: &Mark) -> Vec<Rectangle> {
        if !mark.is_break {
            let selection = Selection {
                anchor: mark.anchor,
                caret: mark.caret,
            };
            let areas = self.page.layout().selection_rectangles(selection);
            if !mark.is_block || !areas.is_empty() {
                return areas;
            }
            let layout = self.page.layout_mut();
            let picture = layout.picture_area(mark.anchor);
            let area = picture.or_else(|| layout.caret_rectangle(mark.anchor));
            return area.into_iter().collect();
        }
        let document = self.page.document();
        let previous = document.previous_block(mark.anchor.node);
        let before = previous.filter(|_| mark.role == AnnotationRole::Deletion);
        let place = before.map_or(mark.anchor, |node| {
            Position::new(node.id, CharOffset(node.text_length()).0)
        });
        let caret = self.page.layout_mut().caret_rectangle(place);
        caret
            .map(|caret| Rectangle::new(caret.x, caret.y, BREAK_WIDTH, caret.height))
            .into_iter()
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Placed {
    Text,
    Break,
    Block,
}

struct Mark {
    change: Id,
    author: Id,
    role: AnnotationRole,
    anchor: Position,
    caret: Position,
    is_break: bool,
    is_block: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::EditorCommand;
    use gpui::{Bounds, Point, TestAppContext, VisualTestContext, px, size};
    use odist_core::{Document, DocumentParts, Node, Text};
    use odist_text::Typesetter;

    fn frame_after(change: impl FnOnce(&mut Page), cx: &mut TestAppContext) -> Frame {
        cx.update(crate::start::prepare).unwrap();
        cx.update(|cx| {
            cx.set_global(Aids {
                offers_review: true,
                ..Aids::default()
            });
        });
        let nodes = ["one", "two"].map(|text| Node::paragraph(Text::plain(text)));
        let parts = DocumentParts::in_order(Id::generate(), nodes.into());
        let document = Document::from_parts(parts).unwrap();
        let area = size(px(800.0), px(600.0));
        let window = cx.open_window(area, |window, cx| {
            let page = Page::new(document, Typesetter::with_bundled_fonts());
            EditorView::new(page, window, cx)
        });
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.run_on_change(ChangeCommand::Track, window, cx);
                view.change(window, cx, |page| {
                    change(page);
                    Ok(())
                });
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            let bounds = Bounds::new(Point::default(), area);
            view.update(cx, |view, cx| view.frame(bounds, window, cx))
        })
    }

    fn pasted(page: &mut Page, nodes: Vec<Node>) {
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        let copied = Document::from_parts(parts).unwrap();
        let edit = edit::paste_fragment(page.document(), page.selection(), &copied);
        page.commit(edit).unwrap();
    }

    #[gpui::test]
    fn an_inserted_line_is_marked_as_a_block(cx: &mut TestAppContext) {
        let line = Node::new(
            odist_core::NodeKind::HorizontalLine,
            odist_core::Content::Leaf,
        );
        let frame = frame_after(
            |page| {
                let around = ["a", "b"].map(|text| Node::paragraph(Text::plain(text)));
                let [first, last] = around;
                pasted(page, vec![first, line, last]);
                let end = page.document().body_blocks().last().unwrap().id;
                page.select(Selection::at(Position::new(end, 3)));
            },
            cx,
        );
        assert_eq!(frame.layer(Layer::Highlights).fills.len(), 1);
    }

    #[gpui::test]
    fn an_inserted_table_is_marked_in_all_its_cells(cx: &mut TestAppContext) {
        let frame = frame_after(
            |page| {
                let start = page.selection();
                let table = EditorCommand::called("editor.table.insert").unwrap();
                page.track().unwrap();
                page.run(table).unwrap();
                let copied = page.document().clone();
                let every = Selection {
                    anchor: Position::new(copied.first_block().unwrap().id, 0),
                    caret: Position::new(copied.body_blocks().last().unwrap().id, 3),
                };
                let copied = edit::copy_fragment(&copied, every);
                page.track().unwrap();
                page.select(start);
                let edit = edit::paste_fragment(page.document(), page.selection(), &copied);
                page.commit(edit).unwrap();
            },
            cx,
        );
        assert!(!frame.layer(Layer::Highlights).fills.is_empty());
    }

    #[gpui::test]
    fn an_insertion_is_underlined_and_a_deletion_struck_through(cx: &mut TestAppContext) {
        cx.update(crate::start::prepare).unwrap();
        cx.update(|cx| {
            cx.set_global(Aids {
                offers_review: true,
                ..Aids::default()
            });
        });
        let nodes = vec![Node::paragraph(Text::plain("one two"))];
        let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes));
        let document = document.unwrap();
        let node = document.first_block().unwrap().id;
        let area = size(px(800.0), px(600.0));
        let window = cx.open_window(area, |window, cx| {
            EditorView::new(
                Page::new(document, Typesetter::with_bundled_fonts()),
                window,
                cx,
            )
        });
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        let fills = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                let bounds = Bounds::new(Point::default(), area);
                let frame = view.update(cx, |view, cx| view.frame(bounds, window, cx));
                frame.layer(Layer::Underlines).fills.clone()
            })
        };
        assert!(fills(&mut cx).is_empty());
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.run_on_change(ChangeCommand::Track, window, cx);
                view.change(window, cx, |page| {
                    page.select(Selection {
                        anchor: Position::new(node, 0),
                        caret: Position::new(node, 3),
                    });
                    let written = edit::insert_text(page.document(), page.selection(), "new words");
                    page.commit(written)
                });
            });
        });
        let drawn = fills(&mut cx);
        assert_eq!(drawn.len(), 4);
        let changes = cx.read(|cx| view.read(cx).page().tracked_changes());
        assert_eq!(changes.len(), 2);
        let (struck, underlined) = (drawn[0].area, drawn[2].area);
        assert!(struck.y < underlined.y && struck.right() <= underlined.x + 0.5);
        assert_eq!(drawn[0].color, drawn[2].color);
    }
}
