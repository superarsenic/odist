use super::blocks::{field_character, field_start};
use super::look::twentieths;
use super::parts::part;
use super::runs::write_text;
use crate::office::book::Book;
use crate::office::heads::{ChapterHeads, Head, Heads, text_of};
use crate::office::xml::Xml;
use std::collections::HashMap;

const PLACES: [&str; 3] = ["left", "center", "right"];

pub struct Reference {
    pub kind: &'static str,
    pub pages: &'static str,
    pub id: String,
}

pub struct HeadsOfChapter {
    pub references: Vec<Reference>,
    pub first_page_differs: bool,
}

struct Part {
    kind: &'static str,
    id: String,
    file: String,
    head: Head,
}

#[derive(Default)]
pub struct PlacedHeads {
    chapters: Vec<HeadsOfChapter>,
    parts: Vec<Part>,
}

impl PlacedHeads {
    pub fn of(book: &Book) -> Self {
        let mut placed = Self::default();
        let mut known: HashMap<(&str, &str), Head> = HashMap::new();
        for index in 0..book.chapters.len() {
            let heads = ChapterHeads::of(book, index);
            let first_page_differs = heads.first.is_some();
            let kinds = [
                ("default", Some(heads.usual)),
                ("even", heads.left),
                ("first", heads.first),
            ];
            let mut references = Vec::new();
            for (kind, is_top) in [("header", true), ("footer", false)] {
                for (pages, heads) in &kinds {
                    let Some(head) = heads.as_ref().map(|heads: &Heads| heads.at(is_top)) else {
                        continue;
                    };
                    let before = known.entry((kind, *pages)).or_default();
                    if before != head {
                        before.clone_from(head);
                        let id = placed.part(kind, head);
                        references.push(Reference { kind, pages, id });
                    }
                }
            }
            placed.chapters.push(HeadsOfChapter {
                references,
                first_page_differs,
            });
        }
        placed
    }

    fn part(&mut self, kind: &'static str, head: &Head) -> String {
        let mut parts = self.parts.iter();
        if let Some(known) = parts.find(|part| part.kind == kind && part.head == *head) {
            return known.id.clone();
        }
        let number = self.parts.len() + 1;
        let id = format!("rIdHead{number}");
        self.parts.push(Part {
            kind,
            id: id.clone(),
            file: format!("{kind}{number}.xml"),
            head: head.clone(),
        });
        id
    }

    pub fn of_chapter(&self, index: usize) -> Option<&HeadsOfChapter> {
        self.chapters.get(index)
    }

    pub fn parts(&self, width: f64) -> Vec<(&'static str, String, String, Xml)> {
        let parts = self.parts.iter().map(|part| {
            let xml = head_xml(part.kind, &part.head, width);
            (part.kind, part.id.clone(), part.file.clone(), xml)
        });
        parts.collect()
    }
}

fn head_xml(kind: &str, head: &Head, width: f64) -> Xml {
    let tag = if kind == "header" { "w:hdr" } else { "w:ftr" };
    let only = head.only_place();
    part(tag, |xml| {
        xml.within("w:p", &[], |xml| {
            xml.within("w:pPr", &[], |xml| {
                if only.is_none() && !head.is_empty() {
                    xml.within("w:tabs", &[], |xml| {
                        for (side, share) in [("center", 0.5), ("right", 1.0)] {
                            let place = twentieths(width * share);
                            xml.leaf("w:tab", &[("w:val", &side), ("w:pos", &place)]);
                        }
                    });
                }
                xml.leaf("w:spacing", &[("w:before", &0), ("w:after", &0)]);
                xml.leaf("w:jc", &[("w:val", &PLACES[only.unwrap_or(0)])]);
            });
            for (place, parts) in head.places().into_iter().enumerate() {
                if place > 0 && only.is_none() && !head.is_empty() {
                    xml.within("w:r", &[], |xml| xml.leaf("w:tab", &[]));
                }
                for (index, part) in parts.iter().enumerate() {
                    if index > 0 {
                        xml.within("w:r", &[], |xml| write_text(xml, "\u{2003}", false));
                    }
                    if let Some(text) = text_of(part) {
                        xml.within("w:r", &[], |xml| write_text(xml, text, false));
                    } else {
                        field_start(xml, " PAGE ");
                        xml.within("w:r", &[], |xml| write_text(xml, "1", false));
                        field_character(xml, "end");
                    }
                }
            }
        });
    })
}
