use super::blocks::{field_character, field_start};
use super::look::TextFormat;
use super::{Chapter, HYPERLINK, NOTE_MARK, Place, Remark, Word};
use crate::link::is_external;
use crate::office::book::CommentEvent;
use crate::office::pieces::{Piece, change_of, pieces_of};
use crate::office::xml::Xml;
use odist_core::{
    AnnotationRole, AnnotationSet, Id, InlineObject, LINE_BREAK, Look, Marks, Node, Picture,
    TextPicture,
};
use std::fmt::Display;

const EMU_PER_POINT: f64 = 12_700.0;
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PICTURE: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const MIDDLE_OF_TEXT: f64 = 0.35;
const FULL_HEIGHT: f64 = 100.0;

enum LinkTo {
    Address(String),
    Place(String),
}

impl Word<'_, '_> {
    pub fn runs(&mut self, xml: &mut Xml, chapter: &Chapter, node: &Node, place: &Place) {
        let places = chapter.places.get(&node.id).map_or(&[][..], Vec::as_slice);
        let pieces = pieces_of(node, places);
        for group in pieces.chunk_by(|one, other| one.marks.link == other.marks.link) {
            let Some(first) = group.first() else {
                continue;
            };
            self.comment_events(xml, chapter, node.id, Some(first.start));
            let link = first.marks.link.as_deref();
            let link = link.and_then(|link| self.link_to(chapter, link, place));
            let is_linked = link.is_some();
            let mut inside = Xml::default();
            for piece in group {
                self.comment_events(&mut inside, chapter, node.id, Some(piece.start));
                self.piece(&mut inside, chapter, node, piece, place, is_linked);
            }
            match link {
                None => xml.add(&inside),
                Some(LinkTo::Address(id)) => {
                    xml.within("w:hyperlink", &[("r:id", &id)], |xml| xml.add(&inside));
                }
                Some(LinkTo::Place(name)) => {
                    xml.within("w:hyperlink", &[("w:anchor", &name)], |xml| {
                        xml.add(&inside);
                    });
                }
            }
        }
        self.comment_events(xml, chapter, node.id, None);
    }

    fn link_to(&mut self, chapter: &Chapter, link: &str, place: &Place) -> Option<LinkTo> {
        if is_external(link) {
            return Some(LinkTo::Address(self.links(place).link(link)));
        }
        let to = (self.book.place_of_link)(link)?;
        let name = self.book.target(&self.targets, chapter.index, to)?;
        Some(LinkTo::Place(name.to_owned()))
    }

    pub fn comment_events(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: Id,
        up_to: Option<u32>,
    ) {
        let Some(places) = chapter.places.get(&node) else {
            return;
        };
        for place in places {
            let is_due = up_to.is_none_or(|offset| place.offset <= offset);
            let Some(comment) = chapter.comments.get(place.comment).filter(|_| is_due) else {
                continue;
            };
            let key = (chapter.index, comment.remark.id);
            let known = self.placed_comments.get(&key).copied();
            if place.event == CommentEvent::Start {
                if known.is_some() {
                    continue;
                }
                let first = self.comments.len();
                let remarks = std::iter::once(&comment.remark).chain(&comment.replies);
                self.comments.extend(remarks.map(|remark| Remark {
                    author: remark.author_name.clone(),
                    created_ms: remark.created_ms,
                    text: remark.text.clone(),
                    is_resolved: comment.is_resolved,
                    thread: first,
                }));
                self.placed_comments.insert(key, (first, true));
                for id in first..self.comments.len() {
                    xml.leaf("w:commentRangeStart", &[("w:id", &id)]);
                }
            } else if let Some((first, true)) = known {
                self.placed_comments.insert(key, (first, false));
                for id in first..=first + comment.replies.len() {
                    xml.leaf("w:commentRangeEnd", &[("w:id", &id)]);
                    xml.within("w:r", &[], |xml| {
                        xml.leaf("w:commentReference", &[("w:id", &id)]);
                    });
                }
            }
        }
    }

    pub fn revised(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        marks: &AnnotationSet,
        mut inside: Xml,
    ) {
        for (role, tag) in [
            (AnnotationRole::Deletion, "w:del"),
            (AnnotationRole::Insertion, "w:ins"),
        ] {
            if let Some(record) = change_of(chapter.document, marks, role) {
                let mut outside = Xml::default();
                self.revision(&mut outside, tag, record, Some(&inside));
                inside = outside;
            }
        }
        xml.add(&inside);
    }

    fn piece(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: &Node,
        piece: &Piece,
        place: &Place,
        is_linked: bool,
    ) {
        let marks = piece.marks;
        let mut run = Xml::default();
        let is_deleted = change_of(
            chapter.document,
            &marks.annotations,
            AnnotationRole::Deletion,
        )
        .is_some();
        match &marks.object {
            Some(object) => {
                for _ in piece.text.chars() {
                    self.object(&mut run, chapter, node, (object, marks), place);
                }
            }
            None => {
                let properties = self.properties(chapter, node, marks, place, is_linked);
                run.within("w:r", &[], |xml| {
                    xml.within_if_any("w:rPr", |xml| xml.add(&properties));
                    write_text(xml, piece.text, is_deleted);
                });
            }
        }
        self.revised(xml, chapter, &marks.annotations, run);
    }

    fn properties(
        &mut self,
        chapter: &Chapter,
        node: &Node,
        marks: &Marks,
        place: &Place,
        is_linked: bool,
    ) -> Xml {
        let mut xml = Xml::default();
        self.format_of(chapter, node, marks, place, is_linked)
            .write(&mut xml);
        let formatting = change_of(
            chapter.document,
            &marks.annotations,
            AnnotationRole::Formatting,
        );
        if let Some(record) = formatting
            && let Some(former) = &record.former_look
        {
            let mut inside = Xml::default();
            let former = self.format_of(chapter, node, former, place, is_linked);
            inside.within("w:rPr", &[], |xml| former.write(xml));
            self.revision(&mut xml, "w:rPrChange", record, Some(&inside));
        }
        xml
    }

    fn format_of(
        &self,
        chapter: &Chapter,
        node: &Node,
        marks: &Marks,
        place: &Place,
        is_linked: bool,
    ) -> TextFormat {
        let styles = chapter.content.sheet.resolved();
        let styled = marks.style.and_then(|style| styles.character(style));
        let boxed = &place.boxed;
        let styled_font = styled.and_then(|look| look.font.as_ref());
        let styled_size = styled.and_then(|look| look.size_tenths);
        let styled_color = styled.and_then(|look| look.color);
        let boxed_font = boxed.font.clone().filter(|_| styled_font.is_none());
        let shown = Marks {
            look: boxed.look.with(marks.look),
            font: marks.font.clone().or(boxed_font),
            size_tenths: marks
                .size_tenths
                .or(boxed.size_tenths.filter(|_| styled_size.is_none())),
            color: marks
                .color
                .or(boxed.color.filter(|_| styled_color.is_none() && !is_linked)),
            ..marks.clone()
        };
        let mut format = TextFormat::of_marks(&shown);
        let own_style = marks.style.and_then(|style| self.names.character(style));
        format.style = own_style
            .or(is_linked.then_some(HYPERLINK))
            .map(str::to_owned);
        if let Some(styled) = styled {
            let look = styles.paragraph_of(node);
            for (wanted, is_in_paragraph, own) in [
                (Look::BOLD, look.bold, &mut format.bold),
                (Look::ITALIC, look.italic, &mut format.italic),
                (Look::ALL_CAPS, look.all_caps, &mut format.all_caps),
                (Look::SMALL_CAPS, look.small_caps, &mut format.small_caps),
            ] {
                if is_in_paragraph && styled.look.contains(wanted) {
                    *own = Some(true);
                }
            }
        }
        format
    }

    fn object(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        node: &Node,
        (object, marks): (&InlineObject, &Marks),
        place: &Place,
    ) {
        if let Some(note) = object.footnote() {
            self.note_mark(xml, chapter, note, place);
            return;
        }
        let Some(shown) = TextPicture::of(object).filter(|shown| shown.picture.is_valid()) else {
            return;
        };
        let look = chapter.content.sheet.resolved().paragraph_of(node);
        let own_size = marks.size_tenths.or(place.boxed.size_tenths);
        let size = own_size.map_or(look.font_size, |tenths| f64::from(tenths) / 10.0);
        let shape = f64::from(shown.picture.pixel_width) / f64::from(shown.picture.pixel_height);
        let height = (size * f64::from(shown.height_percent) / FULL_HEIGHT)
            .min(place.width / shape)
            .max(1.0);
        let lowered = shown
            .is_centered
            .then_some(height / 2.0 - size * MIDDLE_OF_TEXT);
        let extent = [(height * shape).max(1.0), height];
        self.picture(xml, chapter, &shown.picture, extent, place, lowered);
    }

    fn note_mark(&mut self, xml: &mut Xml, chapter: &Chapter, note: Id, place: &Place) {
        let Some(number) = chapter.content.numbers.footnote(note) else {
            return;
        };
        let bookmark = format!("_Note{}_{number}", chapter.index + 1);
        let marked = |xml: &mut Xml, content: &dyn Fn(&mut Xml)| {
            xml.within("w:r", &[], |xml| {
                xml.within("w:rPr", &[], |xml| {
                    xml.leaf("w:rStyle", &[("w:val", &NOTE_MARK)]);
                });
                content(xml);
            });
        };
        let key = (chapter.index, note);
        if place.is_in_note {
            marked(xml, &|xml| write_text(xml, &number.to_string(), false));
            return;
        }
        if self.written_notes.contains_key(&key) {
            field_start(xml, &format!(" NOTEREF {bookmark} \\f \\h "));
            marked(xml, &|xml| write_text(xml, &number.to_string(), false));
            field_character(xml, "end");
            return;
        }
        self.note_count += 1;
        let id = self.note_count;
        self.written_notes.insert(key, id);
        self.write_note(chapter, note, id, place);
        let tag = format!("w:{}Reference", self.note_name());
        let write = |xml: &mut Xml| {
            marked(xml, &|xml| xml.leaf(&tag, &[("w:id", &id)]));
        };
        if chapter.repeated_notes.contains(&note) {
            let id = self.next_id();
            xml.leaf("w:bookmarkStart", &[("w:id", &id), ("w:name", &bookmark)]);
            write(xml);
            xml.leaf("w:bookmarkEnd", &[("w:id", &id)]);
        } else {
            write(xml);
        }
    }

    fn write_note(&mut self, chapter: &Chapter, note: Id, id: u32, place: &Place) {
        let Some(node) = chapter.document.node(note) else {
            return;
        };
        let inside = Place {
            boxed: Marks::default(),
            is_in_note: true,
            is_framed: false,
            ..place.clone()
        };
        let needs_page_break = std::mem::take(&mut self.needs_page_break);
        let mut content = Xml::default();
        self.starts_note = true;
        self.children(&mut content, chapter, node, &inside);
        self.starts_note = false;
        self.needs_page_break = needs_page_break;
        let tag = format!("w:{}", self.note_name());
        self.notes
            .within(&tag, &[("w:id", &id)], |xml| xml.add(&content));
    }

    pub fn note_label(&mut self, xml: &mut Xml) {
        if !std::mem::take(&mut self.starts_note) {
            return;
        }
        let tag = format!("w:{}Ref", self.note_name());
        xml.within("w:r", &[], |xml| {
            xml.within("w:rPr", &[], |xml| {
                xml.leaf("w:rStyle", &[("w:val", &NOTE_MARK)]);
            });
            xml.leaf(&tag, &[]);
        });
        xml.within("w:r", &[], |xml| write_text(xml, " ", false));
    }

    pub fn picture(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        picture: &Picture,
        size: [f64; 2],
        place: &Place,
        lowered: Option<f64>,
    ) {
        let Some(file) = self.media_of(chapter.index, &picture.asset) else {
            if !picture.description.is_empty() {
                xml.within("w:r", &[], |xml| {
                    write_text(xml, &picture.description, false);
                });
            }
            return;
        };
        let link = self.links(place).picture(&file);
        let id = self.next_id();
        let name = format!("Picture {id}");
        let [width, height] = size.map(|side| (side * EMU_PER_POINT).round() as i64);
        let extent: [(&str, &dyn Display); 2] = [("cx", &width), ("cy", &height)];
        xml.within("w:r", &[], |xml| {
            if let Some(lowered) = lowered {
                let halves = -(lowered * 2.0).round() as i64;
                xml.within("w:rPr", &[], |xml| {
                    xml.leaf("w:position", &[("w:val", &halves)]);
                });
            }
            xml.within("w:drawing", &[], |xml| {
                let none: [(&str, &dyn Display); 4] =
                    [("distT", &0), ("distB", &0), ("distL", &0), ("distR", &0)];
                xml.within("wp:inline", &none, |xml| {
                    xml.leaf("wp:extent", &extent);
                    xml.leaf(
                        "wp:docPr",
                        &[
                            ("id", &id),
                            ("name", &name),
                            ("descr", &picture.description),
                        ],
                    );
                    xml.within("wp:cNvGraphicFramePr", &[], |xml| {
                        xml.leaf(
                            "a:graphicFrameLocks",
                            &[("xmlns:a", &DRAWING), ("noChangeAspect", &1)],
                        );
                    });
                    xml.within("a:graphic", &[("xmlns:a", &DRAWING)], |xml| {
                        xml.within("a:graphicData", &[("uri", &PICTURE)], |xml| {
                            write_picture(xml, (id, &name), &link, &extent);
                        });
                    });
                });
            });
        });
    }
}

fn write_picture(
    xml: &mut Xml,
    (id, name): (u32, &str),
    link: &str,
    extent: &[(&str, &dyn Display)],
) {
    xml.within("pic:pic", &[("xmlns:pic", &PICTURE)], |xml| {
        xml.within("pic:nvPicPr", &[], |xml| {
            xml.leaf("pic:cNvPr", &[("id", &id), ("name", &name)]);
            xml.leaf("pic:cNvPicPr", &[]);
        });
        xml.within("pic:blipFill", &[], |xml| {
            xml.leaf("a:blip", &[("r:embed", &link)]);
            xml.within("a:stretch", &[], |xml| xml.leaf("a:fillRect", &[]));
        });
        xml.within("pic:spPr", &[], |xml| {
            xml.within("a:xfrm", &[], |xml| {
                xml.leaf("a:off", &[("x", &0), ("y", &0)]);
                xml.leaf("a:ext", extent);
            });
            xml.within("a:prstGeom", &[("prst", &"rect")], |xml| {
                xml.leaf("a:avLst", &[]);
            });
        });
    });
}

pub fn write_text(xml: &mut Xml, text: &str, is_deleted: bool) {
    let tag = if is_deleted { "w:delText" } else { "w:t" };
    let is_special = |letter: char| matches!(letter, LINE_BREAK | '\n' | '\t');
    for part in text.split_inclusive(is_special) {
        let special = part
            .chars()
            .next_back()
            .filter(|letter| is_special(*letter));
        let plain = part.trim_end_matches(is_special);
        if !plain.is_empty() {
            xml.within(tag, &[("xml:space", &"preserve")], |xml| xml.text(plain));
        }
        match special {
            Some('\t') => xml.leaf("w:tab", &[]),
            Some(_) => xml.leaf("w:br", &[]),
            None => {}
        }
    }
}
