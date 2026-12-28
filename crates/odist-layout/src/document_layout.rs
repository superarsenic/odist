use crate::background::{
    Background, Finished, Order, Ordered, PARAGRAPHS_IN_A_JOB, PageCount, Pool, Progress, Wake,
};
use crate::blocks::{Blocks, LaidOut, Settings, written_by};
use crate::changes::{Changes, Extent};
use crate::footnotes::{NOTES_GAP, holds_marks};
use crate::marginalia::{BreakLabels, Marginalia};
use crate::sheet::Sheet;
use crate::turned::LONGEST_LINE_WITHOUT_PAGES;
use crate::view::Anchor;
use crate::written::{Insertion, Source, WrittenParagraph};
use odist_core::{
    ChapterHeadings, Document, Id, NotePlace, Numbers, PagesOfHeadings, Position, ResolvedStyles,
    Transaction,
};
use odist_text::Typesetter;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::{Duration, Instant};

const BREAK_HEIGHT_WITHOUT_PAGES: f32 = 36.0;
const PARAGRAPHS_LAID_OUT_AT_ONCE: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composition {
    pub position: Position,
    pub text: Arc<str>,
    pub caret: u32,
}

pub struct DocumentLayout {
    pub(crate) document: Document,
    pub(crate) blocks: Blocks,
    numbers: Numbers,
    pub(crate) sheet: Sheet,
    pub(crate) composition: Option<Composition>,
    pub(crate) anchor: Option<Anchor>,
    pub(crate) top: f64,
    pub(crate) view_height: f64,
    pub(crate) marginalia: Marginalia,
    pub(crate) settings: Settings,
    pub(crate) typesetter: Typesetter,
    background: Background,
    laid_out: u64,
    pub(crate) note_place: NotePlace,
    pub(crate) project_headings: Arc<[ChapterHeadings]>,
    pub(crate) heading_pages: Option<Arc<PagesOfHeadings>>,
    pub(crate) project_numbers: Arc<HashMap<(Id, Id), String>>,
    waiting: VecDeque<(usize, Id)>,
    longest_step: Option<Duration>,
    searches: u64,
}

impl DocumentLayout {
    pub fn new(
        document: Document,
        styles: Arc<ResolvedStyles>,
        sheet: Sheet,
        view_height: f32,
        typesetter: Typesetter,
    ) -> Self {
        let mut layout = Self {
            numbers: Numbers::of(&document),
            document,
            blocks: Blocks::new(typesetter.clone()),
            sheet: sheet.clone(),
            composition: None,
            anchor: None,
            top: 0.0,
            view_height: f64::from(view_height),
            settings: Settings {
                styles,
                columns: sheet.columns(),
                break_height: break_height(&sheet),
                gap_above_notes: gap_above_notes(&sheet),
                longest_turned_line: longest_turned_line(&sheet),
                column_height: column_height(&sheet),
                epoch: 0,
                entries: Arc::default(),
            },
            project_headings: Arc::default(),
            heading_pages: None,
            project_numbers: Arc::default(),
            marginalia: Marginalia::default(),
            background: Background::new(&typesetter),
            typesetter,
            laid_out: 0,
            note_place: NotePlace::default(),
            waiting: VecDeque::new(),
            longest_step: None,
            searches: 0,
        };
        let Self {
            blocks,
            document,
            settings,
            numbers,
            ..
        } = &mut layout;
        blocks.flow_in_pages(sheet.paper().is_some(), NotePlace::default());
        blocks.update(document, &Changes::unknown(), settings);
        blocks.renumber_everything(document, numbers);
        layout.follow_headings();
        layout.show();
        layout
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn update(&mut self, document: Document, changes: &Changes) {
        self.document = document;
        self.blocks.update(&self.document, changes, &self.settings);
        self.follow_numbers(changes);
        self.follow_headings();
        debug_assert_eq!(
            self.blocks.first_missed_change(&self.document, None),
            None,
            "the changes don't name everything that changed"
        );
        let composed_in = self.composition.as_ref().map(|shown| shown.position);
        if composed_in.is_some_and(|position| !self.document.holds_position(position)) {
            self.composition = None;
        }
        self.lay_out_few_changed(changes);
        self.show();
    }

    fn follow_numbers(&mut self, changes: &Changes) {
        if let Extent::Known {
            operations, nodes, ..
        } = &changes.0
        {
            let transaction = Transaction::new(operations.clone());
            let changed = self.numbers.follow(&self.document, &transaction);
            let marked = nodes.iter().copied().filter(|id| {
                let node = self.document.node(*id);
                self.blocks.is_marked(*id) || node.is_some_and(|node| holds_marks(node))
            });
            let changed = changed.into_iter().chain(marked);
            self.blocks
                .renumber(changed.collect(), &self.document, &self.numbers);
        } else {
            self.numbers = Numbers::of(&self.document);
            self.blocks
                .renumber_everything(&self.document, &self.numbers);
        }
    }

    pub fn numbers(&self) -> &Numbers {
        &self.numbers
    }

    fn lay_out_few_changed(&mut self, changes: &Changes) {
        let Extent::Known { nodes, .. } = &changes.0 else {
            return;
        };
        if nodes.len() <= PARAGRAPHS_LAID_OUT_AT_ONCE {
            for id in nodes {
                if self.blocks.is_stale(*id) {
                    self.lay_out(*id, usize::MAX);
                }
            }
        }
    }

    pub fn set_sheet(&mut self, sheet: Sheet) {
        let former = std::mem::replace(&mut self.sheet, sheet.clone());
        if former == sheet {
            return;
        }
        let changes_kind = former.paper().is_some() != sheet.paper().is_some();
        if changes_kind {
            self.blocks
                .flow_in_pages(sheet.paper().is_some(), self.note_place);
        }
        let had_other_lines = self.settings.longest_turned_line;
        self.settings.longest_turned_line = longest_turned_line(&sheet);
        let had_column_height = self.settings.column_height;
        self.settings.column_height = column_height(&sheet);
        let columns = sheet.columns();
        if changes_kind || columns != self.settings.columns {
            self.settings.columns = columns;
            self.settings.break_height = break_height(&sheet);
            self.settings.gap_above_notes = gap_above_notes(&sheet);
            self.lay_out_everything_again();
            return;
        }
        if self.settings.column_height != had_column_height {
            self.blocks.touch_all_items();
            self.blocks.measure_pictures(&self.settings);
        }
        if self.settings.longest_turned_line != had_other_lines {
            self.blocks.measure_turned_cells(&self.settings);
        }
        self.marginalia.forget();
        self.show();
    }

    pub fn set_break_labels(&mut self, labels: BreakLabels) {
        self.marginalia.labels = labels;
        self.show();
    }

    pub fn page_count(&self) -> Option<PageCount> {
        Some(PageCount {
            pages: self.blocks.flow()?.page_count(),
            is_provisional: !self.is_finished(),
        })
    }

    pub fn items_placed(&self) -> u64 {
        self.blocks.flow().map_or(0, crate::flow::Flow::placed)
    }

    pub fn cells_read(&self) -> u64 {
        self.blocks.cells_read()
    }

    pub fn cells_placed(&self) -> u64 {
        self.blocks.cells_placed()
    }

    pub fn cells_seen(&self) -> u64 {
        self.blocks.cells_seen()
    }

    pub fn rows_measured(&self) -> u64 {
        self.blocks.rows_measured()
    }

    pub fn set_styles(&mut self, styles: Arc<ResolvedStyles>) {
        if styles.generation() != self.settings.styles.generation() {
            self.settings.styles = styles;
            self.blocks.read_tables(&self.document, &self.settings);
            self.follow_headings();
            self.lay_out_everything_again();
        }
    }

    pub(crate) fn lay_out_everything_again(&mut self) {
        self.settings.epoch += 1;
        self.background.want(self.settings.epoch);
        self.marginalia.forget();
        self.blocks.mark_all_stale(&self.settings);
        self.show();
    }

    pub fn set_composition(&mut self, composition: Option<Composition>) {
        let composition = composition
            .filter(|shown| !shown.text.is_empty() && self.document.holds_position(shown.position));
        if composition == self.composition {
            return;
        }
        let previous = std::mem::replace(&mut self.composition, composition);
        for shown in previous.iter().chain(&self.composition) {
            self.blocks.mark_stale(shown.position.node);
        }
        self.show();
    }

    pub fn composition(&self) -> Option<&Composition> {
        self.composition.as_ref()
    }

    pub fn paragraph(&mut self, id: Id) -> Option<Arc<WrittenParagraph>> {
        if self.blocks.is_stale(id) {
            self.lay_out(id, usize::MAX);
            self.show();
        }
        self.blocks.written(id).cloned()
    }

    pub fn paragraphs_laid_out(&self) -> u64 {
        self.laid_out
    }

    pub fn searches_for_work(&self) -> u64 {
        self.searches
    }

    pub fn is_finished(&self) -> bool {
        self.blocks.stale_count() == 0
    }

    fn lay_out(&mut self, id: Id, likely_index: usize) {
        let together = self.blocks.written_with(id, likely_index);
        let Some(room) = self.blocks.area_of(id).map(|area| area.room.clone()) else {
            return;
        };
        let nodes = together.iter().filter_map(|(id, _)| self.blocks.node(*id));
        let nodes: Vec<_> = nodes.cloned().collect();
        let counted: Vec<_> = together
            .iter()
            .map(|(id, _)| self.blocks.counted(*id))
            .collect();
        let insertion_in = |id: Id| {
            let shown = self.composition.as_ref();
            let shown = shown.filter(|shown| shown.position.node == id)?;
            Some(Insertion {
                offset: shown.position.offset,
                text: shown.text.clone(),
            })
        };
        let sources: Vec<_> = std::iter::zip(&nodes, &together)
            .zip(&counted)
            .map(|((node, (id, _)), counted)| {
                let insertion = insertion_in(*id);
                let former = self.blocks.with_other_number(*id, &self.settings);
                Source {
                    node,
                    counted,
                    with_other_number: former.filter(|_| insertion.is_none()),
                    insertion,
                    entries: &self.settings.entries,
                }
            })
            .collect();
        let written = written_by(&mut self.typesetter, &self.settings, &sources, &room);
        let is_new = |source: &&Source<'_>| source.with_other_number.is_none();
        self.laid_out += sources.iter().filter(is_new).count() as u64;
        for ((((id, index), node), written), counted) in together
            .iter()
            .zip(&nodes)
            .zip(written)
            .zip(counted.clone())
        {
            let laid_out = LaidOut {
                node: node.clone(),
                counted,
                epoch: self.settings.epoch,
                room: room.clone(),
                written: Arc::new(written),
            };
            self.blocks.accept(*id, *index, laid_out, &self.settings);
        }
    }

    pub(crate) fn lay_out_visible(&mut self) -> bool {
        if self.sheet.paper().is_some() {
            return self.lay_out_pages(self.visible_pages());
        }
        let top = self.top - self.sheet.top_margin();
        self.lay_out_between(top, top + self.view_height)
    }

    pub(crate) fn lay_out_pages(&mut self, pages: RangeInclusive<u32>) -> bool {
        let things = self.things_on_pages(pages);
        let pieces = things.own.pieces.iter().chain(&things.repeated.pieces);
        let mut stale: Vec<(Id, usize)> = pieces
            .map(|piece| (piece.id, piece.index))
            .filter(|(id, _)| self.blocks.is_stale(*id))
            .collect();
        stale.dedup();
        for (id, index) in &stale {
            if self.blocks.is_stale(*id) {
                self.lay_out(*id, *index);
            }
        }
        !stale.is_empty()
    }

    fn lay_out_between(&mut self, top: f64, bottom: f64) -> bool {
        let mut changed = false;
        let mut grown = 0.0;
        for leaf in self.blocks.seen_between(top, bottom).leaves {
            if leaf.top + grown >= bottom && changed {
                break;
            }
            if self.blocks.is_stale(leaf.id) {
                let before = self.blocks.height_of(leaf.id);
                self.lay_out(leaf.id, leaf.index);
                if !leaf.is_in_table {
                    grown += f64::from(self.blocks.height_of(leaf.id) - before);
                }
                changed = true;
            }
        }
        changed
    }

    pub fn work_in_steps_of(&mut self, longest: Option<Duration>) {
        self.longest_step = longest;
    }

    pub fn continue_in_background(&mut self, pool: &dyn Pool, wake: &Wake) {
        if self.is_finished() {
            self.waiting.clear();
            return;
        }
        let started = Instant::now();
        if self.blocks.take_new_stale() {
            self.waiting = self.blocks.stale_leaves().into();
            self.searches += 1;
        }
        while !self.waiting.is_empty() {
            let orders = self.next_orders();
            self.background.order(orders, &self.settings, pool, wake);
            if self.is_time_up(started) {
                return;
            }
        }
    }

    fn next_orders(&mut self) -> Vec<Order> {
        let composed_in = self.composition.as_ref().map(|shown| shown.position.node);
        let mut taken = HashSet::new();
        let mut orders = Vec::new();
        while orders.len() < PARAGRAPHS_IN_A_JOB
            && let Some((index, id)) = self.waiting.pop_front()
        {
            let is_free = |id: Id| {
                self.blocks.is_stale(id)
                    && !self.background.is_ordered(id)
                    && Some(id) != composed_in
            };
            let together = self.blocks.written_with(id, index);
            if taken.contains(&id) || !together.iter().all(|(id, _)| is_free(*id)) {
                continue;
            }
            taken.extend(together.iter().map(|(id, _)| *id));
            orders.extend(self.order_of(&together));
        }
        orders
    }

    fn order_of(&self, together: &[(Id, usize)]) -> Option<Order> {
        let (first, _) = together.first()?;
        let paragraphs = together.iter().map(|&(id, index)| {
            Some(Ordered {
                id,
                index,
                node: self.blocks.node(id)?.clone(),
                counted: self.blocks.counted(id),
                with_other_number: self.blocks.with_other_number(id, &self.settings),
            })
        });
        Some(Order {
            paragraphs: paragraphs.collect::<Option<_>>()?,
            room: self.blocks.area_of(*first)?.room.clone(),
        })
    }

    fn is_time_up(&self, started: Instant) -> bool {
        self.longest_step
            .is_some_and(|longest| started.elapsed() >= longest)
    }

    pub fn take_finished(&mut self) -> Progress {
        let started = Instant::now();
        let composed_in = self.composition.as_ref().map(|shown| shown.position.node);
        let mut changed = false;
        let mut was_rejected = false;
        while let Some(job) = self.background.take_finished_job() {
            for together in job {
                let is_composed = |one: &Finished| Some(one.id) == composed_in;
                if !together.iter().any(is_composed) {
                    let is_accepted = self.blocks.accept_together(together, &self.settings);
                    changed |= is_accepted;
                    was_rejected |= !is_accepted;
                }
            }
            if self.is_time_up(started) {
                break;
            }
        }
        for id in self.blocks.stale_pictures_with_captions() {
            self.lay_out(id, usize::MAX);
            changed = true;
        }
        if changed {
            self.show();
        }
        Progress {
            changed: changed || was_rejected || !self.waiting.is_empty(),
            finished: self.is_finished(),
            pages: self.page_count(),
        }
    }
}

fn longest_turned_line(sheet: &Sheet) -> f32 {
    sheet
        .paper()
        .map_or(LONGEST_LINE_WITHOUT_PAGES, |paper| paper.column_height())
}

fn column_height(sheet: &Sheet) -> Option<f32> {
    sheet.paper().map(|paper| paper.column_height())
}

fn gap_above_notes(sheet: &Sheet) -> f32 {
    match sheet {
        Sheet::Endless { .. } => NOTES_GAP,
        Sheet::Pages(_) => 0.0,
    }
}

fn break_height(sheet: &Sheet) -> f32 {
    match sheet {
        Sheet::Endless { .. } => BREAK_HEIGHT_WITHOUT_PAGES,
        Sheet::Pages(_) => 0.0,
    }
}
