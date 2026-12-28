use super::runs::write_text;
use crate::office::book::Book;
use crate::office::heads::{ChapterHeads, Head, Heads, text_of};
use crate::office::xml::{Attribute, Xml};

pub const SEVERAL_PLACES: &str = "HeadTabs";
pub const HEAD_STYLES: [(&str, &str); 4] = [
    ("HeadStart", "start"),
    ("HeadCenter", "center"),
    ("HeadEnd", "end"),
    (SEVERAL_PLACES, "start"),
];
const USUAL_PAGE: &str = "Standard";
const FIRST_PAGE: &str = "First Page";

struct Master {
    shown_name: String,
    next: Option<String>,
    heads: Heads,
    left: Option<Heads>,
}

#[derive(Default)]
pub struct Masters {
    all: Vec<Master>,
    openings: Vec<Option<String>>,
}

fn style_name(shown: &str) -> String {
    shown.replace(' ', "_20_")
}

pub fn layout_name([has_header, has_footer]: [bool; 2]) -> String {
    let header = if has_header { "Header" } else { "" };
    let footer = if has_footer { "Footer" } else { "" };
    format!("Page{header}{footer}")
}

impl Master {
    fn layout(&self) -> [bool; 2] {
        [true, false].map(|is_top| {
            let left = self.left.as_ref();
            !self.heads.at(is_top).is_empty()
                || left.is_some_and(|left| !left.at(is_top).is_empty())
        })
    }
}

impl Masters {
    pub fn of(book: &Book) -> Self {
        let mut masters = Self::default();
        let mut current = String::new();
        for index in 0..book.chapters.len().max(1) {
            let heads = ChapterHeads::of(book, index);
            let number = index + 1;
            let usual = masters.add(Master {
                shown_name: if index == 0 {
                    USUAL_PAGE.to_owned()
                } else {
                    format!("Chapter {number}")
                },
                next: None,
                heads: heads.usual,
                left: heads.left,
            });
            let first = heads.first.map(|first| {
                masters.add(Master {
                    shown_name: if index == 0 {
                        FIRST_PAGE.to_owned()
                    } else {
                        format!("{FIRST_PAGE} {number}")
                    },
                    next: Some(usual.clone()),
                    heads: first,
                    left: None,
                })
            });
            let is_new = first.is_some() || current != usual;
            let opening = first.unwrap_or_else(|| usual.clone());
            masters.openings.push(is_new.then(|| style_name(&opening)));
            current = usual;
        }
        masters
    }

    fn add(&mut self, master: Master) -> String {
        let is_same = |known: &&Master| {
            (&known.next, &known.heads, &known.left) == (&master.next, &master.heads, &master.left)
        };
        if let Some(known) = self.all.iter().find(is_same) {
            return known.shown_name.clone();
        }
        let name = master.shown_name.clone();
        self.all.push(master);
        name
    }

    pub fn opening(&self, chapter: usize) -> Option<String> {
        self.openings.get(chapter).cloned().flatten()
    }

    pub fn layouts(&self) -> Vec<[bool; 2]> {
        let mut layouts: Vec<[bool; 2]> = self.all.iter().map(Master::layout).collect();
        layouts.sort_unstable();
        layouts.dedup();
        layouts
    }

    pub fn write(&self, xml: &mut Xml) {
        for master in &self.all {
            let name = style_name(&master.shown_name);
            let next = master.next.as_deref().map(style_name);
            let layout = layout_name(master.layout());
            let mut attributes: Vec<Attribute> = vec![("style:name", &name)];
            if name != master.shown_name {
                attributes.push(("style:display-name", &master.shown_name));
            }
            attributes.push(("style:page-layout-name", &layout));
            if let Some(next) = &next {
                attributes.push(("style:next-style-name", next));
            }
            xml.within("style:master-page", &attributes, |xml| {
                let [has_header, has_footer] = master.layout();
                for (is_here, is_top, tag) in [
                    (has_header, true, "style:header"),
                    (has_footer, false, "style:footer"),
                ] {
                    if !is_here {
                        continue;
                    }
                    xml.within(tag, &[], |xml| write_head(xml, master.heads.at(is_top)));
                    if let Some(left) = &master.left {
                        let tag = format!("{tag}-left");
                        xml.within(&tag, &[], |xml| write_head(xml, left.at(is_top)));
                    }
                }
            });
        }
    }
}

fn write_head(xml: &mut Xml, head: &Head) {
    let only = head.only_place();
    let style = only.map_or(SEVERAL_PLACES, |place| HEAD_STYLES[place].0);
    xml.within("text:p", &[("text:style-name", &style)], |xml| {
        for (place, parts) in head.places().into_iter().enumerate() {
            if place > 0 && only.is_none() && !head.is_empty() {
                xml.leaf("text:tab", &[]);
            }
            for (index, part) in parts.iter().enumerate() {
                if index > 0 {
                    xml.text("\u{2003}");
                }
                if let Some(text) = text_of(part) {
                    write_text(xml, text);
                } else {
                    let current = [("text:select-page", &"current" as _)];
                    xml.within("text:page-number", &current, |xml| xml.text("1"));
                }
            }
        }
    });
}
