use crate::contents_block::{WrittenContents, WrittenEntry, is_contents, label_without_entries};
use crate::custom_block::custom_block_label;
use crate::footnotes::{Counted, write_mark};
use crate::markers::{Marker, ink_end};
use crate::picture::{Picture, PictureInText, Size};
use crate::turned::{TurnedText, Turning};
use crate::units::layout_units;
use odist_core::style::{LineSpacingRule, ParagraphLook, TabKind, TabStop, USUAL_TAB_DISTANCE};
use odist_core::{
    Alignment, CharOffset, ColorChoice, Headings, Id, InlineObject, Look, Marks, Node, NodeKind,
    ResolvedStyles, StyleRef,
};
use odist_scene::{Point, Rectangle};
use odist_text::{
    LayoutStyle, LineSpacing, LineSpacingMode, ObjectBox, ParagraphLayout, SpanStyle, StackedPart,
    StyledSpan, TabAlignment, TabPlace, Tabs, TextAlignment, Typesetter,
};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

const TENTHS_OF_A_POINT: f64 = 10.0;
const SPACE_BEFORE_PAGE_NUMBER: f32 = 1.0;
pub(crate) const UNWRAPPED: f32 = 100_000.0;
const NARROWEST_TEXT: f32 = 8.0;
pub(crate) const LARGEST_INDENT_SHARE: f32 = 0.6;
const INDENT_PER_LEVEL: f32 = 2.0;
const AVERAGE_ADVANCE: f32 = 0.5;
const NATURAL_LINE: f32 = 1.36;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PaintChoice {
    pub(crate) color: Option<ColorChoice>,
    pub(crate) highlight: Option<ColorChoice>,
    pub(crate) link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Insertion {
    pub(crate) offset: CharOffset,
    pub(crate) text: Arc<str>,
}

impl Insertion {
    fn length(&self) -> u32 {
        u32::try_from(self.text.chars().count()).unwrap_or(u32::MAX)
    }

    pub(crate) fn end(&self) -> CharOffset {
        CharOffset(self.offset.0 + self.length())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Room {
    pub(crate) width: f32,
    pub(crate) text: Arc<Marks>,
    pub(crate) turned: Option<Turning>,
    pub(crate) tallest_picture: Option<f32>,
    pub(crate) is_in_note: bool,
}

impl Room {
    pub(crate) fn lays_out_like(&self, other: &Self) -> bool {
        let shape = |marks: &Marks| (marks.look, marks.size_tenths);
        self.width == other.width
            && self.turned == other.turned
            && self.tallest_picture == other.tallest_picture
            && self.is_in_note == other.is_in_note
            && (Arc::ptr_eq(&self.text, &other.text)
                || (shape(&self.text) == shape(&other.text) && self.text.font == other.text.font))
    }
}

pub(crate) fn text_look<'a>(
    styles: &ResolvedStyles,
    mut look: Cow<'a, ParagraphLook>,
    around: &Marks,
) -> Cow<'a, ParagraphLook> {
    let flags = [Look::BOLD, Look::ITALIC].map(|flag| around.look.contains(flag));
    if flags == [false; 2] && around.font.is_none() && around.size_tenths.is_none() {
        return look;
    }
    let changed = look.to_mut();
    changed.bold |= flags[0];
    changed.italic |= flags[1];
    if let Some(font) = &around.font {
        changed.font_family = font.clone();
    }
    if let Some(tenths) = around.size_tenths {
        let body = styles.paragraph(StyleRef::Body).font_size;
        changed.font_size *= f64::from(tenths) / TENTHS_OF_A_POINT / body;
    }
    look
}

#[derive(Clone)]
pub(crate) struct Source<'a> {
    pub(crate) node: &'a Node,
    pub(crate) counted: &'a Counted,
    pub(crate) insertion: Option<Insertion>,
    pub(crate) with_other_number: Option<Arc<WrittenParagraph>>,
    pub(crate) entries: &'a Arc<Headings>,
}

#[derive(Clone, Debug)]
pub(crate) enum ObjectKind {
    Picture {
        asset: Arc<str>,
        whole: f32,
    },
    Note {
        note: Id,
        label: Arc<ParagraphLayout>,
    },
    Unknown,
}

impl ObjectKind {
    pub(crate) fn asset(&self) -> Option<&Arc<str>> {
        match self {
            Self::Picture { asset, .. } => Some(asset),
            Self::Note { .. } | Self::Unknown => None,
        }
    }

    pub(crate) fn note(&self) -> Option<Id> {
        match self {
            Self::Note { note, .. } => Some(*note),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct WrittenObject {
    pub(crate) offset: CharOffset,
    pub(crate) line: usize,
    pub(crate) area: Rectangle,
    pub(crate) kind: ObjectKind,
}

impl WrittenObject {
    fn on_its_own_line(
        picture: Picture,
        size: Size,
        look: &ParagraphLook,
        layout: &ParagraphLayout,
    ) -> Self {
        let spare = (layout.max_width().unwrap_or(size.width) - size.width).max(0.0);
        let is_at_the_right = (look.alignment == Alignment::End) != layout.is_right_to_left();
        let left = match look.alignment {
            Alignment::Center => spare / 2.0,
            _ if is_at_the_right => spare,
            _ => 0.0,
        };
        Self {
            offset: CharOffset(0),
            line: 0,
            kind: ObjectKind::Picture {
                asset: picture.asset,
                whole: layout.max_width().unwrap_or(size.width),
            },
            area: Rectangle::new(left, 0.0, size.width, size.height),
        }
    }
}

#[derive(Debug)]
pub struct WrittenParagraph {
    layout: Arc<ParagraphLayout>,
    left: f32,
    marker: Option<Marker>,
    note_number: Option<Marker>,
    turned: Option<TurnedText>,
    insertion: Option<Insertion>,
    paints: Vec<PaintChoice>,
    objects: Vec<WrittenObject>,
    is_picture: bool,
    is_line: bool,
    label: Option<Arc<ParagraphLayout>>,
    contents: Option<WrittenContents>,
}

impl WrittenParagraph {
    pub(crate) fn new(
        typesetter: &mut Typesetter,
        styles: &ResolvedStyles,
        source: Source<'_>,
        room: &Room,
    ) -> Self {
        let Source {
            node,
            counted,
            insertion,
            with_other_number,
            entries,
        } = source;
        let look = &*text_look(styles, styles.paragraph_of(node), &room.text);
        let column = Column::of(styles, look, node, room);
        let style = layout_style(look, &column);
        if node.kind == NodeKind::HorizontalLine && insertion.is_none() {
            return Self::of_line(typesetter, style, &column);
        }
        if let Some(picture) = Picture::of(node) {
            return Self::of_picture(typesetter, picture, (look, style), (&column, room));
        }
        if is_contents(node)
            && let Some(written) = Self::of_contents(typesetter, styles, entries, (node, room))
        {
            return written;
        }
        let may_be_labelled = node.list().is_none() && room.turned.is_none() && insertion.is_none();
        if let Some(label) = custom_block_label(node)
            .filter(|_| may_be_labelled)
            .or_else(|| label_without_entries(node, entries))
        {
            return Self::of_custom_block(typesetter, &label, style, &column);
        }
        let item = node.list().filter(|_| room.turned.is_none());
        let marker_beside = |layout: &ParagraphLayout, typesetter: &mut Typesetter| {
            item.and_then(|item| {
                Marker::beside(layout, typesetter, &style, (item, counted.in_list))
            })
        };
        let note_number_beside = |layout: &ParagraphLayout, typesetter: &mut Typesetter| {
            let number = counted.of_note.filter(|_| room.turned.is_none())?;
            Marker::of_note(layout, typesetter, &style, (number, column.list_indent))
        };
        if let Some(written) = with_other_number {
            return Self {
                layout: written.layout.clone(),
                left: written.left,
                marker: marker_beside(&written.layout, typesetter),
                note_number: note_number_beside(&written.layout, typesetter),
                turned: None,
                insertion: None,
                paints: written.paints.clone(),
                objects: written.objects.clone(),
                is_picture: false,
                is_line: false,
                label: None,
                contents: None,
            };
        }
        let mut paints = Vec::new();
        let mut kinds = Vec::new();
        let objects = ObjectRoom {
            text_size: style.size,
            available: column.width,
            tallest: room.tallest_picture,
        };
        let mut shown = |offset: CharOffset, object: &InlineObject, span: &SpanStyle| {
            let number = counted.number_at(offset);
            let Some((note, number)) = object.footnote().zip(number) else {
                return objects.shown(object, span);
            };
            let em = span.size.unwrap_or(style.size);
            let (label, boxed) = write_mark(typesetter, &style, number, em);
            (ObjectKind::Note { note, label }, boxed)
        };
        let spans = styled_spans(
            (styles, &mut shown),
            node,
            insertion.as_ref(),
            (&mut paints, &mut kinds),
        );
        let layout = typesetter.lay_out(
            &shown_text(node, insertion.as_ref()),
            &style,
            &spans,
            Some(column.width),
        );
        let left = if layout.is_right_to_left() {
            column.end
        } else {
            column.start
        };
        let marker = marker_beside(&layout, typesetter);
        let note_number = note_number_beside(&layout, typesetter);
        Self {
            objects: placed_objects(&layout, &kinds),
            layout: Arc::new(layout),
            left,
            marker,
            note_number,
            turned: None,
            insertion,
            paints,
            is_picture: false,
            is_line: false,
            label: None,
            contents: None,
        }
    }

    fn of_picture(
        typesetter: &mut Typesetter,
        picture: Picture,
        (look, style): (&ParagraphLook, LayoutStyle),
        (column, room): (&Column, &Room),
    ) -> Self {
        let size = picture.size(column.width, room.tallest_picture);
        let style = LayoutStyle {
            line_spacing: LineSpacing {
                mode: LineSpacingMode::Exactly,
                value: size.height,
            },
            first_line_indent: 0.0,
            ..style
        };
        let layout = typesetter.lay_out("", &style, &[], Some(column.width));
        Self {
            objects: vec![WrittenObject::on_its_own_line(picture, size, look, &layout)],
            is_picture: true,
            is_line: false,
            left: column.start,
            layout: Arc::new(layout),
            marker: None,
            note_number: None,
            turned: None,
            insertion: None,
            paints: Vec::new(),
            label: None,
            contents: None,
        }
    }

    fn of_line(typesetter: &mut Typesetter, style: LayoutStyle, column: &Column) -> Self {
        let style = LayoutStyle {
            first_line_indent: 0.0,
            ..style
        };
        Self {
            layout: Arc::new(typesetter.lay_out("", &style, &[], Some(column.width))),
            left: column.start,
            marker: None,
            note_number: None,
            turned: None,
            insertion: None,
            paints: Vec::new(),
            objects: Vec::new(),
            is_picture: false,
            is_line: true,
            label: None,
            contents: None,
        }
    }

    fn of_contents(
        typesetter: &mut Typesetter,
        styles: &ResolvedStyles,
        source: &Arc<Headings>,
        (node, room): (&Node, &Room),
    ) -> Option<Self> {
        let mut entries = Vec::new();
        let mut parts = Vec::new();
        let mut lines = 0;
        let mut space_below = 0.0;
        let mut numbered = Vec::new();
        let has_numbers = node.shows_page_numbers() && room.turned.is_none();
        let pages = source.pages.as_ref().filter(|_| has_numbers);
        for entry in source.shown(node) {
            let look = styles.paragraph(StyleRef::Contents(entry.level));
            let look = &*text_look(styles, Cow::Borrowed(look), &room.text);
            let column = Column::of(styles, look, node, room);
            let style = layout_style(look, &column);
            let reserved = pages.map_or(0.0, |pages| {
                let widest = typesetter.lay_out(&pages.widest, &style, &[], None);
                let widest = widest.lines().first().and_then(ink_end);
                widest.unwrap_or(0.0) + style.size * SPACE_BEFORE_PAGE_NUMBER
            });
            let width = (column.width - reserved).max(NARROWEST_TEXT);
            let layout = typesetter.lay_out(&entry.title, &style, &[], Some(width));
            let is_right_to_left = layout.is_right_to_left();
            let edge = if is_right_to_left {
                column.end
            } else {
                column.start
            };
            let first = lines;
            lines += layout.lines().len();
            entries.push(WrittenEntry {
                document: entry.document,
                heading: entry.heading,
                lines: first..lines,
                page_number: Vec::new(),
            });
            let number = pages.and_then(|pages| {
                let place = (entry.document, entry.heading);
                pages.number_in(node, place).map(str::to_owned)
            });
            let edges = (edge, edge + column.width);
            numbered.push((number, style, (edges, is_right_to_left)));
            parts.push(StackedPart {
                left: if is_right_to_left {
                    edge + column.width - width
                } else {
                    edge
                },
                layout,
                space_above: if first == 0 {
                    0.0
                } else {
                    space_below + layout_units(look.space_before)
                },
            });
            space_below = layout_units(look.space_after);
        }
        let layout = ParagraphLayout::stacked(parts, room.width.max(NARROWEST_TEXT))?;
        for (entry, (number, style, edges)) in entries.iter_mut().zip(&numbered) {
            if let (Some(number), Some(last)) = (number, entry.lines.end.checked_sub(1)) {
                let number = (number.as_str(), last);
                entry.page_number = Marker::of_page(&layout, typesetter, style, number, *edges);
            }
        }
        Some(Self {
            layout: Arc::new(layout),
            left: 0.0,
            marker: None,
            note_number: None,
            turned: None,
            insertion: None,
            paints: Vec::new(),
            objects: Vec::new(),
            is_picture: false,
            is_line: false,
            label: None,
            contents: Some(WrittenContents {
                source: Arc::clone(source),
                entries,
            }),
        })
    }

    pub(crate) fn contents(&self) -> Option<&WrittenContents> {
        self.contents.as_ref()
    }

    pub(crate) fn lists(&self, entries: &Arc<Headings>) -> bool {
        let contents = self.contents.as_ref();
        contents.is_none_or(|contents| Arc::ptr_eq(&contents.source, entries))
    }

    fn of_custom_block(
        typesetter: &mut Typesetter,
        text: &str,
        style: LayoutStyle,
        column: &Column,
    ) -> Self {
        let label = typesetter.lay_out(text, &style, &[], Some(column.width));
        let style = if label.lines().len() > 1 {
            LayoutStyle {
                line_spacing: LineSpacing {
                    mode: LineSpacingMode::Exactly,
                    value: label.height(),
                },
                ..style
            }
        } else {
            style
        };
        Self {
            layout: Arc::new(typesetter.lay_out("", &style, &[], Some(column.width))),
            left: column.start,
            marker: None,
            note_number: None,
            turned: None,
            insertion: None,
            paints: Vec::new(),
            objects: Vec::new(),
            is_picture: false,
            is_line: false,
            label: Some(Arc::new(label)),
            contents: None,
        }
    }

    pub(crate) fn is_picture(&self) -> bool {
        self.is_picture
    }

    pub(crate) fn is_line(&self) -> bool {
        self.is_line
    }

    pub(crate) fn label(&self) -> Option<&ParagraphLayout> {
        self.label.as_deref()
    }

    pub(crate) fn objects(&self) -> &[WrittenObject] {
        &self.objects
    }

    pub(crate) fn object_at(&self, offset: CharOffset) -> Option<&WrittenObject> {
        let shown = self.shown_offset(offset);
        self.objects.iter().find(|object| object.offset == shown)
    }

    pub fn layout(&self) -> &ParagraphLayout {
        &self.layout
    }

    pub(crate) fn left(&self) -> f32 {
        self.left
    }

    pub(crate) fn turned(&self) -> Option<&TurnedText> {
        self.turned.as_ref()
    }

    pub(crate) fn turn(&mut self, turned: TurnedText) {
        self.turned = Some(turned);
    }

    pub(crate) fn unwrapped_width(&self) -> f32 {
        let widths = self.layout.lines().iter().map(|line| line.width);
        widths.fold(0.0, f32::max)
    }

    pub(crate) fn marker(&self) -> Option<&Marker> {
        self.marker.as_ref()
    }

    pub(crate) fn note_number(&self) -> Option<&Marker> {
        self.note_number.as_ref()
    }

    pub(crate) fn place(&self, area: Rectangle) -> Rectangle {
        let inside = Rectangle {
            x: area.x + self.left,
            ..area
        };
        match &self.turned {
            Some(turned) => turned.place(inside),
            None => inside,
        }
    }

    pub(crate) fn locate(&self, point: Point) -> Point {
        let inside = match &self.turned {
            Some(turned) => turned.locate(point),
            None => point,
        };
        Point {
            x: inside.x - self.left,
            ..inside
        }
    }

    pub fn shown_offset(&self, offset: CharOffset) -> CharOffset {
        match &self.insertion {
            Some(insertion) if offset >= insertion.offset => {
                CharOffset(offset.0 + insertion.length())
            }
            _ => offset,
        }
    }

    pub fn document_offset(&self, shown: CharOffset) -> CharOffset {
        if self.contents.is_some() {
            return CharOffset(0);
        }
        match &self.insertion {
            Some(insertion) if shown >= insertion.end() => CharOffset(shown.0 - insertion.length()),
            Some(insertion) => shown.min(insertion.offset),
            None => shown,
        }
    }

    pub(crate) fn insertion(&self) -> Option<&Insertion> {
        self.insertion.as_ref()
    }

    pub(crate) fn paints(&self) -> &[PaintChoice] {
        &self.paints
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Shape {
    pub(crate) starts_page: bool,
    pub(crate) keeps_with_next: bool,
    pub(crate) is_caption: bool,
    pub(crate) space_before: f32,
    pub(crate) space_after: f32,
    pub(crate) lines: usize,
    pub(crate) line_height: f32,
    pub(crate) turned_length: Option<f32>,
    pub(crate) has_caption: bool,
    pub(crate) is_below_picture: bool,
}

impl Shape {
    pub(crate) fn of(
        styles: &ResolvedStyles,
        look: &ParagraphLook,
        node: &Node,
        room: &Room,
    ) -> Self {
        let look = &*text_look(styles, Cow::Borrowed(look), &room.text);
        let size = layout_units(look.font_size);
        let picture = Picture::of(node);
        let written = picture.as_ref().map_or_else(
            || node.text_length() as f32 * size * AVERAGE_ADVANCE,
            |picture| picture.pixels.width,
        );
        if let Some(turning) = &room.turned {
            return Self {
                lines: 1,
                line_height: estimated_line_height(look, size),
                turned_length: Some(turning.estimated_length(written, size)),
                ..Self::default()
            };
        }
        let width = Column::of(styles, look, node, room).width;
        let (lines, line_height) = match picture {
            Some(picture) => (1, picture.size(width, room.tallest_picture).height),
            None => (
                (written / width).ceil().max(1.0) as usize,
                estimated_line_height(look, size),
            ),
        };
        Self {
            starts_page: look.starts_page,
            keeps_with_next: look.keep_with_next,
            is_caption: is_caption(styles, node),
            space_before: layout_units(look.space_before),
            space_after: layout_units(look.space_after),
            lines,
            line_height,
            turned_length: None,
            ..Self::default()
        }
    }

    pub(crate) fn estimated_height(&self) -> f32 {
        self.height_with(self.lines as f32 * self.line_height)
    }

    pub(crate) fn height_with(&self, text: f32) -> f32 {
        self.space_before + text + self.space_after
    }
}

pub(crate) fn is_caption(styles: &ResolvedStyles, node: &Node) -> bool {
    styles.built_in_base(styles.displayed(node.style)) == StyleRef::Caption
}

pub(crate) fn estimated_line_height(look: &ParagraphLook, size: f32) -> f32 {
    line_spacing(look).line_height(size * NATURAL_LINE)
}

struct Column {
    start: f32,
    end: f32,
    width: f32,
    first_line: f32,
    list_indent: f32,
    level_indent: f32,
}

impl Column {
    fn of(styles: &ResolvedStyles, look: &ParagraphLook, node: &Node, room: &Room) -> Self {
        let available = room.width;
        if room.turned.is_some() {
            return Self {
                start: 0.0,
                end: 0.0,
                width: available.max(NARROWEST_TEXT),
                first_line: 0.0,
                list_indent: 0.0,
                level_indent: 0.0,
            };
        }
        let list_levels = node.list().map_or(0, |item| item.level + 1);
        let levels = list_levels + u8::from(room.is_in_note);
        let body = layout_units(styles.paragraph(StyleRef::Body).font_size);
        let mut indents = [look.indent_start, look.indent_end].map(layout_units);
        let level_indent = f32::from(levels) * INDENT_PER_LEVEL * body;
        indents[0] += level_indent;
        let wanted: f32 = indents.iter().sum();
        let widest = available * LARGEST_INDENT_SHARE;
        let share = if wanted > widest {
            widest / wanted
        } else {
            1.0
        };
        let [start, end] = indents.map(|indent| indent * share);
        let width = (available - start - end).max(NARROWEST_TEXT);
        let widest = (width * LARGEST_INDENT_SHARE).max(-start);
        let first_line = if levels > 0 {
            0.0
        } else {
            layout_units(look.first_line_indent).clamp(-start, widest)
        };
        Self {
            start,
            end,
            width,
            first_line,
            list_indent: f32::from(list_levels) * INDENT_PER_LEVEL * body * share,
            level_indent: level_indent * share,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Indents {
    pub(crate) start: f32,
    pub(crate) end: f32,
    pub(crate) first_line: f32,
    pub(crate) of_levels: f32,
    pub(crate) can_have_first_line: bool,
}

pub(crate) fn indents_of(styles: &ResolvedStyles, node: &Node, room: &Room) -> Option<Indents> {
    if room.turned.is_some() {
        return None;
    }
    let look = text_look(styles, styles.paragraph_of(node), &room.text);
    let column = Column::of(styles, &look, node, room);
    Some(Indents {
        start: column.start,
        end: column.end,
        first_line: column.first_line,
        of_levels: column.level_indent,
        can_have_first_line: column.level_indent == 0.0,
    })
}

pub(crate) fn natural_width(
    typesetter: &mut Typesetter,
    styles: &ResolvedStyles,
    source: Source<'_>,
    room: &Room,
) -> f32 {
    let node = source.node;
    let room = Room {
        width: UNWRAPPED,
        turned: None,
        ..room.clone()
    };
    let look = text_look(styles, styles.paragraph_of(node), &room.text);
    let column = Column::of(styles, &look, node, &room);
    let content = Picture::of(node).map_or_else(
        || {
            let written = WrittenParagraph::new(typesetter, styles, source, &room);
            let lines = written.layout().lines().iter().enumerate();
            let widths = lines.map(|(index, line)| match index {
                0 => line.width + column.first_line.max(0.0),
                _ => line.width,
            });
            widths.fold(0.0, f32::max)
        },
        |picture| picture.pixels.width,
    );
    column.start + content + column.end
}

fn layout_style(look: &ParagraphLook, column: &Column) -> LayoutStyle {
    LayoutStyle {
        size: layout_units(look.font_size),
        line_spacing: line_spacing(look),
        look: flags(look),
        letter_spacing: layout_units(look.letter_spacing),
        family: look.font_family.clone(),
        alignment: match look.alignment {
            Alignment::Start | Alignment::ExplicitStart => TextAlignment::Start,
            Alignment::Center => TextAlignment::Center,
            Alignment::End => TextAlignment::End,
            Alignment::Justify => TextAlignment::Justify,
        },
        first_line_indent: column.first_line,
        tabs: Tabs {
            places: look.tab_stops.all().iter().map(tab_place).collect(),
            distance: layout_units(USUAL_TAB_DISTANCE),
            before_text: column.start,
        },
    }
}

fn tab_place(stop: &TabStop) -> TabPlace {
    TabPlace {
        at: layout_units(stop.at),
        alignment: match stop.kind {
            TabKind::Start => TabAlignment::Start,
            TabKind::Center => TabAlignment::Center,
            TabKind::End => TabAlignment::End,
            TabKind::Decimal => TabAlignment::Decimal,
        },
    }
}

fn flags(look: &ParagraphLook) -> Look {
    [
        (look.bold, Look::BOLD),
        (look.italic, Look::ITALIC),
        (look.underline, Look::UNDERLINE),
        (look.all_caps, Look::ALL_CAPS),
        (look.small_caps, Look::SMALL_CAPS),
    ]
    .into_iter()
    .filter(|(is_set, _)| *is_set)
    .fold(Look::default(), |all, (_, flag)| all | flag)
}

fn line_spacing(look: &ParagraphLook) -> LineSpacing {
    let spacing = look.line_spacing;
    let length = layout_units(spacing.value);
    let (mode, value) = match spacing.rule {
        LineSpacingRule::Proportional => (LineSpacingMode::Proportional, spacing.value as f32),
        LineSpacingRule::AtLeast => (LineSpacingMode::AtLeast, length),
        LineSpacingRule::Exactly => (LineSpacingMode::Exactly, length),
        LineSpacingRule::Leading => (LineSpacingMode::Leading, length),
    };
    LineSpacing { mode, value }
}

fn shown_text(node: &Node, insertion: Option<&Insertion>) -> String {
    let text = node.text().map_or("", |text| text.as_str());
    let byte = insertion
        .and_then(|insertion| node.text()?.byte_offset(insertion.offset))
        .map_or(0, |byte| byte.0);
    let inserted = insertion.map_or("", |insertion| &insertion.text);
    [&text[..byte], inserted, &text[byte..]].concat()
}

struct ObjectRoom {
    text_size: f32,
    available: f32,
    tallest: Option<f32>,
}

impl ObjectRoom {
    fn shown(&self, object: &InlineObject, style: &SpanStyle) -> (ObjectKind, ObjectBox) {
        let text_size = style.size.unwrap_or(self.text_size);
        match PictureInText::of(object) {
            Some(picture) => {
                let boxed = picture.object_box(text_size, self.available, self.tallest);
                let kind = ObjectKind::Picture {
                    asset: picture.asset,
                    whole: text_size,
                };
                (kind, boxed)
            }
            None => {
                let boxed = ObjectBox {
                    width: text_size,
                    ascent: text_size,
                    descent: 0.0,
                };
                (ObjectKind::Unknown, boxed)
            }
        }
    }
}

type KindOfObjects = (Range<CharOffset>, ObjectKind);

fn placed_objects(layout: &ParagraphLayout, kinds: &[KindOfObjects]) -> Vec<WrittenObject> {
    if kinds.is_empty() {
        return Vec::new();
    }
    let lines = layout.lines().iter().enumerate();
    let placed = lines.flat_map(|(line, shown)| {
        shown.objects.iter().filter_map(move |object| {
            let after = kinds.partition_point(|(range, _)| range.start <= object.offset);
            let (_, kind) = kinds.get(after.checked_sub(1)?)?;
            Some(WrittenObject {
                offset: object.offset,
                line,
                area: object.area,
                kind: kind.clone(),
            })
        })
    });
    placed.collect()
}

type ShownObject<'a> =
    &'a mut dyn FnMut(CharOffset, &InlineObject, &SpanStyle) -> (ObjectKind, ObjectBox);

fn styled_spans(
    (styles, shown_object): (&ResolvedStyles, ShownObject<'_>),
    node: &Node,
    insertion: Option<&Insertion>,
    (paints, kinds): (&mut Vec<PaintChoice>, &mut Vec<KindOfObjects>),
) -> Vec<StyledSpan> {
    let mut spans = Vec::new();
    let mut start = 0;
    for run in node.text().map_or(&[][..], |text| text.runs()) {
        let end = start + run.length;
        if run.marks != Marks::default() {
            let mut style = span_style(styles, &run.marks, paints);
            let object = run.marks.object.as_ref();
            let shown = object.map(|object| shown_object(CharOffset(start), object, &style));
            style.object = shown.as_ref().map(|(_, boxed)| *boxed);
            for (start, end) in around(start, end, insertion) {
                let kind = shown.as_ref().map(|(kind, _)| kind.clone());
                kinds.extend(kind.map(|kind| (CharOffset(start)..CharOffset(end), kind)));
                spans.push(StyledSpan {
                    start: CharOffset(start),
                    end: CharOffset(end),
                    style: style.clone(),
                });
            }
        }
        start = end;
    }
    spans
}

fn around(start: u32, end: u32, insertion: Option<&Insertion>) -> Vec<(u32, u32)> {
    let Some(insertion) = insertion else {
        return vec![(start, end)];
    };
    let (at, length) = (insertion.offset.0, insertion.length());
    if end <= at {
        vec![(start, end)]
    } else if start >= at {
        vec![(start + length, end + length)]
    } else {
        vec![(start, at), (at + length, end + length)]
    }
}

fn span_style(styles: &ResolvedStyles, own: &Marks, paints: &mut Vec<PaintChoice>) -> SpanStyle {
    let marks = styles.shown(own);
    let link = marks.link.is_some();
    let paint = PaintChoice {
        color: marks.color,
        highlight: marks.highlight,
        link,
    };
    let spacing = own
        .style
        .and_then(|style| styles.character(style))
        .map_or(0.0, |look| look.letter_spacing);
    SpanStyle {
        look: if link {
            marks.look | Look::UNDERLINE
        } else {
            marks.look
        },
        paint: paint_number(paints, paint),
        family: marks.font.clone(),
        size: marks
            .size_tenths
            .map(|tenths| layout_units(f64::from(tenths) / TENTHS_OF_A_POINT)),
        letter_spacing: (spacing != 0.0).then(|| layout_units(spacing)),
        object: None,
        language: marks.language.clone(),
    }
}

fn paint_number(paints: &mut Vec<PaintChoice>, choice: PaintChoice) -> u32 {
    if choice == PaintChoice::default() {
        return 0;
    }
    let index = paints
        .iter()
        .position(|known| *known == choice)
        .unwrap_or_else(|| {
            paints.push(choice);
            paints.len() - 1
        });
    u32::try_from(index + 1).unwrap_or(0)
}
