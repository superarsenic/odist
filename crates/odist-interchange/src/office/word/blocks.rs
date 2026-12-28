use super::look::{Indents, ParagraphFormat, TextFormat};
use super::numbering::{ListRun, label_indent, list_indent};
use super::{BOX_LABEL, Chapter, Place, Word};
use crate::office::WriteError;
use crate::office::flow::{FlowItem, Section};
use crate::office::moment;
use crate::office::pieces::{author_of, change_of};
use crate::office::xml::Xml;
use crate::print_colors::TEXT_COLORS;
use odist_core::style::ResolvedBox;
use odist_core::{
    Annotation, AnnotationRole, AnnotationSet, BlockPicture, ContentsEntry, Id, ListKind, Node,
    NodeKind, Picture, StyleRef,
};
use std::fmt::Display;
use std::sync::Arc;

const POINTS_PER_PIXEL: f64 = 0.75;
const LINES_BESIDE_PICTURE: f64 = 3.0;
const FULL_WIDTH: f64 = 100.0;
const SPACER_HALF_POINTS: u32 = 2;
const SPACE_BELOW_TABLE: f64 = 6.0;
const SPACER_TWENTIETHS: u32 = 120;

#[derive(Default)]
pub struct Around {
    list: Option<(ListKind, u8, Option<u32>)>,
    section: Option<Section>,
    keeps_with_next: bool,
    number_at: Option<f64>,
    has_line_below: bool,
    is_first_in_frame: bool,
    is_last_in_frame: bool,
    joins_next: bool,
}

impl Word<'_, '_> {
    pub fn blocks(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        items: Vec<FlowItem>,
        place: &Place,
        mut width_of: impl FnMut(usize) -> f64,
    ) {
        let mut run = ListRun::default();
        let mut ends_with_table = false;
        let mut follows_table = false;
        let kinds: Vec<bool> = items
            .iter()
            .map(|item| self.is_caption(chapter, item.node))
            .collect();
        for (index, item) in items.iter().enumerate() {
            if (self.is_cancelled)() {
                self.problem.get_or_insert(WriteError::Cancelled);
            }
            if self.problem.is_some() {
                return;
            }
            let node = item.node;
            let place = Place {
                width: width_of(index),
                ..place.clone()
            };
            self.needs_page_break |= item.starts_page;
            let is_table = node.kind == NodeKind::Table || (node.is_framed() && !node.is_field());
            if is_table && follows_table {
                self.spacer(xml, None);
            }
            follows_table = is_table;
            ends_with_table = is_table;
            if is_table {
                match chapter.document.table(node.id) {
                    Some(table) => self.table(xml, chapter, &table, &place),
                    None => self.callout(xml, chapter, node, &place),
                }
                let is_close_to_next = items
                    .get(index + 1)
                    .is_some_and(|next| self.touches_what_is_above(chapter, next.node));
                if item.ended_section.is_some() || is_close_to_next {
                    self.spacer(xml, item.ended_section);
                    follows_table = false;
                    ends_with_table = false;
                }
                continue;
            }
            if node.is_field() {
                self.field(xml, chapter, node, &place);
                if item.ended_section.is_some() {
                    self.spacer(xml, item.ended_section);
                }
                continue;
            }
            let mut around = Around {
                section: item.ended_section,
                is_first_in_frame: place.is_framed && index == 0,
                is_last_in_frame: place.is_framed && index + 1 == items.len(),
                joins_next: items.get(index + 1).is_some_and(|next| {
                    node.list().is_some()
                        && next.node.list().is_some()
                        && next.node.style == node.style
                }),
                ..Around::default()
            };
            match node.kind {
                NodeKind::Contents => self.contents(xml, chapter, node, &place, around),
                NodeKind::Image => {
                    around.keeps_with_next = kinds.get(index + 1) == Some(&true);
                    self.picture_block(xml, chapter, node, &place, around);
                }
                NodeKind::HorizontalLine => {
                    around.has_line_below = true;
                    self.paragraph(xml, chapter, node, around, |_, _| {});
                }
                _ => {
                    match node.list() {
                        Some(list) => {
                            let number = chapter.content.numbers.list_number(node.id);
                            let number = run.list_for(&mut self.numbering, list, number);
                            around.list = Some((list.kind, list.level, number));
                        }
                        None => run = ListRun::default(),
                    }
                    self.paragraph(xml, chapter, node, around, |word, xml| {
                        word.runs(xml, chapter, node, &place);
                    });
                }
            }
        }
        if ends_with_table {
            self.spacer(xml, None);
        }
    }

    fn touches_what_is_above(&self, chapter: &Chapter, node: &Node) -> bool {
        let styles = chapter.content.sheet.resolved();
        !node.is_container() && styles.paragraph_of(node).space_before < SPACE_BELOW_TABLE
    }

    fn is_caption(&self, chapter: &Chapter, node: &Node) -> bool {
        let styles = chapter.content.sheet.resolved();
        node.text().is_some() && styles.built_in_base(node.style) == StyleRef::Caption
    }

    pub fn children(&mut self, xml: &mut Xml, chapter: &Chapter, holder: &Node, place: &Place) {
        let items = chapter.content.items(holder.children().iter().copied());
        if items.is_empty() {
            xml.leaf("w:p", &[]);
            return;
        }
        let items = items.into_iter().map(|node| FlowItem {
            node,
            starts_page: false,
            ended_section: None,
        });
        self.blocks(xml, chapter, items.collect(), place, |_| place.width);
    }

    pub fn spacer(&mut self, xml: &mut Xml, section: Option<Section>) {
        let ending = section.map(|section| self.section_xml(section));
        xml.within("w:p", &[], |xml| {
            xml.within("w:pPr", &[], |xml| {
                xml.leaf(
                    "w:spacing",
                    &[
                        ("w:before", &0),
                        ("w:after", &0),
                        ("w:line", &SPACER_TWENTIETHS),
                        ("w:lineRule", &"exact"),
                    ],
                );
                xml.within("w:rPr", &[], |xml| {
                    xml.leaf("w:sz", &[("w:val", &SPACER_HALF_POINTS)]);
                });
                if let Some(ending) = ending {
                    xml.add(&ending);
                }
            });
        });
    }

    fn paragraph(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: &Node,
        around: Around,
        content: impl FnOnce(&mut Self, &mut Xml),
    ) {
        let styles = chapter.content.sheet.resolved();
        let style = styles.displayed(node.style);
        let mut look = styles.paragraph_of(node).into_owned();
        if around.is_first_in_frame {
            look.space_before = 0.0;
        }
        if around.is_last_in_frame {
            look.space_after = 0.0;
        }
        let mut format = ParagraphFormat::between(&look, Some(styles.paragraph(style)));
        format.joins_same_style = around.joins_next;
        format.style = self.names.paragraph(style).map(str::to_owned);
        if std::mem::take(&mut self.needs_page_break) {
            format.starts_page = Some(true);
        }
        if around.keeps_with_next {
            format.keep_with_next = Some(true);
        }
        format.has_line_below = around.has_line_below;
        format.number_at = around.number_at;
        if let Some((kind, level, number)) = around.list {
            format.list = number.map(|number| (number, level));
            let is_moved = look.indent_start != 0.0 || look.indent_end != 0.0;
            let is_continuation = kind == ListKind::Continuation;
            format.indents = (is_moved || is_continuation).then(|| Indents {
                start: list_indent(level, self.body_size) + look.indent_start,
                end: look.indent_end,
                first_line: if is_continuation {
                    0.0
                } else {
                    label_indent(self.body_size)
                },
            });
        }
        let ending = around.section.map(|section| self.section_xml(section));
        let end = self.changed_end(chapter, node.id);
        let target = self.targets.name_at(chapter.index, node.id);
        let target = target.map(str::to_owned);
        xml.within("w:p", &[], |xml| {
            format.write(
                xml,
                |xml| xml.add(&end),
                |xml| {
                    if let Some(ending) = ending {
                        xml.add(&ending);
                    }
                },
            );
            self.note_label(xml);
            let Some(target) = target else {
                content(self, xml);
                return;
            };
            let id = self.next_id();
            xml.leaf("w:bookmarkStart", &[("w:id", &id), ("w:name", &target)]);
            content(self, xml);
            xml.leaf("w:bookmarkEnd", &[("w:id", &id)]);
        });
    }

    fn changed_end(&mut self, chapter: &Chapter, node: Id) -> Xml {
        let mut xml = Xml::default();
        if let Some(marks) = chapter.ends.get(&node) {
            for (role, tag) in [
                (AnnotationRole::Insertion, "w:ins"),
                (AnnotationRole::Deletion, "w:del"),
            ] {
                if let Some(record) = change_of(chapter.document, marks, role) {
                    self.revision(&mut xml, tag, record, None);
                }
            }
        }
        xml
    }

    pub fn row_change(&mut self, xml: &mut Xml, chapter: &Chapter, marks: [&AnnotationSet; 2]) {
        for (role, tag) in [
            (AnnotationRole::Insertion, "w:ins"),
            (AnnotationRole::Deletion, "w:del"),
        ] {
            let mut records = marks
                .into_iter()
                .filter_map(|marks| change_of(chapter.document, marks, role));
            if let Some(record) = records.next() {
                self.revision(xml, tag, record, None);
            }
        }
    }

    pub fn revision(
        &mut self,
        xml: &mut Xml,
        tag: &str,
        record: &Annotation,
        inside: Option<&Xml>,
    ) {
        let id = self.next_id();
        let author = author_of(record);
        let date = moment::text_of(record.created_ms);
        let mut attributes: Vec<(&str, &dyn Display)> = vec![("w:id", &id), ("w:author", &author)];
        if record.created_ms > 0 {
            attributes.push(("w:date", &date));
        }
        match inside {
            Some(inside) => xml.within(tag, &attributes, |xml| xml.add(inside)),
            None => xml.leaf(tag, &attributes),
        }
    }

    fn picture_block(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: &Node,
        place: &Place,
        around: Around,
    ) {
        let shown = BlockPicture::of(node).filter(|shown| shown.picture.is_valid());
        self.paragraph(xml, chapter, node, around, |word, xml| {
            word.comment_events(xml, chapter, node.id, Some(0));
            if let Some(shown) = shown {
                let size = word.size_of(&shown, place);
                let mut run = Xml::default();
                word.picture(&mut run, chapter, &shown.picture, size, place, None);
                word.revised(xml, chapter, &node.annotations, run);
            }
            word.comment_events(xml, chapter, node.id, None);
        });
    }

    fn size_of(&self, shown: &BlockPicture, place: &Place) -> [f64; 2] {
        let Picture {
            pixel_width,
            pixel_height,
            ..
        } = shown.picture;
        let [width, height] =
            [pixel_width, pixel_height].map(|pixels| f64::from(pixels) * POINTS_PER_PIXEL);
        let wanted = match shown.width_percent {
            Some(percent) => place.width * f64::from(percent) / FULL_WIDTH,
            None => width.min(place.width),
        };
        let tallest = (place.height - self.body_size * LINES_BESIDE_PICTURE).max(self.body_size);
        let width_shown = wanted.min(tallest * width / height).max(1.0);
        [width_shown, (width_shown * height / width).max(1.0)]
    }

    fn label(&mut self, xml: &mut Xml, shown: &ResolvedBox, place: &Place) {
        let Some(label) = shown.label.clone() else {
            return;
        };
        let color = shown.look.label_color;
        let color = color.map(|color| TEXT_COLORS.printed(color));
        let needs_page_break = std::mem::take(&mut self.needs_page_break);
        xml.within("w:p", &[], |xml| {
            let format = ParagraphFormat {
                style: Some(BOX_LABEL.to_owned()),
                starts_page: needs_page_break.then_some(true),
                ..ParagraphFormat::default()
            };
            format.write(xml, |_| {}, |_| {});
            let mut text = TextFormat::of_marks(&place.boxed);
            text.color = color;
            text.bold = None;
            xml.within("w:r", &[], |xml| {
                xml.within_if_any("w:rPr", |xml| text.write(xml));
                super::runs::write_text(xml, &label, false);
            });
        });
    }

    fn field(&mut self, xml: &mut Xml, chapter: &Chapter, node: &Node, place: &Place) {
        let shown = chapter.content.sheet.resolved().callout(node);
        self.label(xml, &shown, place);
        self.children(xml, chapter, node, place);
    }

    fn callout(&mut self, xml: &mut Xml, chapter: &Chapter, node: &Arc<Node>, place: &Place) {
        let shown = chapter.content.sheet.resolved().callout(node);
        let inside = Place {
            boxed: shown.look.text_within(place.boxed.clone()),
            width: super::table::inside_box(place.width),
            is_framed: true,
            ..place.clone()
        };
        let mut content = Xml::default();
        self.label(&mut content, &shown, &inside);
        self.children(&mut content, chapter, node, &inside);
        self.boxed(xml, chapter, node, (&shown.look, place.width), &content);
    }

    fn contents(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: &Node,
        place: &Place,
        around: Around,
    ) {
        let entries: Vec<ContentsEntry> = chapter
            .headings
            .map(|headings| headings.shown(node).collect())
            .unwrap_or_default();
        let is_whole = self.book.chapters.len() == 1 || node.lists_project();
        let has_titles = node.lists_chapter_titles();
        let own = chapter.document.id();
        let is_field = !entries.is_empty()
            && is_whole
            && !has_titles
            && (self.book.chapters.len() > 1 || entries.iter().all(|entry| entry.document == own));
        let mut section = around.section;
        let last = entries.len().saturating_sub(1);
        if entries.is_empty() {
            self.paragraph(xml, chapter, node, around, |word, xml| {
                word.comment_events(xml, chapter, node.id, None);
            });
            return;
        }
        for (index, entry) in entries.iter().enumerate() {
            let is_last = index == last;
            let shown = Node {
                style: StyleRef::Contents(entry.level.clamp(1, odist_core::MAX_HEADING_LEVEL)),
                ..Node::clone(node)
            };
            let shown = if index == 0 {
                shown
            } else {
                Node {
                    id: Id::generate(),
                    ..shown
                }
            };
            let page = node.shows_page_numbers().then(|| {
                let pages = self.book.pages;
                pages.get(&(entry.document, entry.heading)).cloned()
            });
            let page = page.flatten();
            let around = Around {
                section: section.take_if(|_| is_last),
                number_at: page.is_some().then_some(place.width),
                ..Around::default()
            };
            let place_of_heading = (entry.document, Some(entry.heading));
            let book = self.book;
            let target = book.target(&self.targets, chapter.index, place_of_heading);
            let target = target.map(str::to_owned);
            self.paragraph(xml, chapter, &shown, around, |word, xml| {
                word.comment_events(xml, chapter, shown.id, Some(0));
                if is_field && index == 0 {
                    let levels = node.contents_levels();
                    let hides = if node.shows_page_numbers() {
                        ""
                    } else {
                        "\\n "
                    };
                    let code = format!(" TOC \\o \"1-{levels}\" \\h \\z \\u {hides}");
                    field_start(xml, &code);
                }
                let write = |xml: &mut Xml| {
                    write_entry(xml, &entry.title, target.as_deref(), page.as_deref());
                };
                match &target {
                    Some(target) => xml.within(
                        "w:hyperlink",
                        &[("w:anchor", target), ("w:history", &1)],
                        write,
                    ),
                    None => write(xml),
                }
                if is_field && is_last {
                    field_character(xml, "end");
                }
                word.comment_events(xml, chapter, shown.id, None);
            });
        }
    }
}

fn write_entry(xml: &mut Xml, title: &str, target: Option<&str>, page: Option<&str>) {
    xml.within("w:r", &[], |xml| super::runs::write_text(xml, title, false));
    let Some(page) = page else {
        return;
    };
    xml.within("w:r", &[], |xml| xml.leaf("w:tab", &[]));
    let Some(target) = target else {
        xml.within("w:r", &[], |xml| super::runs::write_text(xml, page, false));
        return;
    };
    field_start(xml, &format!(" PAGEREF {target} \\h "));
    xml.within("w:r", &[], |xml| super::runs::write_text(xml, page, false));
    field_character(xml, "end");
}

pub fn field_character(xml: &mut Xml, kind: &str) {
    xml.within("w:r", &[], |xml| {
        xml.leaf("w:fldChar", &[("w:fldCharType", &kind)]);
    });
}

pub fn field_start(xml: &mut Xml, code: &str) {
    field_character(xml, "begin");
    xml.within("w:r", &[], |xml| {
        xml.within("w:instrText", &[("xml:space", &"preserve")], |xml| {
            xml.text(code);
        });
    });
    field_character(xml, "separate");
}
