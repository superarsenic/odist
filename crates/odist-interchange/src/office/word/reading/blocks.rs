use super::format::{Line as LineHeight, ParagraphFormat, TextFormat, points, twentieths};
use super::inline::{Around, checkbox_in, contents_node, is_tiny};
use super::pictures::block_picture;
use super::styles::Role;
use super::{Reader, Shape};
use crate::ImportError;
use crate::office::tree::Element;
use odist_core::style::MAX_PARAGRAPH_SPACE;
use odist_core::{
    Alignment, AnnotationRole, Attributes, Id, LIST_LEVEL_COUNT, ListItem, ListKind, MAX_INDENT,
    MAX_TEXT_COLUMNS, Marks, Node, NodeKind, ParagraphBreak, Rgb, StyleRef, attribute,
};
use serde_json::Value;

const USUAL_WIDTH: f64 = 451.0;
const NARROWEST: f64 = 36.0;
const CLOSE_INDENT: i32 = 40;
const LEAST_DIFFERENCE: f64 = 0.26;

#[derive(Clone, Debug)]
pub struct Section {
    start: ParagraphBreak,
    columns: u8,
    width: f64,
}

#[derive(Clone, Default)]
pub struct Place {
    pub parent: Option<Id>,
    pub width: f64,
    pub is_in_note: bool,
    pub is_in_cell: bool,
    pub relations: usize,
    pub boxed: Marks,
    pub look: odist_core::Look,
    pub color: Option<Rgb>,
}

impl Place {
    pub fn of_body() -> Self {
        Self {
            width: USUAL_WIDTH,
            ..Self::default()
        }
    }

    pub fn of_note(note: Id, relations: usize) -> Self {
        Self {
            parent: Some(note),
            width: USUAL_WIDTH,
            is_in_note: true,
            relations,
            ..Self::default()
        }
    }

    pub fn may_hold_contents(&self) -> bool {
        self.parent.is_none()
    }
}

#[derive(Default)]
pub struct Flow {
    counters: [u32; LIST_LEVEL_COUNT as usize],
    last_item: Option<(u8, i32)>,
    loose_contents: Option<Id>,
    paragraph: Paragraph,
}

#[derive(Default)]
struct Paragraph {
    item: Option<ListItem>,
    is_started: bool,
    has_page_break: bool,
}

pub fn is_wrapper(name: &str) -> bool {
    matches!(
        name,
        "w:sdtContent" | "w:customXml" | "w:ins" | "w:moveTo" | "w:del" | "w:moveFrom"
    )
}

impl<'a> Reader<'a> {
    pub fn find_sections(&mut self, body: &'a Element) {
        let mut found = Vec::new();
        collect_sections(body, &mut found);
        self.sections = found.into_iter().map(section_of).collect();
    }

    fn width_at(&self, place: &Place) -> f64 {
        let section = self.sections.get(self.section);
        section
            .filter(|_| place.parent.is_none())
            .map_or(place.width, |section| section.width)
    }

    pub fn read_container(
        &mut self,
        holder: &'a Element,
        place: &Place,
    ) -> Result<(), ImportError> {
        let outer = std::mem::take(&mut self.flow);
        let line = std::mem::take(&mut self.line);
        let boxed = std::mem::take(&mut self.boxed_text);
        self.read_blocks(holder, place)?;
        self.boxed_text = boxed;
        self.line = line;
        self.flow = outer;
        Ok(())
    }

    pub fn read_blocks(&mut self, holder: &'a Element, place: &Place) -> Result<(), ImportError> {
        for child in holder.elements() {
            self.budget.step()?;
            match &*child.name {
                "w:p" => {
                    let place = Place {
                        width: self.width_at(place),
                        ..place.clone()
                    };
                    self.read_paragraph(child, &place)?;
                }
                "w:tbl" => {
                    let place = Place {
                        width: self.width_at(place),
                        ..place.clone()
                    };
                    self.read_table(child, &place)?;
                    self.flow.loose_contents = None;
                }
                "w:sdt" => {
                    if let Some(content) = child.child("w:sdtContent") {
                        self.read_blocks(content, place)?;
                    }
                }
                name if is_wrapper(name) => self.read_blocks(child, place)?,
                "mc:AlternateContent" => {
                    let shown = child.child("mc:Choice");
                    if let Some(shown) = shown.or_else(|| child.child("mc:Fallback")) {
                        self.read_blocks(shown, place)?;
                    }
                }
                _ => self.read_mark(child),
            }
        }
        Ok(())
    }

    fn read_paragraph(&mut self, paragraph: &'a Element, place: &Place) -> Result<(), ImportError> {
        let properties = paragraph.child("w:pPr");
        let shape = self.shape_of(paragraph, place.is_in_note);
        let mark = properties.and_then(|all| all.child("w:rPr"));
        let ends_section = properties.is_some_and(|all| all.child("w:sectPr").is_some());
        let ends_section = ends_section && place.parent.is_none();
        let is_spacer = is_empty(paragraph)
            && (ends_section || is_tiny(&TextFormat::read(mark, &self.parts.theme)));
        let is_label = std::mem::take(&mut self.skips_label) && shape.word.role == Role::BoxLabel;
        if !is_spacer && !is_label {
            self.read_shown_paragraph(paragraph, &shape, place, mark)?;
        }
        if ends_section {
            self.start_section();
        }
        Ok(())
    }

    fn read_shown_paragraph(
        &mut self,
        paragraph: &'a Element,
        shape: &Shape<'a>,
        place: &Place,
        mark: Option<&'a Element>,
    ) -> Result<(), ImportError> {
        let was_in_contents = self.is_in_contents();
        self.flow.paragraph = Paragraph::default();
        let label = self.start_item(shape);
        if shape.format.starts_page == Some(true) && place.parent.is_none() {
            self.want_break(ParagraphBreak::Page);
        }
        let around = Around { shape, place };
        if let Some(label) = label {
            self.add_text(&label, &Marks::default());
        }
        self.read_inline(paragraph, &around, None)?;
        self.skips_space = false;
        let is_blank = self.line.content.is_empty();
        let contents = self.contents.take();
        if let Some(contents) = contents {
            if !is_blank {
                self.finish_line(&around);
            }
            self.add(contents.inside(place.parent));
            return Ok(());
        }
        if was_in_contents && is_blank {
            return Ok(());
        }
        if let StyleRef::Contents(level) = shape.style
            && place.may_hold_contents()
        {
            self.line = super::Line::default();
            self.add_loose_contents(level);
            return Ok(());
        }
        let is_only_a_break = self.flow.paragraph.has_page_break && is_blank;
        if !is_only_a_break {
            let node = self.finish_line(&around);
            let mut marks = Vec::new();
            for (name, role) in [
                ("w:ins", AnnotationRole::Insertion),
                ("w:moveTo", AnnotationRole::Insertion),
                ("w:del", AnnotationRole::Deletion),
                ("w:moveFrom", AnnotationRole::Deletion),
            ] {
                if let Some(change) = mark.and_then(|mark| mark.child(name)) {
                    marks.push(self.changes.mark(change, role, None));
                }
            }
            if marks.is_empty() {
                self.changes.pause();
            }
            self.ends.add(node, marks);
        }
        self.read_boxed_text(place)
    }

    fn read_boxed_text(&mut self, place: &Place) -> Result<(), ImportError> {
        let boxed = std::mem::take(&mut self.boxed_text);
        for text in boxed {
            let fields = std::mem::take(&mut self.fields);
            self.read_container(text.content, place)?;
            self.fields = fields;
        }
        Ok(())
    }

    fn add_loose_contents(&mut self, level: u8) {
        let known = self.flow.loose_contents;
        let last = self.nodes.last_mut();
        if let Some(last) = last.filter(|last| Some(last.id) == known) {
            let deepest = last.contents_levels().max(level);
            last.attributes = last
                .attributes
                .with(attribute::CONTENTS_LEVELS, Some(deepest.into()));
            return;
        }
        let node = contents_node(Some(level), true);
        let id = node.id;
        self.add(node);
        self.flow.loose_contents = Some(id);
    }

    fn start_item(&mut self, shape: &Shape) -> Option<String> {
        let (list, level) = shape.list?;
        let counted = self.lists.count(list, level)?;
        if counted.has_no_label() {
            return None;
        }
        let may_be_item = matches!(
            shape.style,
            StyleRef::Body | StyleRef::Quote | StyleRef::Footnote | StyleRef::Custom(_)
        );
        if !may_be_item {
            return (!counted.is_bullet()).then(|| counted.label());
        }
        let item = if counted.is_bullet() {
            match checkbox_in(&counted.level.text) {
                Some(checked) => ListItem {
                    checked,
                    ..ListItem::new(ListKind::Task, level)
                },
                None => ListItem::new(ListKind::Bullet, level),
            }
        } else {
            let number = counted.number;
            let before = self.flow.counters.get(usize::from(level)).copied();
            let is_next = before.unwrap_or(0).saturating_add(1) == number;
            ListItem {
                start: u16::try_from(number)
                    .ok()
                    .filter(|number| !is_next && *number > 0),
                ..ListItem::new(ListKind::Number, level)
            }
        };
        self.flow.paragraph.item = Some(item);
        None
    }

    fn count_item(&mut self, item: ListItem) {
        let is_number = item.kind == ListKind::Number;
        let level = usize::from(item.level);
        let deeper = self
            .flow
            .counters
            .iter_mut()
            .skip(level + usize::from(is_number));
        if item.kind != ListKind::Continuation {
            deeper.for_each(|count| *count = 0);
        }
        if let Some(count) = self.flow.counters.get_mut(level).filter(|_| is_number) {
            *count = item.start.map_or(count.saturating_add(1), u32::from);
        }
    }

    fn item_for(&mut self, around: &Around) -> Option<ListItem> {
        let shape = around.shape;
        let format = &shape.format;
        let start = format.start.unwrap_or(0);
        let paragraph = &mut self.flow.paragraph;
        if paragraph.is_started {
            let item = paragraph.item.as_ref();
            return item.map(|item| ListItem::new(ListKind::Continuation, item.level));
        }
        paragraph.is_started = true;
        let checkbox = self.take_checkbox();
        let paragraph = &mut self.flow.paragraph;
        if let Some(checked) = checkbox {
            let level = paragraph.item.map_or(0, |item| item.level);
            paragraph.item = Some(ListItem {
                checked,
                ..ListItem::new(ListKind::Task, level)
            });
        }
        if let Some(item) = paragraph.item {
            self.flow.last_item = Some((item.level, start));
            return Some(item);
        }
        let last = self.flow.last_item.filter(|(_, indent)| {
            let is_same_place = (start - indent).abs() <= CLOSE_INDENT && *indent > 0;
            is_same_place
                && format.first_line.unwrap_or(0) == 0
                && matches!(shape.style, StyleRef::Body | StyleRef::Footnote)
        });
        last.map(|(level, _)| ListItem::new(ListKind::Continuation, level))
    }

    pub fn break_page(&mut self, around: &Around) {
        if !self.line.is_blank() || !self.line.pictures.is_empty() {
            self.finish_line(around);
        } else {
            self.line = super::Line::default();
        }
        self.flow.paragraph.has_page_break = true;
        self.want_break(ParagraphBreak::Page);
    }

    fn want_break(&mut self, wanted: ParagraphBreak) {
        let is_stronger = self.pending_break.is_none_or(|known| !known.starts_page());
        if is_stronger {
            self.pending_break = Some(wanted);
        }
    }

    fn start_section(&mut self) {
        let before = self
            .sections
            .get(self.section)
            .map(|section| section.columns);
        self.section += 1;
        let Some(section) = self.sections.get(self.section) else {
            return;
        };
        let (start, columns) = (section.start, section.columns);
        if start.starts_page() {
            self.pending_break = Some(start);
        } else if before == Some(columns) {
            self.want_break(start);
        }
    }

    fn finish_line(&mut self, around: &Around) -> Id {
        let (shape, place) = (around.shape, around.place);
        self.add_floating(place.parent);
        let picture = if self.flow.paragraph.item.is_none() {
            self.picture_alone()
        } else {
            None
        };
        let line = std::mem::take(&mut self.line);
        let mut node = if let Some(picture) = &picture {
            let mut node = block_picture(picture, place.width).to_node();
            let marks = line
                .runs
                .iter()
                .flat_map(|run| run.marks.annotations.iter());
            node.annotations = marks.copied().collect();
            node
        } else if line.content.trim().is_empty() && shape.format.has_line == Some(true) {
            Node::horizontal_line()
        } else {
            Node::paragraph(line.into_text()).styled(shape.style)
        };
        if node.kind == NodeKind::HorizontalLine {
            self.flow.last_item = None;
            return self.add(node.inside(place.parent));
        }
        if picture.is_some() {
            let alignment = shape.format.shown_alignment().to_attribute();
            node.attributes = node.attributes.with(attribute::ALIGNMENT, alignment);
            self.flow.last_item = None;
            return self.add(node.inside(place.parent));
        }
        let item = self.item_for(around);
        if let Some(item) = item {
            self.count_item(item);
        } else {
            self.flow.counters = Default::default();
            self.flow.last_item = None;
        }
        node.attributes = self.attributes_of(shape, place, item);
        self.flow.loose_contents = None;
        self.add(node.inside(place.parent))
    }

    pub fn add(&mut self, mut node: Node) -> Id {
        if node.parent.is_none() {
            let starts_page = |node: &Node| {
                let look = self.sheet.resolved().paragraph(node.style);
                node.kind == NodeKind::Paragraph && look.starts_page
            };
            let wanted = self.pending_break.take();
            let wanted = wanted.filter(|_| !self.nodes.is_empty());
            let wanted = wanted.filter(|kind| *kind != ParagraphBreak::Page || !starts_page(&node));
            let wanted = wanted.map(|kind| kind.name().into());
            let columns = self
                .sections
                .get(self.section)
                .map(|section| section.columns);
            let columns = columns.filter(|columns| *columns > 1).map(Into::into);
            node.attributes = node
                .attributes
                .with(attribute::BREAK, wanted)
                .with(attribute::COLUMNS, columns);
        }
        let id = node.id;
        for name in std::mem::take(&mut self.pending_bookmarks) {
            self.bookmarks.entry(name).or_insert(id);
        }
        self.nodes.push(node);
        id
    }

    pub fn trim_frame(&mut self, frame: Id, from: usize) {
        let is_text = |node: &Node| node.parent == Some(frame) && node.kind == NodeKind::Paragraph;
        let inside = self.nodes.get_mut(from..).unwrap_or_default();
        let zero = Value::from(0.0);
        let trim = |node: Option<&mut Node>, name| {
            if let Some(node) = node.filter(|node| is_text(node))
                && node.attributes.get(name) == Some(&zero)
            {
                node.attributes = node.attributes.with(name, None);
            }
        };
        let mut own = inside.iter_mut().filter(|node| node.parent == Some(frame));
        trim(own.next(), attribute::SPACE_BEFORE);
        let mut own = inside.iter_mut().filter(|node| node.parent == Some(frame));
        trim(own.next_back(), attribute::SPACE_AFTER);
    }

    fn attributes_of(&self, shape: &Shape, place: &Place, item: Option<ListItem>) -> Attributes {
        let look = self.sheet.resolved().paragraph(shape.style);
        let usual = self.usual.get(&shape.style).cloned().unwrap_or_default();
        let format: &ParagraphFormat = &shape.format;
        let mut attributes =
            Attributes::default().with(attribute::LIST, item.map(ListItem::to_attribute));
        let alignment = format.shown_alignment();
        if alignment != usual.alignment && alignment != look.alignment.shown() {
            let written = match alignment {
                Alignment::Start => Alignment::ExplicitStart,
                alignment => alignment,
            };
            attributes = attributes.with(attribute::ALIGNMENT, written.to_attribute());
        }
        let mut set =
            |name, value: Option<i32>, usual: i32, shown: f64, [least, most]: [f64; 2]| {
                let value = value.unwrap_or(0);
                let length = points(value).clamp(least, most);
                if value != usual && (length - shown).abs() >= LEAST_DIFFERENCE {
                    attributes = attributes.with(name, Some(Value::from(length)));
                }
            };
        let skips_space = item.is_some() && format.joins_same_style == Some(true);
        let of_style = &shape.word.paragraph;
        let spaces = [0.0, MAX_PARAGRAPH_SPACE];
        if !skips_space && (!place.is_in_cell || format.before != of_style.before) {
            set(
                attribute::SPACE_BEFORE,
                format.before,
                usual.before,
                look.space_before,
                spaces,
            );
        }
        if !skips_space && (!place.is_in_cell || format.after != of_style.after) {
            set(
                attribute::SPACE_AFTER,
                format.after,
                usual.after,
                look.space_after,
                spaces,
            );
        }
        if item.is_none() {
            let sides = [0.0, MAX_INDENT];
            set(
                attribute::INDENT_START,
                format.start,
                usual.start,
                look.indent_start,
                sides,
            );
            set(
                attribute::INDENT_END,
                format.end,
                usual.end,
                look.indent_end,
                sides,
            );
            set(
                attribute::FIRST_LINE_INDENT,
                format.first_line,
                usual.first_line,
                look.first_line_indent,
                [-MAX_INDENT, MAX_INDENT],
            );
        }
        let stops = format.tab_stops();
        if !stops.all().is_empty() && stops != look.tab_stops {
            attributes = attributes.with(attribute::TAB_STOPS, Some(stops.to_value()));
        }
        if let Some(line) = format.line.filter(|line| Some(*line) != usual.line) {
            let spacing = LineHeight::spacing(line);
            let is_own = !place.is_in_cell || format.line != of_style.line;
            if is_own && spacing != look.line_spacing {
                attributes = attributes
                    .with(attribute::LINE_SPACING, Some(spacing.value.into()))
                    .with(
                        attribute::LINE_SPACING_MODE,
                        Some(spacing.rule.name().into()),
                    );
            }
        }
        let own = format.keeps_with_next.unwrap_or(false);
        let is_of_style = shape.word.paragraph.keeps_with_next.unwrap_or(false) == own;
        if !is_of_style && own != look.keep_with_next {
            attributes = attributes.with(attribute::KEEP_WITH_NEXT, Some(own.into()));
        }
        attributes
    }
}

fn is_empty(paragraph: &Element) -> bool {
    let is_shown = |element: &Element| {
        matches!(
            &*element.name,
            "w:t"
                | "w:delText"
                | "w:tab"
                | "w:br"
                | "w:sym"
                | "w:drawing"
                | "w:pict"
                | "w:object"
                | "w:fldChar"
                | "w:fldSimple"
                | "w:sdt"
                | "w:footnoteReference"
                | "w:endnoteReference"
                | "m:oMath"
        )
    };
    let mut content = paragraph.elements().filter(|child| &*child.name != "w:pPr");
    content.all(|child| !is_shown(child) && child.first_within(&is_shown).is_none())
}

fn collect_sections<'a>(around: &'a Element, found: &mut Vec<&'a Element>) {
    for child in around.elements() {
        match &*child.name {
            "w:p" => found.extend(child.within(&["w:pPr", "w:sectPr"])),
            "w:sectPr" => found.push(child),
            "w:sdt" => collect_sections(child, found),
            name if is_wrapper(name) => collect_sections(child, found),
            _ => {}
        }
    }
}

fn section_of(section: &Element) -> Section {
    let kind = section
        .child("w:type")
        .and_then(|kind| kind.attribute("w:val"));
    let columns = section.child("w:cols");
    let count: u8 = columns
        .and_then(|columns| columns.number("w:num"))
        .unwrap_or(1);
    let count = count.clamp(1, MAX_TEXT_COLUMNS);
    let length = |element: Option<&Element>, name| {
        let text = element?.attribute(name)?;
        twentieths(text).map(points)
    };
    let size = section.child("w:pgSz");
    let margins = section.child("w:pgMar");
    let page = length(size, "w:w").map(|width| {
        let left = length(margins, "w:left").unwrap_or(72.0);
        width - left - length(margins, "w:right").unwrap_or(72.0)
    });
    let between = length(columns, "w:space").unwrap_or(36.0);
    let whole = page.unwrap_or(USUAL_WIDTH);
    let width = (whole - between * f64::from(count - 1)) / f64::from(count);
    Section {
        start: match kind {
            Some("continuous" | "nextColumn") => ParagraphBreak::Section,
            _ => ParagraphBreak::PageSection,
        },
        columns: count,
        width: width.max(NARROWEST),
    }
}
