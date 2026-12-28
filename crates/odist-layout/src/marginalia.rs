use crate::document_layout::DocumentLayout;
use crate::line_numbers::Digits;
use crate::paged::left_of;
use crate::units::layout_units;
use odist_core::{Id, PageNumberPosition, ParagraphBreak, ResolvedStyles, StyleRef};
use odist_scene::Rectangle;
use odist_text::{LayoutStyle, ParagraphLayout, Typesetter};
use std::collections::HashMap;
use std::sync::Arc;

const PAGE_NUMBER_SIZE: f32 = 0.85;
const BREAK_LABEL_SIZE: f32 = 0.7;
const MISSING_PICTURE: &str = "This image is missing or damaged";
const PAGE_MARK_DISTANCE: f32 = 6.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BreakLabels {
    pub page: Arc<str>,
    pub section: Arc<str>,
    pub section_on_new_page: Arc<str>,
    pub page_from_style: Arc<str>,
}

impl Default for BreakLabels {
    fn default() -> Self {
        Self {
            page: "Page break".into(),
            section: "Section break".into(),
            section_on_new_page: "Section break, new page".into(),
            page_from_style: "Page break from the style".into(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Marginalia {
    pub(crate) labels: BreakLabels,
    missing_picture_text: Option<Arc<str>>,
    missing_pictures: HashMap<(u32, u32), Option<Arc<ParagraphLayout>>>,
    numbers: HashMap<u32, Arc<ParagraphLayout>>,
    written_labels: HashMap<Arc<str>, Arc<ParagraphLayout>>,
    pub(crate) digits: Digits,
}

impl Marginalia {
    pub(crate) fn forget(&mut self) {
        self.missing_pictures.clear();
        self.numbers.clear();
        self.written_labels.clear();
    }

    pub(crate) fn number(&self, page: u32) -> Option<&Arc<ParagraphLayout>> {
        self.numbers.get(&page)
    }

    pub(crate) fn say_of_missing_pictures(&mut self, text: Arc<str>) {
        self.missing_picture_text = Some(text);
        self.missing_pictures.clear();
    }

    pub(crate) fn missing_picture(&self, area: Rectangle) -> Option<&Arc<ParagraphLayout>> {
        self.missing_pictures.get(&whole_size(area))?.as_ref()
    }

    fn label(&self, text: &str) -> Option<&Arc<ParagraphLayout>> {
        self.written_labels.get(text)
    }

    fn text_of(&self, kind: ParagraphBreak, is_from_style: bool) -> &Arc<str> {
        match kind {
            _ if is_from_style => &self.labels.page_from_style,
            ParagraphBreak::Page => &self.labels.page,
            ParagraphBreak::Section => &self.labels.section,
            ParagraphBreak::PageSection => &self.labels.section_on_new_page,
        }
    }
}

fn small_text(
    typesetter: &mut Typesetter,
    styles: &ResolvedStyles,
    text: &str,
    (share, max_width): (f32, Option<f32>),
) -> Arc<ParagraphLayout> {
    let body = styles.paragraph(StyleRef::Body);
    let style = LayoutStyle {
        size: layout_units(body.font_size) * share,
        family: body.font_family.clone(),
        ..LayoutStyle::default()
    };
    Arc::new(typesetter.lay_out(text, &style, &[], max_width))
}

fn whole_size(area: Rectangle) -> (u32, u32) {
    (area.width as u32, area.height as u32)
}

pub(crate) struct BreakMark {
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) middle: f64,
    pub(crate) label: Option<Arc<ParagraphLayout>>,
}

impl DocumentLayout {
    pub(crate) fn prepare_marginalia(&mut self) {
        self.prepare_missing_pictures();
        self.marginalia.digits.prepare(&mut self.typesetter);
        let pages = self.visible_pages();
        let marginalia = &mut self.marginalia;
        marginalia.numbers.retain(|page, _| pages.contains(page));
        for page in pages {
            let text = self
                .sheet
                .paper()
                .and_then(|paper| paper.setup().page_number(paper.pages_before + page));
            if let Some(text) = text {
                marginalia.numbers.entry(page).or_insert_with(|| {
                    let styles = &self.settings.styles;
                    small_text(
                        &mut self.typesetter,
                        styles,
                        &text,
                        (PAGE_NUMBER_SIZE, None),
                    )
                });
            }
        }
        for item in self.visible_items() {
            let Some(text) = self.break_text(item).cloned() else {
                continue;
            };
            let styles = &self.settings.styles;
            let typesetter = &mut self.typesetter;
            let labels = &mut self.marginalia.written_labels;
            labels.entry(text).or_insert_with_key(|text| {
                small_text(typesetter, styles, text, (BREAK_LABEL_SIZE, None))
            });
        }
    }

    fn prepare_missing_pictures(&mut self) {
        if !self.blocks.holds_pictures() {
            self.marginalia.missing_pictures.clear();
            return;
        }
        let sizes = self.sizes_of_visible_pictures();
        let known = &mut self.marginalia.missing_pictures;
        known.retain(|size, _| sizes.contains(size));
        let text = self.marginalia.missing_picture_text.as_deref();
        let text = text.unwrap_or(MISSING_PICTURE);
        for size in sizes {
            known.entry(size).or_insert_with(|| {
                let (width, height) = (size.0 as f32, size.1 as f32);
                let styles = &self.settings.styles;
                let within = (1.0, Some(width));
                let label = small_text(&mut self.typesetter, styles, text, within);
                (label.lines().len() == 1 || label.height() <= height).then_some(label)
            });
        }
    }

    fn sizes_of_visible_pictures(&self) -> Vec<(u32, u32)> {
        let things = self.things_in_view();
        let mut shown = self.shown(&things.own.pieces);
        shown.extend(self.shown(&things.repeated.pieces));
        let pictures = shown.iter().filter(|shown| shown.written.is_picture());
        let areas = pictures.flat_map(|shown| shown.objects().map(move |object| (shown, object)));
        areas
            .map(|(shown, object)| whole_size(shown.place(object.area)))
            .collect()
    }

    pub fn page_number_area(&self, page: u32) -> Option<Rectangle> {
        let paper = self.sheet.paper()?;
        let line = self.marginalia.number(page)?.lines().first()?;
        let sheet = self.page_area(page)?;
        let position = paper.setup().page_number_position;
        let band = if position.is_at_the_top() {
            paper.margin_top
        } else {
            paper.margin_bottom
        };
        let band_top = if position.is_at_the_top() {
            sheet.y
        } else {
            sheet.bottom() - band
        };
        let room = paper.column_width(1) - line.width;
        let x = match position {
            PageNumberPosition::TopLeft | PageNumberPosition::BottomLeft => 0.0,
            PageNumberPosition::TopCenter | PageNumberPosition::BottomCenter => room / 2.0,
            PageNumberPosition::TopRight | PageNumberPosition::BottomRight => room,
        };
        let y = band_top + (band - line.height) / 2.0;
        let x = paper.page_left(page) + x;
        Some(Rectangle::new(x, y, line.width, line.height))
    }

    fn visible_items(&self) -> Vec<Id> {
        let items = self.blocks.items();
        let children = items.children();
        if let Some(flow) = self.blocks.flow() {
            let on_pages = self.visible_pages().flat_map(|page| flow.units_on(page));
            let mut units: Vec<usize> = on_pages.collect();
            units.dedup();
            let with_break = |unit: &usize| flow.units()[*unit].break_before.is_some();
            let keys = units.into_iter().filter(with_break);
            return keys.filter_map(|unit| Some(flow.key(unit)?.id)).collect();
        }
        let top = self.top - self.sheet.top_margin();
        let first = items.index_at(top).unwrap_or(0);
        (first..items.len())
            .take_while(|&index| items.top(index) < top + self.view_height)
            .map(|index| children[index])
            .collect()
    }

    fn break_text(&self, item: Id) -> Option<&Arc<str>> {
        let kind = self.blocks.break_before(item)?;
        let is_from_style = self.blocks.node(item)?.own_break().is_none();
        let is_labelled = self.sheet.paper().is_none() || kind.starts_page();
        is_labelled.then(|| self.marginalia.text_of(kind, is_from_style))
    }

    pub(crate) fn visible_breaks(&self) -> Vec<BreakMark> {
        self.visible_items()
            .into_iter()
            .filter_map(|item| self.break_mark(item))
            .collect()
    }

    fn break_mark(&self, item: Id) -> Option<BreakMark> {
        let kind = self.blocks.break_before(item)?;
        let text = self.break_text(item);
        let label = text.and_then(|text| self.marginalia.label(text)).cloned();
        let (left, middle) = self.place_of_break(item, kind)?;
        Some(BreakMark {
            left,
            right: left + self.item_width(item),
            middle,
            label,
        })
    }

    fn item_width(&self, item: Id) -> f32 {
        let columns = self.blocks.area_of(item).map_or(1, |area| area.columns);
        self.settings.columns.width(columns)
    }

    fn place_of_break(&self, item: Id, kind: ParagraphBreak) -> Option<(f32, f64)> {
        let (Some(paper), Some(flow)) = (self.sheet.paper(), self.blocks.flow()) else {
            let top = self.sheet.top_margin() + self.blocks.top_of(item)?;
            return Some((0.0, top + f64::from(self.settings.break_height) / 2.0));
        };
        let start = flow.units().get(self.blocks.unit_index(item)?)?.at();
        let above_text = if kind.starts_page() {
            -PAGE_MARK_DISTANCE
        } else {
            start.row.top + start.y
        };
        let left = left_of(paper, start.row.page, start.column, start.row.columns);
        let top = paper.text_top(start.row.page);
        Some((left, top + f64::from(above_text)))
    }
}
