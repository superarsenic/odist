use super::lists::Lists;
use super::look::{write_paragraph, write_text_look};
use super::{BOX_LABEL, CONTENTS_LINK, Carried, Writer};
use crate::office::WriteError;
use crate::office::chapter::{Chapter, Place};
use crate::office::flow::FlowItem;
use crate::office::frames::{inside_box, label_indent, list_indent, picture_size};
use crate::office::look::{Indents, ParagraphFormat, TabFormat, TextFormat};
use crate::office::pieces::change_of;
use crate::office::xml::{Attribute, Xml};
use crate::print_colors::TEXT_COLORS;
use odist_core::style::{ResolvedBox, TabStops};
use odist_core::{
    AnnotationRole, BlockPicture, ContentsEntry, Id, ListKind, MAX_HEADING_LEVEL, Node, NodeKind,
    StyleRef, Text,
};
use std::sync::Arc;

const SPACE_BELOW_TABLE: f64 = 6.0;

#[derive(Default)]
struct Around {
    keeps_with_next: bool,
    number_at: Option<f64>,
    is_first_in_frame: bool,
    is_last_in_frame: bool,
    joins_next: bool,
    joined: Option<StyleRef>,
}

impl Writer<'_, '_> {
    pub fn blocks(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        items: Vec<FlowItem>,
        place: &Place,
    ) {
        let mut lists = Lists::default();
        for (index, item) in items.iter().enumerate() {
            if (self.is_cancelled)() {
                self.problem.get_or_insert(WriteError::Cancelled);
            }
            if self.problem.is_some() {
                return;
            }
            let node = item.node;
            let next = items.get(index + 1);
            self.needs_page_break |= item.starts_page;
            if node.kind == NodeKind::Table || node.is_container() {
                lists.close(xml);
                let end_space = if place.is_framed {
                    0.0
                } else {
                    SPACE_BELOW_TABLE
                };
                let space = next.map_or(end_space, |next| self.space_above(chapter, next.node));
                self.frame(xml, chapter, node, place, space);
                continue;
            }
            let next_paragraph = next
                .filter(|next| next.node.kind == NodeKind::Paragraph && !next.node.is_container());
            let around = Around {
                is_first_in_frame: place.is_framed && index == 0,
                is_last_in_frame: place.is_framed && index + 1 == items.len(),
                joins_next: next_paragraph.is_some_and(|next| {
                    node.list().is_some()
                        && next.node.list().is_some()
                        && next.node.style == node.style
                }),
                keeps_with_next: node.kind == NodeKind::Image
                    && next_paragraph.is_some_and(|next| self.is_caption(chapter, next.node)),
                joined: next_paragraph
                    .filter(|next| !next.starts_page)
                    .map(|next| next.node.style),
                number_at: None,
            };
            match node.kind {
                NodeKind::Contents => {
                    lists.close(xml);
                    self.contents(xml, chapter, node, place);
                }
                NodeKind::Image => {
                    let shown = self.picture_line(chapter, node, place);
                    self.paragraph(xml, &mut lists, chapter, node, around, shown);
                }
                NodeKind::HorizontalLine => {
                    self.paragraph(xml, &mut lists, chapter, node, around, Xml::default());
                }
                _ => {
                    let content = self.content(chapter, node, place);
                    self.paragraph(xml, &mut lists, chapter, node, around, content);
                }
            }
        }
        lists.close(xml);
    }

    fn space_above(&self, chapter: &Chapter, next: &Node) -> f64 {
        let styles = chapter.content.sheet.resolved();
        let is_close =
            next.is_container() || styles.paragraph_of(next).space_before < SPACE_BELOW_TABLE;
        if is_close { SPACE_BELOW_TABLE } else { 0.0 }
    }

    fn is_caption(&self, chapter: &Chapter, node: &Node) -> bool {
        chapter.content.sheet.resolved().built_in_base(node.style) == StyleRef::Caption
    }

    fn frame(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: &Arc<Node>,
        place: &Place,
        space: f64,
    ) {
        if let Some(table) = chapter.document.table(node.id) {
            self.table(xml, chapter, &table, place, space);
            return;
        }
        let shown = chapter.content.sheet.resolved().callout(node);
        if !node.is_framed() || node.is_field() {
            self.label(xml, &shown, place);
            self.children(xml, chapter, node, place);
            return;
        }
        let inside = Place {
            boxed: shown.look.text_within(place.boxed.clone()),
            width: inside_box(place.width),
            is_framed: true,
            ..place.clone()
        };
        let begun = self.begin_frame();
        let mut content = Xml::default();
        self.label(&mut content, &shown, &inside);
        self.children(&mut content, chapter, node, &inside);
        self.boxed(
            xml,
            node,
            &shown.look,
            (place.width, space),
            (&content, begun),
        );
    }

    pub fn children(&mut self, xml: &mut Xml, chapter: &Chapter, holder: &Node, place: &Place) {
        let items = chapter.content.items(holder.children().iter().copied());
        if items.is_empty() {
            xml.leaf("text:p", &[]);
            return;
        }
        let items = items.into_iter().map(|node| FlowItem {
            node,
            starts_page: false,
            ended_section: None,
        });
        self.blocks(xml, chapter, items.collect(), place);
    }

    pub fn paragraph_style(&mut self, format: &ParagraphFormat) -> String {
        let parent = format.style.clone().unwrap_or_default();
        let page = self.take_first_page();
        let number = page.as_ref().and_then(|page| page.number);
        let mut look = Xml::default();
        write_paragraph(&mut look, format, number);
        if look.is_empty() && page.is_none() {
            return parent;
        }
        let mut attributes: Vec<Attribute> = vec![("style:parent-style-name", &parent)];
        if let Some(page) = &page {
            attributes.push(("style:master-page-name", &page.master));
        }
        self.automatic.name("paragraph", &attributes, &look)
    }

    fn named(&self, chapter: &Chapter, style: StyleRef) -> String {
        let shown = chapter.content.sheet.resolved().displayed(style);
        let name = self.names.paragraph(shown);
        name.or_else(|| self.names.paragraph(StyleRef::Body))
            .unwrap_or_default()
            .to_owned()
    }

    fn content(&mut self, chapter: &Chapter, node: &Node, place: &Place) -> Xml {
        let mut content = Xml::default();
        if let Some(open) = self.open_insertion.take() {
            content.leaf("text:change-end", &[("text:change-id", &open)]);
        }
        if let Some(target) = self.targets.name_at(chapter.index, node.id) {
            content.leaf("text:bookmark", &[("text:name", &target)]);
        }
        self.runs(&mut content, chapter, node, place);
        content
    }

    fn paragraph(
        &mut self,
        xml: &mut Xml,
        lists: &mut Lists,
        chapter: &Chapter,
        own: &Arc<Node>,
        around: Around,
        content: Xml,
    ) {
        let carried = self.carried.take();
        let holder = carried.as_ref().and_then(|carried| carried.holder.clone());
        let mut whole = Xml::default();
        if let Some(carried) = &carried {
            whole.add(&carried.before);
        }
        whole.add(&content);
        let ends = chapter
            .ends
            .get(&own.id)
            .filter(|_| around.joined.is_some());
        let end = |role| change_of(chapter.document, ends?, role);
        if let Some(record) = end(AnnotationRole::Deletion) {
            let mut both = Xml::default();
            let style = self.named(chapter, own.style);
            both.leaf("text:p", &[("text:style-name", &style)]);
            let next = self.named(chapter, around.joined.unwrap_or_default());
            both.leaf("text:p", &[("text:style-name", &next)]);
            let id = self.change_region("text:deletion", record, &both);
            whole.leaf("text:change", &[("text:change-id", &id)]);
            let mut runs = own.text().map_or(&[][..], Text::runs).iter();
            let is_whole = runs.all(|run| {
                let marks = &run.marks.annotations;
                change_of(chapter.document, marks, AnnotationRole::Deletion).is_some()
            });
            self.carried = Some(Carried {
                before: whole,
                holder: holder.or_else(|| (!is_whole).then(|| Arc::clone(own))),
            });
            return;
        }
        if let Some(record) = end(AnnotationRole::Insertion) {
            let id = self.change_region("text:insertion", record, &Xml::default());
            whole.leaf("text:change-start", &[("text:change-id", &id)]);
            self.open_insertion = Some(id);
        }
        let node = holder.as_ref().unwrap_or(own);
        match node.list() {
            Some(item) => lists.begin(xml, item, chapter.content.numbers.list_number(node.id)),
            None => lists.close(xml),
        }
        self.write_paragraph(xml, chapter, node, &around, &whole);
    }

    fn write_paragraph(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: &Node,
        around: &Around,
        content: &Xml,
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
        format.style = Some(self.named(chapter, node.style));
        format.joins_same_style = around.joins_next;
        format.number_at = around.number_at;
        format.has_line_below = node.kind == NodeKind::HorizontalLine;
        if std::mem::take(&mut self.needs_page_break) {
            format.starts_page = Some(true);
        }
        if around.keeps_with_next {
            format.keep_with_next = Some(true);
        }
        if let Some(item) = node.list() {
            let is_moved = look.indent_start != 0.0 || look.indent_end != 0.0;
            let is_continuation = item.kind == ListKind::Continuation;
            format.tabs = (!look.tab_stops.all().is_empty()).then(|| TabFormat {
                stops: look.tab_stops.clone(),
                beneath: TabStops::default(),
                indent: list_indent(item.level, self.body_size) + look.indent_start,
            });
            format.indents = (is_moved || is_continuation).then(|| Indents {
                start: list_indent(item.level, self.body_size) + look.indent_start,
                end: look.indent_end,
                first_line: if is_continuation {
                    0.0
                } else {
                    label_indent(self.body_size)
                },
            });
        }
        let name = self.paragraph_style(&format);
        let level = styles.built_in_base(style).heading_level();
        if level > 0 {
            let attributes: [Attribute; 2] =
                [("text:style-name", &name), ("text:outline-level", &level)];
            xml.within("text:h", &attributes, |xml| xml.add(content));
        } else {
            xml.within("text:p", &[("text:style-name", &name)], |xml| {
                xml.add(content);
            });
        }
    }

    fn picture_line(&mut self, chapter: &Chapter, node: &Node, place: &Place) -> Xml {
        let mut content = Xml::default();
        if let Some(target) = self.targets.name_at(chapter.index, node.id) {
            content.leaf("text:bookmark", &[("text:name", &target)]);
        }
        self.comment_events(&mut content, chapter, node.id, Some(0));
        let shown = BlockPicture::of(node).filter(|shown| shown.picture.is_valid());
        if let Some(shown) = shown {
            let size = picture_size(&shown, [place.width, place.height], self.body_size);
            let mut picture = Xml::default();
            self.picture(&mut picture, chapter, &shown.picture, size, None);
            self.revised(&mut content, chapter, &node.annotations, picture);
        }
        self.comment_events(&mut content, chapter, node.id, None);
        content
    }

    fn label(&mut self, xml: &mut Xml, shown: &ResolvedBox, place: &Place) {
        let Some(label) = &shown.label else {
            return;
        };
        let color = shown.look.label_color;
        let mut text = TextFormat::of_marks(&place.boxed);
        text.color = color.map(|color| TEXT_COLORS.printed(color));
        text.bold = None;
        let format = ParagraphFormat {
            style: Some(BOX_LABEL.to_owned()),
            starts_page: std::mem::take(&mut self.needs_page_break).then_some(true),
            ..ParagraphFormat::default()
        };
        let style = self.paragraph_style(&format);
        let mut look = Xml::default();
        write_text_look(&mut look, &text);
        let mut content = Xml::default();
        super::runs::write_text(&mut content, label);
        xml.within("text:p", &[("text:style-name", &style)], |xml| {
            if look.is_empty() {
                xml.add(&content);
                return;
            }
            let look = self.automatic.name("text", &[], &look);
            xml.within("text:span", &[("text:style-name", &look)], |xml| {
                xml.add(&content);
            });
        });
    }

    fn contents(&mut self, xml: &mut Xml, chapter: &Chapter, node: &Node, place: &Place) {
        let entries: Vec<ContentsEntry> = chapter
            .headings
            .map(|headings| headings.shown(node).collect())
            .unwrap_or_default();
        let is_whole = self.book.chapters.len() == 1 || node.lists_project();
        let own = chapter.document.id();
        let is_field = is_whole
            && !entries.is_empty()
            && !node.lists_chapter_titles()
            && (self.book.chapters.len() > 1 || entries.iter().all(|entry| entry.document == own));
        let mut lines = Xml::default();
        self.comment_events(&mut lines, chapter, node.id, Some(0));
        let mut before = std::mem::take(&mut lines);
        for entry in &entries {
            let level = entry.level.clamp(1, MAX_HEADING_LEVEL);
            let shown = Node {
                id: Id::generate(),
                style: StyleRef::Contents(level),
                ..Node::clone(node)
            };
            let page = self.book.pages.get(&(entry.document, entry.heading));
            let page = page.filter(|_| node.shows_page_numbers());
            let around = Around {
                number_at: page.is_some().then_some(place.width),
                ..Around::default()
            };
            let to = (entry.document, Some(entry.heading));
            let target = self.book.target(&self.targets, chapter.index, to);
            let mut line = std::mem::take(&mut before);
            let write = |xml: &mut Xml| {
                super::runs::write_text(xml, &entry.title);
                let Some(page) = page else {
                    return;
                };
                xml.leaf("text:tab", &[]);
                match target.filter(|_| !is_field) {
                    None => xml.text(page),
                    Some(target) => xml.within(
                        "text:bookmark-ref",
                        &[
                            ("text:reference-format", &"page"),
                            ("text:ref-name", &target),
                        ],
                        |xml| xml.text(page),
                    ),
                }
            };
            match target {
                Some(target) => line.within(
                    "text:a",
                    &[
                        ("xlink:type", &"simple"),
                        ("xlink:href", &format!("#{target}")),
                        ("text:style-name", &CONTENTS_LINK),
                        ("text:visited-style-name", &CONTENTS_LINK),
                    ],
                    write,
                ),
                None => write(&mut line),
            }
            self.write_paragraph(&mut lines, chapter, &shown, &around, &line);
        }
        if entries.is_empty() {
            let around = Around::default();
            self.write_paragraph(&mut lines, chapter, node, &around, &before);
        }
        if !is_field {
            xml.add(&lines);
            return;
        }
        let name = format!("Contents{}", self.next_id());
        let levels = node.contents_levels();
        xml.within("text:table-of-content", &[("text:name", &name)], |xml| {
            let source: [Attribute; 2] = [
                ("text:outline-level", &levels),
                ("text:use-index-marks", &"false"),
            ];
            xml.within("text:table-of-content-source", &source, |xml| {
                for level in 1..=MAX_HEADING_LEVEL {
                    let style = self.named(chapter, StyleRef::Contents(level));
                    write_template(xml, level, &style, node.shows_page_numbers());
                }
            });
            xml.within("text:index-body", &[], |xml| xml.add(&lines));
        });
    }
}

fn write_template(xml: &mut Xml, level: u8, style: &str, shows_pages: bool) {
    let attributes: [Attribute; 2] = [("text:outline-level", &level), ("text:style-name", &style)];
    xml.within("text:table-of-content-entry-template", &attributes, |xml| {
        xml.leaf("text:index-entry-link-start", &[]);
        xml.leaf("text:index-entry-text", &[]);
        if shows_pages {
            xml.leaf(
                "text:index-entry-tab-stop",
                &[("style:type", &"right"), ("style:leader-char", &".")],
            );
            xml.leaf("text:index-entry-page-number", &[]);
        }
        xml.leaf("text:index-entry-link-end", &[]);
    });
}
