use crate::background::{Background, Order, PageCount, Pool, Progress, Wake};
use crate::blocks::{Blocks, Settings, written_by};
use crate::changes::{Changes, Extent};
use crate::marginalia::{BreakLabels, Marginalia};
use crate::sheet::Sheet;
use crate::view::Anchor;
use crate::written::{Insertion, WrittenParagraph};
use scribe_core::{Document, Id, Position, ResolvedStyles};
use scribe_text::Typesetter;
use std::ops::RangeInclusive;
use std::sync::Arc;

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
            document,
            blocks: Blocks::new(typesetter.clone()),
            sheet,
            composition: None,
            anchor: None,
            top: 0.0,
            view_height: f64::from(view_height),
            settings: Settings {
                styles,
                columns: sheet.columns(),
                break_height: break_height(&sheet),
                epoch: 0,
            },
            marginalia: Marginalia::default(),
            background: Background::new(&typesetter),
            typesetter,
            laid_out: 0,
        };
        let Self {
            blocks,
            document,
            settings,
            ..
        } = &mut layout;
        blocks.flow_in_pages(sheet.paper().is_some());
        blocks.update(document, &Changes::unknown(), settings);
        layout.show();
        layout
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn update(&mut self, document: Document, changes: &Changes) {
        self.document = document;
        self.blocks.update(&self.document, changes, &self.settings);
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
        let former = std::mem::replace(&mut self.sheet, sheet);
        if former == sheet {
            return;
        }
        let changes_kind = former.paper().is_some() != sheet.paper().is_some();
        if changes_kind {
            self.blocks.flow_in_pages(sheet.paper().is_some());
        }
        let columns = sheet.columns();
        if changes_kind || columns != self.settings.columns {
            self.settings.columns = columns;
            self.settings.break_height = break_height(&sheet);
            self.lay_out_everything_again();
            return;
        }
        let column_height = |sheet: &Sheet| sheet.paper().map(|paper| paper.column_height());
        if column_height(&former) != column_height(&sheet) {
            self.blocks.touch_all_items();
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
            self.lay_out_everything_again();
        }
    }

    fn lay_out_everything_again(&mut self) {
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

    pub fn is_finished(&self) -> bool {
        self.blocks.stale_count() == 0
    }

    fn lay_out(&mut self, id: Id, likely_index: usize) {
        let insertion = self
            .composition
            .as_ref()
            .filter(|shown| shown.position.node == id)
            .map(|shown| Insertion {
                offset: shown.position.offset,
                text: shown.text.clone(),
            });
        let (settings, typesetter) = (&self.settings, &mut self.typesetter);
        self.blocks
            .lay_out(id, likely_index, settings, |node, room| {
                written_by(typesetter, settings, (node, room), insertion)
            });
        self.laid_out += 1;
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
            self.lay_out(*id, *index);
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

    pub fn continue_in_background(&mut self, pool: &dyn Pool, wake: &Wake) {
        if self.is_finished() {
            return;
        }
        let composed_in = self.composition.as_ref().map(|shown| shown.position.node);
        let orders: Vec<Order> = self
            .blocks
            .stale_leaves()
            .into_iter()
            .filter(|(_, id, _)| !self.background.is_ordered(*id) && Some(*id) != composed_in)
            .filter_map(|(index, id, node)| {
                Some(Order {
                    id,
                    index,
                    room: self.blocks.area_of(id)?.room.clone(),
                    node: node.clone(),
                })
            })
            .collect();
        self.background.order(orders, &self.settings, pool, wake);
    }

    pub fn take_finished(&mut self) -> Progress {
        let composed_in = self.composition.as_ref().map(|shown| shown.position.node);
        let mut changed = false;
        for paragraph in self.background.take_finished() {
            if self.blocks.is_stale(paragraph.id) && Some(paragraph.id) != composed_in {
                changed |= self.blocks.accept(
                    paragraph.id,
                    paragraph.index,
                    paragraph.laid_out,
                    &self.settings,
                );
            }
        }
        if changed {
            self.show();
        }
        Progress {
            changed,
            finished: self.is_finished(),
            pages: self.page_count(),
        }
    }
}

fn break_height(sheet: &Sheet) -> f32 {
    match sheet {
        Sheet::Endless { .. } => BREAK_HEIGHT_WITHOUT_PAGES,
        Sheet::Pages(_) => 0.0,
    }
}
