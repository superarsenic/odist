use super::look::length;
use crate::office::frames::{label_indent, list_indent};
use crate::office::xml::Xml;
use odist_core::{LIST_LEVEL_COUNT, ListItem, ListKind};

const NUMBER_FORMATS: [&str; 3] = ["1", "a", "i"];
const NUMBERS: &str = "Odist_20_Numbers";
const BULLETS: &str = "Odist_20_Bullets";
const TASKS: &str = "Odist_20_Tasks";
const DONE: &str = "Odist_20_Tasks_20_Done";
const SYMBOLS: &str = "'Segoe UI Symbol'";

struct Open {
    style: Option<&'static str>,
    number: u32,
}

#[derive(Default)]
pub struct Lists {
    open: Vec<Open>,
    has_numbers: [bool; LIST_LEVEL_COUNT as usize],
}

fn style_of(item: ListItem) -> Option<&'static str> {
    match item.kind {
        ListKind::Continuation => None,
        ListKind::Number => Some(NUMBERS),
        ListKind::Task if item.checked => Some(DONE),
        ListKind::Task => Some(TASKS),
        ListKind::Bullet => Some(BULLETS),
    }
}

impl Lists {
    pub fn close(&mut self, xml: &mut Xml) {
        self.close_to(xml, 0);
        *self = Self::default();
    }

    fn close_to(&mut self, xml: &mut Xml, depth: usize) {
        while self.open.len() > depth {
            self.open.pop();
            xml.close("text:list-item");
            xml.close("text:list");
        }
    }

    pub fn begin(&mut self, xml: &mut Xml, item: ListItem, number: Option<u32>) {
        let depth = usize::from(item.level) + 1;
        self.close_to(xml, depth);
        let style = style_of(item);
        let is_here = self.open.len() == depth;
        if style.is_none() && is_here {
            return;
        }
        let same = self
            .open
            .last()
            .filter(|open| is_here && open.style == style);
        let expected = same.map(|open| open.number + 1);
        if same.is_some() {
            xml.close("text:list-item");
            self.open.pop();
        } else if is_here {
            self.close_to(xml, depth - 1);
        }
        while self.open.len() + 1 < depth {
            xml.open(
                "text:list",
                &[("text:style-name", &style.unwrap_or(BULLETS))],
            );
            xml.open("text:list-item", &[]);
            self.open.push(Open {
                style: None,
                number: 0,
            });
        }
        if expected.is_none() {
            xml.open(
                "text:list",
                &[("text:style-name", &style.unwrap_or(BULLETS))],
            );
        }
        let number = number.filter(|_| item.kind == ListKind::Number);
        let level = usize::from(item.level);
        let was_used = self.has_numbers.get(level).copied().unwrap_or(false);
        let is_expected = |number| match expected {
            Some(expected) => number == expected,
            None => number == 1 && !was_used,
        };
        match number.filter(|number| !is_expected(*number)) {
            Some(start) => xml.open("text:list-item", &[("text:start-value", &start)]),
            None => xml.open("text:list-item", &[]),
        }
        if number.is_some()
            && let Some(used) = self.has_numbers.get_mut(level)
        {
            *used = true;
        }
        self.open.push(Open {
            style,
            number: number.unwrap_or(0),
        });
    }
}

pub fn write_list_styles(xml: &mut Xml, body_size: f64) {
    let task = |checked| ListItem {
        checked,
        ..ListItem::new(ListKind::Task, 0)
    };
    for (name, item) in [
        (NUMBERS, ListItem::new(ListKind::Number, 0)),
        (BULLETS, ListItem::new(ListKind::Bullet, 0)),
        (TASKS, task(false)),
        (DONE, task(true)),
    ] {
        let shown = name.replace("_20_", " ");
        let names: [(&str, &dyn std::fmt::Display); 2] =
            [("style:name", &name), ("style:display-name", &shown)];
        xml.within("text:list-style", &names, |xml| {
            for level in 0..LIST_LEVEL_COUNT {
                write_level(xml, ListItem { level, ..item }, body_size);
            }
        });
    }
}

fn write_level(xml: &mut Xml, item: ListItem, body_size: f64) {
    let start = length(list_indent(item.level, body_size));
    let look = |xml: &mut Xml| {
        let mode = "label-alignment";
        xml.within(
            "style:list-level-properties",
            &[("text:list-level-position-and-space-mode", &mode)],
            |xml| {
                xml.leaf(
                    "style:list-level-label-alignment",
                    &[
                        ("text:label-followed-by", &"listtab"),
                        ("text:list-tab-stop-position", &start),
                        ("fo:text-indent", &length(label_indent(body_size))),
                        ("fo:margin-left", &start),
                    ],
                );
            },
        );
    };
    let number = item.level + 1;
    if item.kind == ListKind::Number {
        let format = NUMBER_FORMATS[usize::from(item.level) % NUMBER_FORMATS.len()];
        xml.within(
            "text:list-level-style-number",
            &[
                ("text:level", &number),
                ("style:num-format", &format),
                ("style:num-suffix", &"."),
            ],
            look,
        );
        return;
    }
    let label = item.label(None);
    let label = label.chars().next().unwrap_or('•');
    xml.within(
        "text:list-level-style-bullet",
        &[("text:level", &number), ("text:bullet-char", &label)],
        |xml| {
            look(xml);
            if item.kind == ListKind::Task {
                xml.leaf("style:text-properties", &[("fo:font-family", &SYMBOLS)]);
            }
        },
    );
}
