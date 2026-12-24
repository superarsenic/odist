use super::style::TextStyle;
use super::tree::Element;
use scribe_core::{LIST_LEVEL_COUNT, ListItem, ListKind};
use std::collections::HashSet;

pub const CHECKED: &str = "\u{2611} ";
pub const UNCHECKED: &str = "\u{2610} ";

#[derive(Clone, Copy)]
pub struct OpenItem {
    pub item: ListItem,
    pub is_started: bool,
}

impl OpenItem {
    pub fn new(item: ListItem) -> Self {
        Self {
            item,
            is_started: false,
        }
    }

    pub fn next(&mut self) -> ListItem {
        if self.is_started {
            return ListItem::new(ListKind::Continuation, self.item.level);
        }
        self.is_started = true;
        self.item
    }

    pub fn turn_into_task(&mut self, checked: bool) {
        if !self.is_started {
            self.item = ListItem {
                checked,
                ..ListItem::new(ListKind::Task, self.item.level)
            };
        }
    }
}

#[derive(Default)]
pub struct Lists(Vec<OpenList>);

struct OpenList {
    next: u32,
    is_first: bool,
}

impl Lists {
    pub fn open(&mut self, element: &Element) {
        let start = element.attribute("start");
        self.0.push(OpenList {
            next: start
                .and_then(|start| start.trim().parse().ok())
                .unwrap_or(1),
            is_first: true,
        });
    }

    pub fn close(&mut self) {
        self.0.pop();
    }

    pub fn item(&mut self, element: &Element, style: &TextStyle) -> ListItem {
        let level = level_of(self.0.len());
        let is_checkbox = element.attribute("role") == Some("checkbox");
        if is_checkbox || element.attribute("aria-checked").is_some() {
            return ListItem {
                checked: element.attribute("aria-checked") == Some("true"),
                ..ListItem::new(ListKind::Task, level)
            };
        }
        let kind = style.list_kind.unwrap_or(ListKind::Bullet);
        let item = ListItem::new(kind, level);
        let Some(list) = self.0.last_mut().filter(|_| kind == ListKind::Number) else {
            return item;
        };
        let expected = if list.is_first { 1 } else { list.next };
        let value = element.attribute("value");
        let value = value.and_then(|value| value.trim().parse().ok());
        let number = value.unwrap_or(list.next);
        list.next = number.saturating_add(1);
        list.is_first = false;
        ListItem {
            start: start_of(number).filter(|_| number != expected),
            ..item
        }
    }
}

fn level_of(depth: usize) -> u8 {
    let level = depth.saturating_sub(1);
    let deepest = LIST_LEVEL_COUNT - 1;
    u8::try_from(level).map_or(deepest, |level| level.min(deepest))
}

fn start_of(number: u32) -> Option<u16> {
    let number = u16::try_from(number).unwrap_or(u16::MAX);
    (number > 0).then_some(number)
}

#[derive(Default)]
pub struct WordLists(HashSet<String>);

impl WordLists {
    pub fn item(description: &str) -> ListItem {
        let level = description
            .split_whitespace()
            .find_map(|word| word.strip_prefix("level")?.parse().ok());
        ListItem::new(ListKind::Bullet, level_of(level.unwrap_or(1)))
    }

    pub fn marked(&mut self, item: ListItem, description: &str, marker: &str) -> ListItem {
        let marker = marker.trim_matches(|letter: char| letter.is_whitespace());
        let digits: String = marker.chars().take_while(char::is_ascii_digit).collect();
        let is_counted = marker.ends_with(['.', ')']) && marker.contains(char::is_alphanumeric);
        if !is_counted && digits.is_empty() {
            return item;
        }
        let is_new = self.0.insert(description.to_owned());
        let number = digits.parse().ok().filter(|number| is_new && *number > 1);
        ListItem {
            start: number.and_then(start_of),
            ..ListItem::new(ListKind::Number, item.level)
        }
    }
}
