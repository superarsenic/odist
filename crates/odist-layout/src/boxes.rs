use crate::document_layout::DocumentLayout;
use crate::flow::Part;
use crate::places::Things;
use crate::units::layout_units;
use crate::written::{Room, text_look};
use odist_core::style::BoxEdge;
use odist_core::style::ResolvedBox;
use odist_core::{
    ColorChoice, Id, Look, Marks, Node, NodeKind, ResolvedStyles, StyleRef, attribute,
};
use odist_scene::{Point, Rectangle};
use odist_text::{LayoutStyle, ParagraphLayout, Typesetter};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) const BOX_MARGIN: f32 = 6.0;
const BOX_PADDING: f32 = 8.0;
const SIDE_PADDING: f32 = 14.0;
const FIELD_MARGIN: f32 = 4.0;
const BAR: f32 = 3.0;
const LABEL_SIZE: f32 = 0.85;
const NARROWEST_BOX_TEXT: f32 = 8.0;
const KNOWN_LABELS: usize = 1_000;

#[derive(Clone, Debug)]
pub(crate) struct Area {
    pub(crate) left: f32,
    pub(crate) columns: u8,
    pub(crate) room: Room,
    pub(crate) boxed: Arc<Marks>,
    pub(crate) emphasis: Look,
}

impl Area {
    fn inside_box(&self, boxed: Marks, side: f32) -> Self {
        let boxed = Arc::new(boxed);
        let width = (self.room.width - 2.0 * side).max(NARROWEST_BOX_TEXT);
        Self {
            left: self.left + side,
            columns: self.columns,
            room: Room {
                is_in_note: self.room.is_in_note,
                width,
                text: emphasized(&boxed, self.emphasis),
                turned: None,
                tallest_picture: None,
            },
            boxed,
            emphasis: self.emphasis,
        }
    }

    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.left == other.left
            && self.columns == other.columns
            && self.room.width == other.room.width
            && self.room.turned == other.room.turned
            && (Arc::ptr_eq(&self.room.text, &other.room.text) || self.room.text == other.room.text)
    }
}

pub(crate) fn emphasized(boxed: &Arc<Marks>, emphasis: Look) -> Arc<Marks> {
    if emphasis == Look::default() {
        return boxed.clone();
    }
    let mut marks = (**boxed).clone();
    marks.look |= emphasis;
    Arc::new(marks)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spacing {
    pub(crate) margin: f32,
    pub(crate) padding: f32,
    pub(crate) side: f32,
}

impl Spacing {
    fn of(node: &Node) -> Self {
        if node.is_field() {
            return Self {
                margin: FIELD_MARGIN,
                padding: 0.0,
                side: 0.0,
            };
        }
        Self {
            margin: BOX_MARGIN,
            padding: BOX_PADDING,
            side: SIDE_PADDING,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Framing {
    pub(crate) spacing: Spacing,
    pub(crate) style: ResolvedBox,
    pub(crate) has_own_color: bool,
    left: f32,
    width: f32,
    label: Option<Arc<ParagraphLayout>>,
}

impl Framing {
    pub(crate) fn around(
        styles: &ResolvedStyles,
        callout: &Node,
        outer: &Area,
        labels: &mut Labels,
    ) -> (Self, Area) {
        let style = styles.callout(callout);
        let spacing = Spacing::of(callout);
        let text = style.look.text_within((*outer.boxed).clone());
        let inside = outer.inside_box(text, spacing.side);
        let label = style.label.as_ref();
        let own = callout.attributes.get(attribute::CALLOUT_COLOR);
        let framing = Self {
            spacing,
            left: outer.left,
            width: outer.room.width,
            label: label.map(|text| labels.written(styles, text, &inside.room)),
            has_own_color: own
                .and_then(|value| value.as_str())
                .and_then(ColorChoice::from_text)
                .is_some(),
            style,
        };
        (framing, inside)
    }

    pub(crate) fn sides(&self) -> (f32, f32) {
        (self.left, self.width)
    }

    pub(crate) fn height_above_text(&self) -> f32 {
        self.spacing.padding + self.label.as_ref().map_or(0.0, |label| label.height())
    }
}

pub(crate) struct Labels {
    typesetter: Typesetter,
    known: HashMap<Arc<str>, Vec<(Room, Arc<ParagraphLayout>)>>,
}

impl Labels {
    pub(crate) fn new(typesetter: Typesetter) -> Self {
        Self {
            typesetter,
            known: HashMap::new(),
        }
    }

    pub(crate) fn forget(&mut self) {
        self.known.clear();
    }

    fn written(
        &mut self,
        styles: &ResolvedStyles,
        text: &Arc<str>,
        room: &Room,
    ) -> Arc<ParagraphLayout> {
        if self.known.len() > KNOWN_LABELS {
            self.forget();
        }
        let known = self.known.entry(text.clone()).or_default();
        if let Some((_, label)) = known.iter().find(|(known, _)| known.lays_out_like(room)) {
            return label.clone();
        }
        let look = text_look(
            styles,
            Cow::Borrowed(styles.paragraph(StyleRef::Body)),
            &room.text,
        );
        let style = LayoutStyle {
            size: layout_units(look.font_size) * LABEL_SIZE,
            family: look.font_family.clone(),
            look: label_look(&room.text),
            ..LayoutStyle::default()
        };
        let label = self.typesetter.lay_out(text, &style, &[], Some(room.width));
        let label = Arc::new(label);
        known.push((room.clone(), label.clone()));
        label
    }
}

fn label_look(around: &Marks) -> Look {
    if around.look.contains(Look::ITALIC) {
        Look::BOLD | Look::ITALIC
    } else {
        Look::BOLD
    }
}

pub(crate) struct ShownBox<'a> {
    pub(crate) id: Id,
    pub(crate) framing: &'a Framing,
    pub(crate) areas: Vec<PlacedArea>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedArea {
    pub(crate) x: f32,
    pub(crate) top: f64,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl PlacedArea {
    pub(crate) fn seen_from(&self, top: f64) -> Rectangle {
        Rectangle::new(self.x, (self.top - top) as f32, self.width, self.height)
    }
}

impl ShownBox<'_> {
    pub(crate) fn label(&self) -> Option<(&Arc<ParagraphLayout>, PlacedArea)> {
        let label = self.framing.label.as_ref()?;
        let first = self.areas.first()?;
        let Spacing { padding, side, .. } = self.framing.spacing;
        let area = PlacedArea {
            x: first.x + side,
            top: first.top + f64::from(padding),
            width: (first.width - 2.0 * side).max(NARROWEST_BOX_TEXT),
            height: label.height(),
        };
        Some((label, area))
    }

    pub(crate) fn lines(&self, right_to_left: bool, thinnest: f32) -> Vec<PlacedArea> {
        let edge = self.framing.style.look.edge;
        let (left, right, thickness) = match edge {
            BoxEdge::None => return Vec::new(),
            BoxEdge::Start => (!right_to_left, right_to_left, BAR),
            BoxEdge::Sides => (true, true, BAR),
            BoxEdge::Box => (true, true, 1.0),
        };
        let thickness = thickness.max(thinnest);
        let mut lines = Vec::new();
        for area in &self.areas {
            let side = PlacedArea {
                width: thickness,
                ..*area
            };
            if left {
                lines.push(side);
            }
            if right {
                let x = area.x + area.width - thickness;
                lines.push(PlacedArea { x, ..side });
            }
        }
        if let (BoxEdge::Box, [first, .., last] | [first @ last]) = (edge, &self.areas[..]) {
            let height = thickness;
            let bottom = last.top + f64::from(last.height - height);
            lines.push(PlacedArea { height, ..*first });
            lines.push(PlacedArea {
                height,
                top: bottom,
                ..*last
            });
        }
        lines
    }
}

impl DocumentLayout {
    pub fn box_areas(&self, callout: Id) -> Vec<Rectangle> {
        let shown = self.shown_box(callout);
        let areas = shown.map_or_else(Vec::new, |shown| shown.areas);
        areas.iter().map(|area| area.seen_from(self.top)).collect()
    }

    pub fn box_label_area(&self, callout: Id) -> Option<Rectangle> {
        let shown = self.shown_box(callout)?;
        let (_, area) = shown.label()?;
        Some(area.seen_from(self.top))
    }

    pub fn box_label_at(&self, point: Point) -> Option<Id> {
        let is_hit = |shown: &ShownBox<'_>| {
            let is_box = self.blocks.node(shown.id);
            let is_box = is_box.is_some_and(|node| node.kind == NodeKind::Callout);
            let label = shown.label().filter(|_| is_box);
            label.is_some_and(|(_, area)| {
                let area = area.seen_from(self.top);
                (area.x..area.right()).contains(&point.x)
                    && (area.y..area.bottom()).contains(&point.y)
            })
        };
        let hit = self
            .visible_boxes(&self.things_in_view().own)
            .into_iter()
            .find(is_hit)?;
        Some(hit.id)
    }

    pub(crate) fn visible_boxes(&self, things: &Things<'_>) -> Vec<ShownBox<'_>> {
        let bottom = self.top + self.view_height;
        let is_visible =
            |area: &PlacedArea| area.top < bottom && area.top + f64::from(area.height) > self.top;
        let around = self.boxes_around_the_pages();
        let around = around.into_iter().filter_map(|id| self.shown_box(id));
        let inside = self.boxes_in(things).into_iter();
        let mut boxes: Vec<ShownBox<'_>> = around
            .chain(inside)
            .filter(|shown| shown.areas.iter().any(is_visible))
            .collect();
        boxes.sort_by_key(|shown| self.blocks.depth_of(shown.id));
        boxes
    }

    pub(crate) fn boxes_in(&self, things: &Things<'_>) -> Vec<ShownBox<'_>> {
        let boxes = things.boxes.iter().filter_map(|placed| {
            Some(ShownBox {
                id: placed.id,
                framing: self.blocks.framing(placed.id)?,
                areas: placed.areas.clone(),
            })
        });
        boxes.collect()
    }

    fn boxes_around_the_pages(&self) -> Vec<Id> {
        let Some(flow) = self.blocks.flow() else {
            return Vec::new();
        };
        let mut found: Vec<Id> = Vec::new();
        let mut add = |id: Id| {
            if self.blocks.framing(id).is_some() && !found.contains(&id) {
                found.push(id);
            }
        };
        let units = self.visible_pages().flat_map(|page| flow.units_on(page));
        for (order, key) in units.filter_map(|index| flow.key(index)).enumerate() {
            if order == 0 {
                self.blocks.ancestors(key.id).for_each(&mut add);
            }
            if key.part == Part::Start {
                add(key.id);
            }
        }
        found
    }

    fn shown_box(&self, id: Id) -> Option<ShownBox<'_>> {
        let framing = self.blocks.framing(id)?;
        let areas = if self.sheet.paper().is_some() {
            self.paged_box_areas(id)?
        } else {
            let top = self.sheet.top_margin() + self.blocks.top_of(id)?;
            vec![self.box_area_at(id, top, 0.0)?]
        };
        Some(ShownBox { id, framing, areas })
    }

    pub(crate) fn box_area_at(&self, id: Id, top: f64, x: f32) -> Option<PlacedArea> {
        let framing = self.blocks.framing(id)?;
        let above = self.blocks.above(id) - framing.height_above_text();
        Some(PlacedArea {
            x: x + framing.left,
            top: top + f64::from(above),
            width: framing.width,
            height: self.blocks.height_of(id) - above - framing.spacing.margin,
        })
    }
}
