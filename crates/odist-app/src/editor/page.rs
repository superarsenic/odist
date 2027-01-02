use super::boxes::BoxCommand;
use super::changes::SeenChanges;
use super::commands::{EditorCommand, Step};
use super::comments::Pinned;
use super::formatting::Shared;
use super::input_text::InputText;
use super::manuscript::Manuscript;
use super::notice::Refusal;
use super::selecting::paragraph_edge;
use super::stepping::Stepping;
use odist_commands::Condition;
use odist_core::edit::{self, ChapterDetails, Comment, DetailsError, Outline, Side};
use odist_core::style::BlockType;
use odist_core::{
    CharOffset, ColorChoice, Document, EventRef, History, Id, LogEntry, Look, Marks, NamedColor,
    Node, NotePlace, PageSetup, Position, ResolvedStyles, Reviewer, RunningNames, Selection,
    StyleRef, StyleSheet, TableExtent, Transaction, UndoGrouping,
};
use odist_interchange::{Paste, PasteContent, PasteLook};
use odist_layout::{Arrangement, Changes, Composition, DocumentLayout, Movement, Paper, Sheet};
use odist_scene::{Point, Rectangle};
use odist_text::Typesetter;
use odist_vim::Place;
use serde_json::Value;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TAB: &str = "\t";
const FIRST_WIDTH: f32 = 700.0;
const FIRST_HEIGHT: f32 = 600.0;
pub const ROOM_AROUND_CARET: f32 = 24.0;
const LONGEST_LAYOUT_STEP: Duration = Duration::from_millis(1);

pub struct Page {
    manuscript: Manuscript,
    resting: Option<Resting>,
    styles: Arc<ResolvedStyles>,
    layout: DocumentLayout,
    paper: Option<Paper>,
    arrangement: Arrangement,
    selection: Selection,
    wished_x: Option<f32>,
    pending_marks: Option<Marks>,
    pub(super) leaves_signs: bool,
    outline: Outline,
    is_caret_wanted: bool,
    unfollowed: Vec<Arc<Transaction>>,
    covered_above: f32,
    pub(super) stepping: Stepping,
    preview: Option<Preview>,
    pub(super) commented: RefCell<Option<(u64, Rc<[Comment]>)>>,
    pub(super) changed: RefCell<SeenChanges>,
    pub(super) is_accepted_shown: bool,
    pub(super) pinned: Option<Pinned>,
    pub(super) copied: Option<Selection>,
}

struct Resting {
    anchor: Place,
    caret: Place,
    shown: Selection,
}

struct Preview {
    document: Document,
    edit: Transaction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Writing {
    pub agent: Id,
    pub author: Id,
    pub next_sequence: u64,
    pub head: Option<EventRef>,
    pub recent: Vec<LogEntry>,
}

impl Page {
    pub fn new(document: Document, typesetter: Typesetter) -> Self {
        let writing = Writing {
            agent: Id::generate(),
            author: Id::generate(),
            next_sequence: 0,
            head: None,
            recent: Vec::new(),
        };
        let styles = Arc::clone(StyleSheet::default().resolved());
        Self::resume(document, writing, styles, typesetter)
    }

    pub fn resume(
        document: Document,
        writing: Writing,
        styles: Arc<ResolvedStyles>,
        typesetter: Typesetter,
    ) -> Self {
        let history = History::resume(
            document,
            writing.agent,
            writing.author,
            writing.next_sequence,
            writing.head,
        )
        .remembering(&writing.recent);
        Self::showing(Manuscript::new(history), styles, typesetter)
    }

    #[must_use]
    pub fn for_another_view(&self, typesetter: Typesetter) -> Self {
        let manuscript = self.manuscript.for_another_view();
        let mut page = Self::showing(manuscript, Arc::clone(&self.styles), typesetter);
        page.paper = self.paper.clone();
        page.set_running_names(self.layout.running_names().clone());
        page.arrangement = self.arrangement;
        page.layout.set_note_place(self.note_place());
        page.select_without_scrolling(self.selection);
        page
    }

    fn showing(
        manuscript: Manuscript,
        styles: Arc<ResolvedStyles>,
        typesetter: Typesetter,
    ) -> Self {
        let document = manuscript.document().clone();
        let start = document
            .first_block()
            .map_or(Position::new(Id::NIL, 0), |block| {
                Position::new(block.id, 0)
            });
        let mut layout = DocumentLayout::new(
            document.clone(),
            Arc::clone(&styles),
            Sheet::endless(FIRST_WIDTH),
            FIRST_HEIGHT,
            typesetter,
        );
        layout.work_in_steps_of(Some(LONGEST_LAYOUT_STEP));
        Self {
            outline: Outline::of(&document, &|style| outline_level(&styles, style)),
            layout,
            manuscript,
            resting: None,
            styles,
            paper: None,
            arrangement: Arrangement::default(),
            selection: Selection::at(start),
            is_caret_wanted: false,
            unfollowed: Vec::new(),
            covered_above: 0.0,
            stepping: Stepping::default(),
            preview: None,
            commented: RefCell::default(),
            changed: RefCell::default(),
            is_accepted_shown: false,
            pinned: None,
            copied: None,
            wished_x: None,
            pending_marks: None,
            leaves_signs: false,
        }
    }

    pub fn document(&self) -> &Document {
        self.manuscript.document()
    }

    pub fn set_reviewer(&mut self, reviewer: Option<Arc<Reviewer>>) {
        self.manuscript.set_reviewer(reviewer);
    }

    pub fn head(&self) -> Option<EventRef> {
        self.manuscript.head()
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.manuscript.has_log()
    }

    pub fn changes(&self) -> Vec<LogEntry> {
        self.manuscript.log()
    }

    pub fn take_changes(&mut self) -> Vec<LogEntry> {
        self.manuscript.take_log()
    }

    pub fn revision(&self) -> u64 {
        self.manuscript.revision()
    }

    pub fn styles(&self) -> &ResolvedStyles {
        &self.styles
    }

    pub fn shared_styles(&self) -> Arc<ResolvedStyles> {
        Arc::clone(&self.styles)
    }

    pub fn set_styles(&mut self, styles: Arc<ResolvedStyles>) {
        self.layout.set_styles(Arc::clone(&styles));
        self.outline = Outline::of(self.document(), &|style| outline_level(&styles, style));
        self.styles = styles;
    }

    pub fn section_around_caret(&self) -> Option<Id> {
        let caret = self.selection.caret.node;
        let index = self.outline.index_around(self.document(), caret)?;
        Some(self.outline.sections().get(index)?.heading)
    }

    pub fn move_section(&mut self, heading: Id, side: Side) -> Result<(), Refusal> {
        let edit = edit::move_section(
            self.document(),
            self.selection,
            &self.outline,
            heading,
            side,
        );
        if self.section_around_caret() == Some(heading) {
            self.commit(edit)
        } else {
            self.commit_in_place(edit)
        }
    }

    fn is_on_movable_heading(&self) -> bool {
        let Selection { anchor, caret } = self.selection;
        let mut sections = self.outline.sections().iter();
        anchor.node == caret.node
            && sections.any(|section| section.is_movable && section.heading == caret.node)
    }

    pub fn outline(&self) -> &Outline {
        &self.outline
    }

    pub fn headings(&self) -> impl Iterator<Item = (Id, u8)> {
        let blocks = self.document().body_blocks();
        let headings = blocks.filter(|block| self.styles.is_heading(block.style));
        headings.map(|block| (block.id, outline_level(&self.styles, block.style)))
    }

    pub fn layout(&self) -> &DocumentLayout {
        &self.layout
    }

    pub fn layout_mut(&mut self) -> &mut DocumentLayout {
        &mut self.layout
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn composed_text(&self) -> Option<&str> {
        self.layout.composition().map(|shown| &*shown.text)
    }

    #[must_use]
    pub fn on_paper(mut self, setup: &PageSetup) -> Self {
        self.set_setup(setup);
        self
    }

    pub fn set_setup(&mut self, setup: &PageSetup) {
        self.paper = (!setup.pageless).then(|| Paper::new(setup).arranged(self.arrangement));
        self.layout.set_note_place(setup.note_place);
    }

    pub fn set_running_names(&mut self, names: RunningNames) {
        self.layout.set_running_names(names);
    }

    pub fn note_place(&self) -> NotePlace {
        self.layout.note_place()
    }

    pub fn paper(&self) -> Option<&Paper> {
        self.paper.as_ref()
    }

    pub fn arrange(&mut self, arrangement: Arrangement) {
        self.arrangement = arrangement;
        self.paper = self.paper.take().map(|paper| paper.arranged(arrangement));
    }

    pub fn set_gap_between_pages(&mut self, gap: f32) {
        self.paper = self
            .paper
            .clone()
            .map(|paper| paper.with_gap_between_pages(gap));
    }

    pub fn fit(&mut self, width: f32, height: f32) {
        let sheet = self
            .paper
            .clone()
            .map_or_else(|| Sheet::endless(width), Sheet::Pages);
        self.layout.set_sheet(sheet);
        if self.layout.view_height() != f64::from(height) {
            self.layout.set_view_height(height);
        }
    }

    pub fn begin_undo_step(&self) {
        self.manuscript.begin_undo_step();
    }

    pub fn end_undo_step(&self) {
        self.manuscript.end_undo_step();
    }

    pub fn select(&mut self, selection: Selection) {
        if self.select_without_scrolling(selection) {
            self.show_caret();
        }
    }

    pub fn select_without_scrolling(&mut self, selection: Selection) -> bool {
        let is_possible = self.document().holds_selection(selection);
        if is_possible {
            if selection.caret != self.selection.caret {
                self.manuscript.break_undo_group();
                self.pending_marks = None;
            }
            self.selection = selection;
            self.wished_x = None;
        }
        is_possible
    }

    pub fn put_caret(&mut self, position: Position, extend: bool) {
        let anchor = if extend {
            self.selection.anchor
        } else {
            position
        };
        self.select(Selection {
            anchor,
            caret: position,
        });
    }

    pub fn meets(&self, condition: Condition) -> bool {
        match condition {
            Condition::Always | Condition::HasChapter | Condition::CanType => true,
            Condition::CanUndo => self.manuscript.can_undo(),
            Condition::CanRedo => self.manuscript.can_redo(),
            Condition::HasSelection => !self.selection.is_empty(),
            Condition::HasComments => !self.comments().is_empty(),
            Condition::OnComment => self.comment_at_caret().is_some(),
            Condition::OnContentsOfProject => {
                let values = self.contents_values();
                values.is_some_and(|values| values.of_project)
            }
            Condition::OnContents => edit::contents_at(self.document(), self.selection).is_some(),
            Condition::HasChanges => edit::has_changes(self.document()),
            Condition::OnChange => {
                self.change_at_caret().is_some()
                    || (!self.selection.is_empty()
                        && !edit::changes_in(self.document(), self.selection).is_empty())
            }
            Condition::HasCharacterStyle => self.character_style() != Shared::None,
            Condition::InExtensionBlock => {
                edit::extension_block_around(self.document(), self.selection).is_some()
            }
            Condition::CanMoveParagraph => {
                !self.is_on_movable_heading()
                    && edit::can_move_paragraphs(self.document(), self.selection)
            }
            Condition::CanHoldBreak => edit::can_insert_break(self.document(), self.selection),
            Condition::HasBreak => !edit::remove_breaks(self.document(), self.selection).is_empty(),
            _ => {
                self.meets_in_box(condition)
                    || self.meets_on_image(condition)
                    || self.meets_on_link(condition)
                    || self.meets_on_footnote(condition)
                    || self.meets_in_list(condition)
                    || self.meets_in_table(condition)
            }
        }
    }

    pub fn can_run(&self, command: EditorCommand, needs: Condition) -> bool {
        match command {
            EditorCommand::ApplyStyle(style) => self.styles.displayed(style) == style,
            EditorCommand::CharacterStyle(Some(style)) => self.styles.character(style).is_some(),
            EditorCommand::Box(BoxCommand::Toggle(style)) => {
                self.styles.has_box(style) && self.meets(needs)
            }
            EditorCommand::Copy | EditorCommand::Cut => {
                self.meets(needs) || self.is_on_a_block_without_text()
            }
            _ => self.meets(needs),
        }
    }

    pub fn run(&mut self, command: EditorCommand) -> Result<(), Refusal> {
        if self.composed_text().is_some() {
            return Ok(());
        }
        let (document, selection) = (self.document(), self.selection);
        match command {
            EditorCommand::Move(step) => {
                self.travel(step, false);
                Ok(())
            }
            EditorCommand::Select(step) => {
                self.travel(step, true);
                Ok(())
            }
            EditorCommand::GoToColumn(columns) => {
                let place = self.columns_away(selection.caret, columns);
                self.select(Selection::at(place));
                Ok(())
            }
            EditorCommand::SelectAll => {
                self.select_all();
                Ok(())
            }
            EditorCommand::TakeTag => Ok(()),
            EditorCommand::BreakParagraph => {
                let breaking = if self.leaves_signs {
                    edit::end_paragraph
                } else {
                    edit::break_paragraph
                };
                let edit = breaking(document, selection, &|style| {
                    self.styles.is_followed_by_body(style)
                });
                self.commit(edit)
            }
            EditorCommand::BreakLine => {
                let marks = self.typing_marks();
                let edit = edit::insert_line_break(document, selection, &marks);
                self.commit(edit)
            }
            EditorCommand::InsertTab => {
                if selection.anchor.node != selection.caret.node {
                    return self.run(EditorCommand::Indent(1));
                }
                let marks = self.typing_marks();
                let edit = edit::insert_marked_text(document, selection, TAB, &marks);
                self.commit(edit)
            }
            EditorCommand::DeleteBackward => self.delete_character(false),
            EditorCommand::DeleteForward => self.delete_character(true),
            EditorCommand::DeleteWordBackward => self.delete_word(false),
            EditorCommand::DeleteWordForward => self.delete_word(true),
            EditorCommand::Undo => {
                let entry = self.manuscript.change(|history| history.undo(now()))?;
                self.follow(entry);
                Ok(())
            }
            EditorCommand::Redo => {
                let entry = self.manuscript.change(|history| history.redo(now()))?;
                self.follow(entry);
                Ok(())
            }
            EditorCommand::Toggle(look) => self.toggle(look),
            EditorCommand::ApplyStyle(StyleRef::Quote)
                if self.displayed_style() == StyleRef::Quote =>
            {
                self.commit(edit::set_style(document, selection, StyleRef::Body))
            }
            EditorCommand::ApplyStyle(style) => {
                self.commit(edit::set_style(document, selection, style))
            }
            EditorCommand::StepTextSize(points) => {
                self.change_text_size(|size| size + f64::from(points))
            }
            EditorCommand::CharacterStyle(style) => {
                let is_other = |style: &_| self.character_style() != Shared::Every(*style);
                self.set_character_style(style.filter(is_other))
            }
            EditorCommand::ClearFormatting => self.change_formatting(&|_, _| Marks::default()),
            EditorCommand::Color(color) => self.set_color(color.map(ColorChoice::Named)),
            EditorCommand::Highlight(color) => self.toggle_highlight(color),
            EditorCommand::Align(alignment) => {
                let styled = |style| self.styles.paragraph(style).alignment;
                let edit = edit::set_shown_alignment(document, selection, alignment, &styled);
                self.commit(edit)
            }
            EditorCommand::Indent(steps) => {
                let styled = |style| self.styles.paragraph(style).indent_start;
                let edit = edit::change_indent(document, selection, steps.into(), &styled);
                self.commit(edit)
            }
            EditorCommand::KeepWithNext => {
                let node = document.node(selection.caret.node);
                let keeps = node.is_some_and(|node| self.styles.paragraph_of(node).keep_with_next);
                let styled = |style| self.styles.paragraph(style).keep_with_next;
                let edit = edit::keep_with_next(document, selection, !keeps, &styled);
                self.commit(edit)
            }
            EditorCommand::Columns(columns) => {
                self.commit(edit::set_text_columns(document, selection, columns))
            }
            EditorCommand::ClearParagraphFormat => {
                self.commit(edit::clear_paragraph_format(document, selection))
            }
            EditorCommand::Break(kind) => {
                let edit = edit::insert_break(document, selection, kind, &|style| {
                    self.styles.is_followed_by_body(style)
                });
                self.commit(edit)
            }
            EditorCommand::HorizontalLine => {
                let edit = edit::insert_horizontal_line(document, selection, &|style| {
                    self.styles.is_followed_by_body(style)
                });
                self.commit(edit)
            }
            EditorCommand::MoveParagraphs(side) => {
                self.commit(edit::move_paragraphs(document, selection, side))
            }
            EditorCommand::Contents(command) => self.run_on_contents(command),
            EditorCommand::RemoveExtensionBlock => {
                self.commit(edit::remove_extension_block(document, selection))
            }
            EditorCommand::RemoveBreaks => self.commit(edit::remove_breaks(document, selection)),
            EditorCommand::Box(command) => self.run_in_box(command),
            EditorCommand::Image(command) => self.run_on_image(command),
            EditorCommand::Link(command) => self.run_on_link(command),
            EditorCommand::Comment(_) | EditorCommand::Change(_) => Ok(()),
            EditorCommand::Footnote(command) => self.run_on_footnote(command),
            EditorCommand::List(command) => self.run_in_list(command),
            EditorCommand::Table(command) => self.run_in_table(command),
            EditorCommand::Copy | EditorCommand::Cut | EditorCommand::Paste(_) => Ok(()),
        }
    }

    pub(super) fn change_formatting(
        &mut self,
        change: &dyn Fn(&Node, &Marks) -> Marks,
    ) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection);
        if !selection.is_empty() {
            return self.commit(edit::change_formatting(document, selection, change));
        }
        if let Some(node) = document.node(selection.caret.node) {
            let marks = self.typing_marks();
            let changed = change(node, &marks.look_only()).with_content_of(&marks);
            self.pending_marks = Some(changed);
        }
        Ok(())
    }

    fn toggle_highlight(&mut self, color: Option<NamedColor>) -> Result<(), Refusal> {
        let wanted = color.map(ColorChoice::Named);
        self.set_highlight(wanted.filter(|_| self.marks().highlight != wanted))
    }

    pub fn marks(&self) -> Marks {
        if self.selection.is_empty() {
            self.typing_marks()
        } else {
            edit::common_marks(self.document(), self.selection)
        }
    }

    pub(super) fn go_on_with(&mut self, marks: Marks) {
        self.pending_marks = Some(marks);
    }

    pub fn typing_marks(&self) -> Marks {
        self.pending_marks
            .clone()
            .unwrap_or_else(|| edit::typing_marks(self.document(), self.selection))
    }

    pub fn look(&self) -> Look {
        self.marks().look
    }

    fn toggle(&mut self, look: Look) -> Result<(), Refusal> {
        if !self.selection.is_empty() {
            return self.commit(edit::toggle_look(self.document(), self.selection, look));
        }
        let marks = self.typing_marks();
        self.pending_marks = Some(Marks {
            look: if marks.look.contains(look) {
                marks.look.without(look)
            } else {
                marks.look.with(look)
            },
            ..marks
        });
        Ok(())
    }

    fn is_on_a_block_without_text(&self) -> bool {
        let line = edit::horizontal_line_at(self.document(), self.selection);
        line.is_some() || self.meets(Condition::OnBlockImage) || self.meets(Condition::OnContents)
    }

    pub fn copied_fragment(&self, whole_cells: bool) -> Option<Document> {
        if !whole_cells && self.selection.is_empty() && !self.is_on_a_block_without_text() {
            return None;
        }
        let document = self.document();
        let has_cells = whole_cells || !document.selected_cells(self.selection).is_empty();
        Some(if has_cells {
            edit::copy_table_part(document, self.selection, TableExtent::Cell)
        } else {
            edit::copy_fragment(document, self.selection)
        })
    }

    pub fn paste(&mut self, paste: &Paste, look: PasteLook) -> Result<(), Refusal> {
        let content = match look {
            PasteLook::Mine => &paste.mine,
            PasteLook::Original => &paste.original,
            PasteLook::Plain => return self.paste_text(&paste.plain),
        };
        match content {
            PasteContent::Text(text) => self.paste_text(text),
            PasteContent::Fragment(fragment) => {
                let edit = edit::paste_fragment(self.document(), self.selection, fragment);
                self.commit_pasted(edit)
            }
        }
    }

    pub(super) fn commit_pasted(&mut self, edit: Transaction) -> Result<(), Refusal> {
        if edit.is_empty()
            && self
                .document()
                .table_at(self.selection.caret.node)
                .is_some()
        {
            return Err(Refusal::TableTooLarge);
        }
        self.commit(edit)
    }

    fn paste_text(&mut self, text: &str) -> Result<(), Refusal> {
        if text.is_empty() {
            return Ok(());
        }
        let marks = self.typing_marks();
        let edit = edit::insert_marked_text(self.document(), self.selection, text, &marks);
        self.commit(Transaction {
            grouping: UndoGrouping::Separate,
            ..edit
        })
    }

    fn travel(&mut self, step: Step, extend: bool) {
        let movement = match step {
            Step::Layout(movement) => movement,
            Step::ParagraphUp | Step::ParagraphDown => {
                let is_down = step == Step::ParagraphDown;
                let edge = paragraph_edge(self.document(), self.selection.caret, is_down);
                self.put_caret(edge, extend);
                return;
            }
        };
        let sideways = matches!(movement, Movement::Left | Movement::Right);
        if sideways && !extend && !self.selection.is_empty() {
            self.collapse(movement == Movement::Right);
            return;
        }
        let keeps_x = matches!(
            movement,
            Movement::Up | Movement::Down | Movement::PageUp | Movement::PageDown
        );
        let caret = self.selection.caret;
        let x = keeps_x
            .then(|| self.wished_x.or_else(|| self.layout.caret_x(caret)))
            .flatten();
        let reached = self.layout.moved(caret, movement, x);
        match movement {
            Movement::PageUp => self.turn_page(-1.0),
            Movement::PageDown => self.turn_page(1.0),
            _ => {}
        }
        self.put_caret(reached, extend);
        self.wished_x = x;
    }

    fn turn_page(&mut self, direction: f64) {
        let line = self
            .layout
            .caret_rectangle(self.selection.caret)
            .map_or(0.0, |caret| f64::from(caret.height));
        let page = (self.layout.view_height() - line).max(line);
        self.layout.scroll_by(direction * page);
    }

    fn is_right_to_left_at_caret(&mut self) -> bool {
        self.layout
            .paragraph(self.selection.caret.node)
            .is_some_and(|paragraph| paragraph.layout().is_right_to_left())
    }

    fn collapse(&mut self, right: bool) {
        let is_right_to_left = self.is_right_to_left_at_caret();
        let (start, end) = self.document().ordered(self.selection);
        let position = if right == is_right_to_left {
            start
        } else {
            end
        };
        self.put_caret(position, false);
    }

    fn select_all(&mut self) {
        let document = self.document();
        let ends = document.first_block().zip(document.last_body_block());
        if let Some((first, last)) = ends {
            let everything = Selection {
                anchor: Position::new(first.id, 0),
                caret: Position::new(last.id, last.text_length()),
            };
            self.select_without_scrolling(everything);
        }
    }

    fn delete_character(&mut self, forward: bool) -> Result<(), Refusal> {
        let caret = self.selection.caret;
        let length = self.layout.paragraph(caret.node).map_or(1, |paragraph| {
            let layout = paragraph.layout();
            if forward {
                layout.next_grapheme(caret.offset).0 - caret.offset.0
            } else {
                caret.offset.0 - layout.previous_grapheme(caret.offset).0
            }
        });
        let delete = if forward {
            edit::delete_forward
        } else {
            edit::delete_backward
        };
        self.commit(delete(self.document(), self.selection, length.max(1)))
    }

    fn delete_word(&mut self, forward: bool) -> Result<(), Refusal> {
        let movement = if forward == self.is_right_to_left_at_caret() {
            Movement::WordLeft
        } else {
            Movement::WordRight
        };
        let selection = if self.selection.is_empty() {
            Selection {
                caret: self.layout.moved(self.selection.caret, movement, None),
                ..self.selection
            }
        } else {
            self.selection
        };
        self.commit(Transaction {
            selection_before: Some(self.selection),
            ..edit::delete_selection(self.document(), selection)
        })
    }

    pub(super) fn commit(&mut self, edit: Transaction) -> Result<(), Refusal> {
        let edit = Transaction {
            timestamp_ms: now(),
            ..edit
        };
        let entry = self.manuscript.change(|history| history.commit(edit))?;
        self.follow(entry);
        Ok(())
    }

    pub fn create_revision(&mut self) -> Result<(), Refusal> {
        if self.composed_text().is_some() {
            return Ok(());
        }
        let (document, selection) = (self.document(), self.selection);
        let edit = edit::create_revision(document, selection, Id::NIL, now())?;
        self.commit(edit)
    }

    pub fn block_type(&self) -> Option<Arc<str>> {
        let block = edit::extension_block_around(self.document(), self.selection)?;
        Some(block.kind.name().into())
    }

    pub fn put_extension_block(&mut self, kind: &BlockType) -> Result<(), Refusal> {
        if self.composed_text().is_some() {
            return Ok(());
        }
        let (document, selection) = (self.document(), self.selection);
        let edit = if edit::extension_block_around(document, selection).is_some() {
            edit::restyle_extension_block(document, selection, kind)
        } else {
            edit::insert_extension_block(document, selection, kind)
        };
        if edit.is_empty() {
            return Ok(());
        }
        self.commit(edit)
    }

    pub fn check_details(&self, details: &ChapterDetails) -> Result<(), DetailsError> {
        edit::set_details(self.document(), self.selection, details).map(|_| ())
    }

    pub fn set_details(&mut self, details: &ChapterDetails) -> Result<(), Refusal> {
        match edit::set_details(self.document(), self.selection, details) {
            Ok(edit) if !edit.is_empty() => self.commit(edit),
            Ok(_) | Err(_) => Ok(()),
        }
    }

    pub fn set_extension_values(
        &mut self,
        extension: &str,
        values: &[(String, Option<Value>)],
    ) -> Result<(), Refusal> {
        let edit = edit::set_extension_values(self.document(), self.selection, extension, values);
        if edit.is_empty() {
            return Ok(());
        }
        self.commit(edit)
    }

    pub fn commit_as_given(&mut self, edit: Transaction) -> Result<(), Refusal> {
        self.commit(edit)
    }

    pub(super) fn preview(
        &mut self,
        change: impl FnOnce(&Document, Selection) -> Transaction,
    ) -> Result<(), Refusal> {
        let edit = change(self.layout.document(), self.selection);
        if edit.is_empty() {
            return Ok(());
        }
        let shown = self.layout.document().apply(&edit)?;
        self.layout.update(shown, &Changes::of(&edit));
        let document = self.preview.take().map_or_else(
            || self.manuscript.document().clone(),
            |former| former.document,
        );
        self.preview = Some(Preview { document, edit });
        Ok(())
    }

    pub(super) fn end_preview(&mut self) {
        self.is_accepted_shown = false;
        if let Some(Preview { document, edit }) = self.preview.take() {
            self.layout.update(document, &Changes::of(&edit));
        }
    }

    pub(super) fn commit_in_place(&mut self, edit: Transaction) -> Result<(), Refusal> {
        let is_caret_wanted = self.is_caret_wanted;
        self.commit(edit)?;
        self.is_caret_wanted = is_caret_wanted;
        Ok(())
    }

    pub fn take_edits(&mut self) -> Vec<Arc<Transaction>> {
        std::mem::take(&mut self.unfollowed)
    }

    pub fn take_edit_since(&mut self, earlier: usize) -> Option<Arc<Transaction>> {
        self.unfollowed.drain(earlier..).next()
    }

    pub fn edit_count(&self) -> usize {
        self.unfollowed.len()
    }

    fn follow(&mut self, transaction: Option<Arc<Transaction>>) {
        let Some(transaction) = transaction else {
            return;
        };
        self.show_change(&transaction);
        self.wished_x = None;
        self.selection = self.selection_after(&transaction);
        self.unfollowed.push(transaction);
        self.show_caret();
    }

    pub fn has_news(&self) -> bool {
        self.manuscript.has_news()
    }

    pub fn follow_other_views(&mut self) {
        loop {
            let index = self.document().block_index(self.selection.caret.node);
            let Some(transaction) = self.manuscript.follow_next() else {
                return;
            };
            self.show_change(&transaction);
            self.rest(&transaction, index.unwrap_or(0));
        }
    }

    fn rest(&mut self, transaction: &Transaction, index: usize) {
        let selection = self.selection;
        let resting = self
            .resting
            .take()
            .filter(|resting| resting.shown == selection);
        let mut resting = resting.unwrap_or_else(|| Resting {
            anchor: Place::at(selection.anchor),
            caret: Place::at(selection.caret),
            shown: selection,
        });
        resting.anchor.follow(transaction);
        resting.caret.follow(transaction);
        let followed = Selection {
            anchor: resting.anchor.position(),
            caret: resting.caret.position(),
        };
        self.selection = if self.document().holds_selection(followed) {
            followed
        } else if self.document().holds_position(followed.caret) {
            Selection::at(followed.caret)
        } else {
            self.start_of_block_near(index)
        };
        resting.shown = self.selection;
        self.resting = Some(resting);
    }

    fn start_of_block_near(&self, index: usize) -> Selection {
        let document = self.document();
        let last = document.body_blocks().count().saturating_sub(1);
        let near = document.block_at(index.min(last));
        near.map(|block| Selection::at(Position::new(block.id, 0)))
            .filter(|start| document.holds_selection(*start))
            .or_else(|| {
                let first = document.first_block()?;
                Some(Selection::at(Position::new(first.id, 0)))
            })
            .unwrap_or(self.selection)
    }

    fn show_change(&mut self, transaction: &Transaction) {
        let document = self.document().clone();
        let styles = &self.styles;
        self.outline.follow(&document, transaction, &|style| {
            outline_level(styles, style)
        });
        if let Some(pinned) = &mut self.pinned {
            pinned.follow(transaction);
        }
        self.copied = None;
        self.end_preview();
        self.layout.update(document, &Changes::of(transaction));
        self.pending_marks = None;
    }

    fn selection_after(&self, transaction: &Transaction) -> Selection {
        let document = self.document();
        [transaction.selection_after, Some(self.selection)]
            .into_iter()
            .flatten()
            .find(|selection| document.holds_selection(*selection))
            .or_else(|| {
                let first = document.first_block()?;
                Some(Selection::at(Position::new(first.id, 0)))
            })
            .unwrap_or(self.selection)
    }

    pub fn take_wish_to_show_caret(&mut self) -> bool {
        std::mem::take(&mut self.is_caret_wanted)
    }

    pub fn show_caret(&mut self) {
        self.is_caret_wanted = true;
        let caret = self.selection.caret;
        let above = self.room_above_caret();
        self.layout.reveal(caret, above, ROOM_AROUND_CARET);
    }

    pub fn room_above(&self) -> f32 {
        self.covered_above
    }

    pub fn cover_above(&mut self, height: f32) {
        self.covered_above = height;
    }

    pub fn room_above_caret(&self) -> f32 {
        self.covered_above + ROOM_AROUND_CARET
    }

    pub fn lines_in_reach(&self) -> Vec<Position> {
        let above = self.room_above_caret();
        self.layout.whole_lines_in_view(above, ROOM_AROUND_CARET)
    }

    pub fn input_text(&self) -> InputText {
        let caret = self.selection.caret;
        let node = self.document().node(caret.node);
        let written = node
            .and_then(|node| node.text())
            .map_or("", |text| text.as_str());
        let Some(shown) = self.layout.composition() else {
            let anchor = if self.selection.anchor.node == caret.node {
                self.selection.anchor.offset
            } else {
                caret.offset
            };
            return InputText {
                text: written.to_owned(),
                composed: None,
                selected: anchor.min(caret.offset)..anchor.max(caret.offset),
                is_reversed: caret.offset < anchor,
            };
        };
        let start = caret.offset.0;
        let characters = || written.chars();
        let before = characters().take(start as usize);
        let after = characters().skip(start as usize);
        let end = start + shown.text.chars().count() as u32;
        let cursor = CharOffset(start + shown.caret);
        InputText {
            text: before.chain(shown.text.chars()).chain(after).collect(),
            composed: Some(CharOffset(start)..CharOffset(end)),
            selected: cursor..cursor,
            is_reversed: false,
        }
    }

    pub fn rectangle_in_input(&mut self, offset: CharOffset) -> Option<Rectangle> {
        let cursor = self.input_text().selected;
        let caret = self.selection.caret;
        let here = if self.composed_text().is_some() {
            cursor.start
        } else {
            caret.offset
        };
        let at_caret = self.layout.caret_rectangle(caret)?;
        let paragraph = self.layout.paragraph(caret.node)?;
        let layout = paragraph.layout();
        let from = layout.caret(here.min(layout.len()));
        let to = layout.caret(offset.min(layout.len()));
        Some(Rectangle {
            x: at_caret.x + to.x - from.x,
            y: at_caret.y + to.top - from.top,
            height: to.height,
            ..at_caret
        })
    }

    pub fn input_offset_at(&mut self, point: Point) -> Option<CharOffset> {
        let hit = self.layout.hit_test(point)?;
        let paragraph = self.layout.paragraph(hit.node)?;
        (hit.node == self.selection.caret.node).then(|| paragraph.shown_offset(hit.offset))
    }

    pub fn select_input(&mut self, units: Range<usize>) {
        let input = self.input_text();
        if input.composed.is_none() {
            let range = input.to_characters(&units);
            let node = self.selection.caret.node;
            let at = |offset| Position { node, offset };
            self.select(Selection {
                anchor: at(range.start),
                caret: at(range.end),
            });
        }
    }

    pub fn write(
        &mut self,
        replaced: Option<Range<CharOffset>>,
        text: &str,
    ) -> Result<(), Refusal> {
        let was_composing = self.composed_text().is_some();
        self.take_input_place(replaced.as_ref());
        if text.is_empty() {
            return if replaced.is_some() && !was_composing {
                self.erase_selection()
            } else {
                Ok(())
            };
        }
        let text = with_plain_line_ends(text);
        let marks = self.typing_marks();
        self.commit(edit::insert_marked_text(
            self.document(),
            self.selection,
            &text,
            &marks,
        ))
    }

    pub fn compose(
        &mut self,
        replaced: Option<Range<CharOffset>>,
        text: &str,
        caret: CharOffset,
    ) -> Result<(), Refusal> {
        self.take_input_place(replaced.as_ref());
        if text.is_empty() {
            return Ok(());
        }
        if !self.selection.is_empty() {
            let marks = self.typing_marks();
            self.erase_selection()?;
            self.pending_marks = Some(marks);
        }
        self.layout.set_composition(Some(Composition {
            position: self.selection.caret,
            text: text.into(),
            caret: caret.0.min(text.chars().count() as u32),
        }));
        self.show_caret();
        Ok(())
    }

    pub fn take_composition(&mut self) -> Option<String> {
        let text = self.composed_text().map(str::to_owned);
        self.layout.set_composition(None);
        text
    }

    pub fn accept_composition(&mut self) -> Result<Option<String>, Refusal> {
        let Some(text) = self.composed_text().map(str::to_owned) else {
            return Ok(None);
        };
        self.write(None, &text)?;
        Ok(Some(text))
    }

    pub fn erase_copied(&mut self) -> Result<(), Refusal> {
        if self.is_on_a_block_without_text() {
            return self.delete_character(true);
        }
        self.erase_selection()
    }

    pub fn erase_selection(&mut self) -> Result<(), Refusal> {
        if self.selection.is_empty() {
            return Ok(());
        }
        self.commit(edit::delete_selection(self.document(), self.selection))
    }

    fn take_input_place(&mut self, replaced: Option<&Range<CharOffset>>) {
        let composed = self.input_text().composed;
        self.layout.set_composition(None);
        let Some(range) = replaced.filter(|range| Some(*range) != composed.as_ref()) else {
            return;
        };
        let without_composition = |offset: CharOffset| match &composed {
            Some(shown) if offset >= shown.end => offset.0 - (shown.end.0 - shown.start.0),
            Some(shown) => offset.min(shown.start).0,
            None => offset.0,
        };
        let node = self.selection.caret.node;
        self.select(Selection {
            anchor: Position::new(node, without_composition(range.start)),
            caret: Position::new(node, without_composition(range.end)),
        });
    }
}

fn outline_level(styles: &ResolvedStyles, style: StyleRef) -> u8 {
    styles.built_in_base(style).heading_level()
}

pub(super) fn with_plain_line_ends(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub(super) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}
