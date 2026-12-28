use super::look::{Properties, length, write_text_look};
use super::{HYPERLINK, NOTE_MARK, Writer};
use crate::link::is_external;
use crate::office::book::CommentEvent;
use crate::office::chapter::{Chapter, Place};
use crate::office::frames::{picture_extension, text_picture_size};
use crate::office::look::TextFormat;
use crate::office::moment;
use crate::office::pieces::{Piece, author_of, change_of, pieces_of};
use crate::office::xml::{Attribute, Xml};
use odist_core::edit::Remark;
use odist_core::{
    Annotation, AnnotationRole, AnnotationSet, Id, InlineObject, LINE_BREAK, Marks, Node, Picture,
    TextPicture,
};

impl Writer<'_, '_> {
    pub fn runs(&mut self, xml: &mut Xml, chapter: &Chapter, node: &Node, place: &Place) {
        let places = chapter.places.get(&node.id).map_or(&[][..], Vec::as_slice);
        let pieces = pieces_of(node, places);
        for group in pieces.chunk_by(|one, other| one.marks.link == other.marks.link) {
            let Some(first) = group.first() else {
                continue;
            };
            self.comment_events(xml, chapter, node.id, Some(first.start));
            let link = first.marks.link.as_deref();
            let link = link.and_then(|link| self.link_to(chapter, link));
            for piece in group {
                self.comment_events(xml, chapter, node.id, Some(piece.start));
                self.piece(xml, chapter, node, piece, place, link.as_deref());
            }
        }
        self.comment_events(xml, chapter, node.id, None);
    }

    fn link_to(&self, chapter: &Chapter, link: &str) -> Option<String> {
        if is_external(link) {
            return Some(link.to_owned());
        }
        let to = (self.book.place_of_link)(link)?;
        let name = self.book.target(&self.targets, chapter.index, to)?;
        Some(format!("#{name}"))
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
            let known = self.placed_comments.get(&key).cloned();
            if place.event == CommentEvent::Start {
                if known.is_some() {
                    continue;
                }
                let name = format!("Comment{}", self.next_id());
                write_remark(xml, &comment.remark, &name, comment.is_resolved, None);
                for (index, reply) in comment.replies.iter().enumerate() {
                    let own = format!("{name}_{index}");
                    write_remark(xml, reply, &own, comment.is_resolved, Some(&name));
                }
                let entry = (name, comment.replies.len(), true);
                self.placed_comments.insert(key, entry);
            } else if let Some((name, replies, true)) = known {
                for index in 0..replies {
                    let own = format!("{name}_{index}");
                    xml.leaf("office:annotation-end", &[("office:name", &own)]);
                }
                xml.leaf("office:annotation-end", &[("office:name", &name)]);
                self.placed_comments.insert(key, (name, replies, false));
            }
        }
    }

    pub fn change_region(&mut self, tag: &str, record: &Annotation, deleted: &Xml) -> String {
        let id = format!("ct{}", self.next_id());
        let names: [Attribute; 2] = [("xml:id", &id), ("text:id", &id)];
        self.changes.within("text:changed-region", &names, |xml| {
            xml.within(tag, &[], |xml| {
                xml.within("office:change-info", &[], |xml| {
                    let made = record.created_ms.max(0);
                    write_origin(xml, author_of(record), made);
                });
                xml.add(deleted);
            });
        });
        id
    }

    pub fn revised(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        marks: &AnnotationSet,
        mut inside: Xml,
    ) {
        if inside.is_empty() {
            return;
        }
        if let Some(record) = change_of(chapter.document, marks, AnnotationRole::Deletion) {
            let mut text = Xml::default();
            text.within("text:p", &[], |xml| xml.add(&inside));
            let id = self.change_region("text:deletion", record, &text);
            inside = Xml::default();
            inside.leaf("text:change", &[("text:change-id", &id)]);
        }
        for (role, tag) in [
            (AnnotationRole::Formatting, "text:format-change"),
            (AnnotationRole::Insertion, "text:insertion"),
        ] {
            if let Some(record) = change_of(chapter.document, marks, role) {
                let id = self.change_region(tag, record, &Xml::default());
                let mut outside = Xml::default();
                outside.leaf("text:change-start", &[("text:change-id", &id)]);
                outside.add(&inside);
                outside.leaf("text:change-end", &[("text:change-id", &id)]);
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
        link: Option<&str>,
    ) {
        let marks = piece.marks;
        let mut inside = Xml::default();
        match &marks.object {
            Some(object) => {
                for _ in piece.text.chars() {
                    self.object(&mut inside, chapter, node, (object, marks), place);
                }
            }
            None => write_text(&mut inside, piece.text),
        }
        if marks.object.is_none() {
            inside = self.looked(chapter, node, marks, place, (link, inside));
        }
        if let Some(link) = link {
            let mut outside = Xml::default();
            let attributes: [Attribute; 4] = [
                ("xlink:type", &"simple"),
                ("xlink:href", &link),
                ("text:style-name", &HYPERLINK),
                ("text:visited-style-name", &HYPERLINK),
            ];
            outside.within("text:a", &attributes, |xml| xml.add(&inside));
            inside = outside;
        }
        self.revised(xml, chapter, &marks.annotations, inside);
    }

    fn looked(
        &mut self,
        chapter: &Chapter,
        node: &Node,
        marks: &Marks,
        place: &Place,
        (link, mut inside): (Option<&str>, Xml),
    ) -> Xml {
        let format = TextFormat::shown_as(
            chapter.content.sheet.resolved(),
            node,
            (marks, &place.boxed),
            marks.style.and_then(|style| self.names.character(style)),
            link.map(|_| HYPERLINK),
        );
        let mut look = Xml::default();
        write_text_look(&mut look, &format);
        let own = (!look.is_empty()).then(|| self.automatic.name("text", &[], &look));
        let named = format.style.filter(|style| style != HYPERLINK);
        for style in [own, named].into_iter().flatten() {
            let mut outside = Xml::default();
            outside.within("text:span", &[("text:style-name", &style)], |xml| {
                xml.add(&inside);
            });
            inside = outside;
        }
        inside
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
        let size = marks.size_tenths.or(place.boxed.size_tenths);
        let size = size.map_or(look.font_size, |tenths| f64::from(tenths) / 10.0);
        let (extent, lowered) = text_picture_size(&shown, size, place.width);
        self.picture(xml, chapter, &shown.picture, extent, lowered);
    }

    fn note_mark(&mut self, xml: &mut Xml, chapter: &Chapter, note: Id, place: &Place) {
        let Some(number) = chapter.content.numbers.footnote(note) else {
            return;
        };
        let class = self.note_class();
        let key = (chapter.index, note);
        if place.is_in_note || self.written_notes.contains_key(&key) {
            let known = self.written_notes.get(&key);
            xml.within("text:span", &[("text:style-name", &NOTE_MARK)], |xml| {
                let Some(known) = known.filter(|_| !place.is_in_note) else {
                    xml.text(&number.to_string());
                    return;
                };
                let attributes: [Attribute; 3] = [
                    ("text:note-class", &class),
                    ("text:reference-format", &"text"),
                    ("text:ref-name", known),
                ];
                xml.within("text:note-ref", &attributes, |xml| {
                    xml.text(&number.to_string());
                });
            });
            return;
        }
        let Some(node) = chapter.document.node(note) else {
            return;
        };
        let id = format!("note{}", self.next_id());
        self.written_notes.insert(key, id.clone());
        let inside = Place {
            boxed: Marks::default(),
            is_in_note: true,
            is_framed: false,
            ..place.clone()
        };
        let needs_page_break = std::mem::take(&mut self.needs_page_break);
        let is_at_start = std::mem::take(&mut self.is_at_start);
        let opening = self.opening.take();
        let carried = self.carried.take();
        let open_insertion = self.open_insertion.take();
        let mut content = Xml::default();
        self.children(&mut content, chapter, node, &inside);
        self.needs_page_break = needs_page_break;
        self.is_at_start = is_at_start;
        self.opening = opening;
        self.carried = carried;
        self.open_insertion = open_insertion;
        let attributes: [Attribute; 2] = [("text:id", &id), ("text:note-class", &class)];
        xml.within("text:note", &attributes, |xml| {
            xml.within("text:note-citation", &[], |xml| {
                xml.text(&number.to_string());
            });
            xml.within("text:note-body", &[], |xml| xml.add(&content));
        });
    }

    pub fn picture(
        &mut self,
        xml: &mut Xml,
        chapter: &Chapter,
        picture: &Picture,
        size: [f64; 2],
        lowered: Option<f64>,
    ) {
        let Some(file) = self.media_of(chapter.index, &picture.asset) else {
            write_text(xml, &picture.description);
            return;
        };
        let mut look = Properties::default();
        look.add(
            "style:vertical-pos",
            if lowered.is_some() { "from-top" } else { "top" },
        );
        look.add("style:vertical-rel", "baseline");
        for name in [
            "fo:margin-left",
            "fo:margin-right",
            "fo:margin-top",
            "fo:margin-bottom",
        ] {
            look.add(name, "0pt");
        }
        let mut properties = Xml::default();
        look.write(&mut properties, "style:graphic-properties", &Xml::default());
        let style = self.automatic.name("graphic", &[], &properties);
        let name = format!("Picture {}", self.next_id());
        let [width, height] = size.map(length);
        let top = lowered.map(|lowered| length(lowered - size[1]));
        let mut attributes: Vec<Attribute> = vec![
            ("draw:style-name", &style),
            ("draw:name", &name),
            ("text:anchor-type", &"as-char"),
        ];
        if let Some(top) = &top {
            attributes.push(("svg:y", top));
        }
        attributes.extend([
            ("svg:width", &width as &dyn std::fmt::Display),
            ("svg:height", &height),
        ]);
        xml.within("draw:frame", &attributes, |xml| {
            xml.leaf(
                "draw:image",
                &[
                    ("xlink:href", &file),
                    ("xlink:type", &"simple"),
                    ("xlink:show", &"embed"),
                    ("xlink:actuate", &"onLoad"),
                ],
            );
            if !picture.description.is_empty() {
                xml.within("svg:desc", &[], |xml| xml.text(&picture.description));
            }
        });
    }

    fn media_of(&mut self, chapter: usize, asset: &str) -> Option<String> {
        if let Some(known) = self.media.get(asset) {
            return known.clone();
        }
        let found = (self.find_asset)(chapter, asset);
        let file = found.and_then(|found| {
            let extension = picture_extension(&found.media_type)?;
            let number = self.media.values().flatten().count() + 1;
            let file = format!("Pictures/image{number}.{extension}");
            match self.package.add_as_it_is(&file, &found.bytes) {
                Ok(()) => Some(file),
                Err(problem) => {
                    self.problem.get_or_insert(problem);
                    None
                }
            }
        });
        self.media.insert(asset.to_owned(), file.clone());
        file
    }
}

fn write_origin(xml: &mut Xml, author: &str, created_ms: i64) {
    xml.within("dc:creator", &[], |xml| xml.text(author));
    xml.within("dc:date", &[], |xml| xml.text(&moment::text_of(created_ms)));
}

fn write_remark(
    xml: &mut Xml,
    remark: &Remark,
    name: &str,
    is_resolved: bool,
    parent: Option<&str>,
) {
    let mut attributes: Vec<Attribute> =
        vec![("office:name", &name), ("loext:resolved", &is_resolved)];
    if let Some(parent) = &parent {
        attributes.push(("loext:parent-name", parent));
    }
    xml.within("office:annotation", &attributes, |xml| {
        let author = match remark.author_name.trim() {
            "" => "Unknown",
            author => author,
        };
        write_origin(xml, author, remark.created_ms);
        for line in remark.text.split('\n') {
            xml.within("text:p", &[], |xml| write_text(xml, line));
        }
    });
}

pub fn write_text(xml: &mut Xml, text: &str) {
    let mut follows_space = true;
    let mut plain = String::new();
    for letter in text.chars() {
        let is_space = letter == ' ';
        let tag = match letter {
            ' ' if follows_space => "text:s",
            '\t' => "text:tab",
            '\n' | LINE_BREAK => "text:line-break",
            _ => {
                plain.push(letter);
                follows_space = is_space;
                continue;
            }
        };
        xml.text(&plain);
        plain.clear();
        xml.leaf(tag, &[]);
        follows_space = true;
    }
    xml.text(&plain);
}
