use super::look::{Indents, write_indents};
use crate::office::xml::Xml;
use odist_core::{LIST_LEVEL_COUNT, ListItem, ListKind};

const INDENT_PER_LEVEL: f64 = 2.0;
const ROOM_FOR_LABEL: f64 = 1.75;
const NUMBER_FORMATS: [&str; 3] = ["decimal", "lowerLetter", "lowerRoman"];
const BULLETS: u32 = 1;
const TASKS: u32 = 2;
const CHECKED_TASKS: u32 = 3;
const SYMBOLS: &str = "Segoe UI Symbol";

struct Begun {
    number: u32,
    level: u8,
    start: u32,
}

#[derive(Default)]
pub struct Numbering(Vec<Begun>);

#[derive(Clone, Copy)]
struct Open {
    level: u8,
    list: Option<(u32, u32)>,
}

#[derive(Default)]
pub struct ListRun(Vec<Open>);

pub fn list_indent(level: u8, body_size: f64) -> f64 {
    f64::from(level + 1) * INDENT_PER_LEVEL * body_size
}

pub fn label_indent(body_size: f64) -> f64 {
    -ROOM_FOR_LABEL * body_size
}

impl ListRun {
    pub fn list_for(
        &mut self,
        numbering: &mut Numbering,
        item: ListItem,
        number: Option<u32>,
    ) -> Option<u32> {
        if item.kind == ListKind::Continuation {
            return None;
        }
        self.0.retain(|open| open.level <= item.level);
        let same = self.0.pop_if(|open| open.level == item.level);
        let Some(number) = number.filter(|_| item.kind == ListKind::Number) else {
            self.0.push(Open {
                level: item.level,
                list: None,
            });
            return Some(match item.kind {
                ListKind::Task if item.checked => CHECKED_TASKS,
                ListKind::Task => TASKS,
                _ => BULLETS,
            });
        };
        let going_on = same.and_then(|open| open.list);
        let going_on = going_on.filter(|(_, last)| last.checked_add(1) == Some(number));
        let around = self.0.last().and_then(|open| open.list);
        let around = around.filter(|_| same.is_none() && number == 1);
        let list = match going_on.or(around) {
            Some((list, _)) => list,
            None => numbering.begin(item.level, number),
        };
        self.0.push(Open {
            level: item.level,
            list: Some((list, number)),
        });
        Some(list)
    }
}

impl Numbering {
    fn begin(&mut self, level: u8, start: u32) -> u32 {
        let number = CHECKED_TASKS + 1 + self.0.len() as u32;
        self.0.push(Begun {
            number,
            level,
            start,
        });
        number
    }

    pub fn xml(&self, namespace: &str, body_size: f64) -> Xml {
        Xml::document("w:numbering", &[("xmlns:w", &namespace)], |xml| {
            let bullet = |level: u8| {
                let label = ListItem::new(ListKind::Bullet, level).label(None);
                ("bullet", label, None)
            };
            let numbered = |level: u8| {
                let format = NUMBER_FORMATS[usize::from(level) % NUMBER_FORMATS.len()];
                (format, format!("%{}.", level + 1), None)
            };
            let task = |is_checked| {
                move |level| {
                    let item = ListItem {
                        checked: is_checked,
                        ..ListItem::new(ListKind::Task, level)
                    };
                    ("bullet", item.label(None), Some(SYMBOLS))
                }
            };
            write_levels(xml, 0, body_size, numbered);
            write_levels(xml, BULLETS, body_size, bullet);
            write_levels(xml, TASKS, body_size, task(false));
            write_levels(xml, CHECKED_TASKS, body_size, task(true));
            for list in [BULLETS, TASKS, CHECKED_TASKS] {
                xml.within("w:num", &[("w:numId", &list)], |xml| {
                    xml.leaf("w:abstractNumId", &[("w:val", &list)]);
                });
            }
            for begun in &self.0 {
                xml.within("w:num", &[("w:numId", &begun.number)], |xml| {
                    xml.leaf("w:abstractNumId", &[("w:val", &0)]);
                    xml.within("w:lvlOverride", &[("w:ilvl", &begun.level)], |xml| {
                        xml.leaf("w:startOverride", &[("w:val", &begun.start)]);
                    });
                });
            }
        })
    }
}

fn write_levels(
    xml: &mut Xml,
    list: u32,
    body_size: f64,
    label_of: impl Fn(u8) -> (&'static str, String, Option<&'static str>),
) {
    xml.within("w:abstractNum", &[("w:abstractNumId", &list)], |xml| {
        xml.leaf("w:multiLevelType", &[("w:val", &"multilevel")]);
        for level in 0..LIST_LEVEL_COUNT {
            let (format, label, font) = label_of(level);
            xml.within("w:lvl", &[("w:ilvl", &level)], |xml| {
                xml.leaf("w:start", &[("w:val", &1)]);
                xml.leaf("w:numFmt", &[("w:val", &format)]);
                xml.leaf("w:lvlText", &[("w:val", &label)]);
                xml.leaf("w:lvlJc", &[("w:val", &"left")]);
                xml.within("w:pPr", &[], |xml| {
                    let indents = Indents {
                        start: list_indent(level, body_size),
                        end: 0.0,
                        first_line: label_indent(body_size),
                    };
                    write_indents(xml, indents);
                });
                if let Some(font) = font {
                    xml.within("w:rPr", &[], |xml| {
                        xml.leaf(
                            "w:rFonts",
                            &[
                                ("w:ascii", &font),
                                ("w:hAnsi", &font),
                                ("w:eastAsia", &font),
                                ("w:cs", &font),
                            ],
                        );
                    });
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{CHECKED_TASKS, ListRun, Numbering};
    use odist_core::{
        Attributes, Document, DocumentParts, Id, ListItem, ListKind, Node, Numbers, Text, attribute,
    };
    use proptest::prelude::*;

    fn items() -> impl Strategy<Value = Vec<Option<ListItem>>> {
        let kind = prop::sample::select(vec![
            ListKind::Number,
            ListKind::Number,
            ListKind::Bullet,
            ListKind::Continuation,
        ]);
        let start = prop::option::weighted(0.1, 1..6_u16);
        let item = (kind, 0..4_u8, start).prop_map(|(kind, level, start)| ListItem {
            start: start.filter(|_| kind == ListKind::Number),
            ..ListItem::new(kind, level)
        });
        prop::collection::vec(prop::option::weighted(0.9, item), 1..24)
    }

    proptest! {
        #[test]
        fn word_counts_the_items_as_odist_does(items in items()) {
            let nodes = items.iter().map(|item| {
                let mut node = Node::paragraph(Text::plain("x"));
                let value = item.map(ListItem::to_attribute);
                node.attributes = Attributes::default().with(attribute::LIST, value);
                node
            });
            let parts = DocumentParts::in_order(Id::generate(), nodes.collect());
            let document = Document::from_parts(parts).unwrap();
            let numbers = Numbers::of(&document);
            let (mut numbering, mut run) = (Numbering::default(), ListRun::default());
            let mut counted = vec![[0_u32; 9]];
            for (node, item) in document.paragraphs().zip(&items) {
                let Some(item) = item else {
                    run = ListRun::default();
                    continue;
                };
                let wanted = numbers.list_number(node.id);
                let Some(list) = run.list_for(&mut numbering, *item, wanted) else {
                    continue;
                };
                let Some(wanted) = wanted else {
                    continue;
                };
                let index = (list - CHECKED_TASKS) as usize;
                let level = usize::from(item.level);
                if index == counted.len() {
                    let begun = numbering.0.last().unwrap();
                    prop_assert_eq!((begun.number, begun.level), (list, item.level));
                    counted.push([0; 9]);
                    counted[index][level] = begun.start - 1;
                }
                counted[index][level] += 1;
                counted[index][level + 1..].fill(0);
                prop_assert_eq!(counted[index][level], wanted);
            }
        }
    }
}
