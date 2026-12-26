use crate::command::{Command, Condition};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menu {
    pub title: &'static str,
    pub items: &'static [MenuItem],
    pub stays_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Separator,
    Entry(MenuEntry),
    Submenu(Submenu),
    Part(Shown, &'static [MenuItem]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuEntry {
    pub command: &'static str,
    pub own_label: Option<&'static str>,
    pub is_switch: bool,
    pub needs_switched_on: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Submenu {
    pub label: &'static str,
    pub items: &'static [MenuItem],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    When(Condition),
    Unless(Condition),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRow {
    Separator,
    Entry(MenuEntry),
    Submenu(Submenu),
}

impl MenuEntry {
    pub fn label(&self) -> &'static str {
        self.own_label
            .or_else(|| Command::find(self.command).map(|command| command.title))
            .unwrap_or(self.command)
    }
}

impl Menu {
    pub fn rows(&self, holds: impl Fn(Condition) -> bool) -> Vec<MenuRow> {
        rows_of(self.items, &holds)
    }
}

impl Submenu {
    pub fn rows(&self, holds: impl Fn(Condition) -> bool) -> Vec<MenuRow> {
        rows_of(self.items, &holds)
    }
}

impl Shown {
    fn applies(self, holds: &impl Fn(Condition) -> bool) -> bool {
        match self {
            Self::When(condition) => holds(condition),
            Self::Unless(condition) => !holds(condition),
        }
    }
}

fn rows_of(items: &[MenuItem], holds: &impl Fn(Condition) -> bool) -> Vec<MenuRow> {
    let mut rows = Vec::new();
    collect_rows(items, holds, &mut rows);
    if rows.last() == Some(&MenuRow::Separator) {
        rows.pop();
    }
    rows
}

fn collect_rows(items: &[MenuItem], holds: &impl Fn(Condition) -> bool, rows: &mut Vec<MenuRow>) {
    for item in items {
        match *item {
            MenuItem::Separator => {
                if !matches!(rows.last(), None | Some(MenuRow::Separator)) {
                    rows.push(MenuRow::Separator);
                }
            }
            MenuItem::Entry(entry) => rows.push(MenuRow::Entry(entry)),
            MenuItem::Submenu(submenu) => rows.push(MenuRow::Submenu(submenu)),
            MenuItem::Part(shown, part) => {
                if shown.applies(holds) {
                    collect_rows(part, holds, rows);
                }
            }
        }
    }
}
