use super::{BorderAction, Edges, LineKind, Rgb};
use crate::commands::{Command, Shortcut};

const CATEGORY: &str = "Table";

pub const EDGES_CONTEXT: &str = "BorderEdges";

pub struct EdgeCommand {
    pub label: &'static str,
    pub choose: Command,
    pub add: Option<Command>,
    pub action: BorderAction,
    pub key: &'static str,
}

impl EdgeCommand {
    pub fn drawn_edges(&self) -> Edges {
        match self.action {
            BorderAction::Choose(edges) => edges,
            _ => Edges::NONE,
        }
    }

    pub fn adding(&self) -> BorderAction {
        match self.action {
            BorderAction::Choose(edges) => BorderAction::Add(edges),
            other => other,
        }
    }
}

macro_rules! edge {
    ($name:literal, $label:literal, $edges:expr, $key:literal) => {
        EdgeCommand {
            label: $label,
            choose: Command {
                id: concat!("editor.table.borders.edges.", $name),
                title: concat!("Border edges: ", $label),
                category: CATEGORY,
            },
            add: Some(Command {
                id: concat!("editor.table.borders.edges.", $name, ".add"),
                title: concat!("Border edges: add or remove ", $label),
                category: CATEGORY,
            }),
            action: BorderAction::Choose($edges),
            key: $key,
        }
    };
}

pub const EDGE_COMMANDS: [EdgeCommand; 10] = [
    edge!("all", "All borders", Edges::ALL, "a"),
    edge!("outside", "Outside", Edges::OUTSIDE, "o"),
    edge!("inside", "Inside", Edges::INSIDE, "i"),
    edge!("top", "Top", Edges::TOP, "t"),
    edge!("bottom", "Bottom", Edges::BOTTOM, "b"),
    edge!("left", "Left", Edges::LEFT, "l"),
    edge!("right", "Right", Edges::RIGHT, "r"),
    edge!(
        "horizontal",
        "Inside horizontal",
        Edges::INSIDE_HORIZONTAL,
        "h"
    ),
    edge!("vertical", "Inside vertical", Edges::INSIDE_VERTICAL, "v"),
    EdgeCommand {
        label: "No borders",
        choose: Command {
            id: "editor.table.borders.edges.none",
            title: "Remove all border lines",
            category: CATEGORY,
        },
        add: None,
        action: BorderAction::EraseAll,
        key: "n",
    },
];

pub struct PenCommand {
    pub label: &'static str,
    pub command: Command,
    pub action: BorderAction,
}

macro_rules! pen {
    ($name:literal, $title:literal, $label:literal, $action:expr) => {
        PenCommand {
            label: $label,
            command: Command {
                id: concat!("editor.table.borders.", $name),
                title: $title,
                category: CATEGORY,
            },
            action: $action,
        }
    };
}

pub const LINE_COMMANDS: [PenCommand; 5] = [
    pen!(
        "line.solid",
        "Border line: Solid",
        "Solid",
        BorderAction::Draw(LineKind::Solid)
    ),
    pen!(
        "line.dashed",
        "Border line: Dashed",
        "Dashed",
        BorderAction::Draw(LineKind::Dashed)
    ),
    pen!(
        "line.dotted",
        "Border line: Dotted",
        "Dotted",
        BorderAction::Draw(LineKind::Dotted)
    ),
    pen!(
        "line.double",
        "Border line: Double",
        "Double",
        BorderAction::Draw(LineKind::Double)
    ),
    pen!(
        "line.none",
        "Border line: No line",
        "No line",
        BorderAction::Erase
    ),
];

pub const WIDTH_COMMANDS: [PenCommand; 2] = [
    pen!(
        "thicker",
        "Thicker border lines",
        "Thicker",
        BorderAction::Thicker
    ),
    pen!(
        "thinner",
        "Thinner border lines",
        "Thinner",
        BorderAction::Thinner
    ),
];

macro_rules! color {
    ($name:literal, $label:literal, $color:expr) => {
        PenCommand {
            label: $label,
            command: Command {
                id: concat!("editor.table.borders.color.", $name),
                title: concat!("Border colour: ", $label),
                category: CATEGORY,
            },
            action: BorderAction::Color($color),
        }
    };
}

pub const COLOR_COMMANDS: [PenCommand; 10] = [
    color!("automatic", "Automatic", None),
    color!("black", "Black", Some(Rgb(0x000000))),
    color!("grey", "Grey", Some(Rgb(0x7f7f7f))),
    color!("red", "Red", Some(Rgb(0xc00000))),
    color!("orange", "Orange", Some(Rgb(0xe36c0a))),
    color!("gold", "Gold", Some(Rgb(0xbf9000))),
    color!("green", "Green", Some(Rgb(0x2e7d32))),
    color!("blue", "Blue", Some(Rgb(0x1f5fbf))),
    color!("purple", "Purple", Some(Rgb(0x7030a0))),
    color!("white", "White", Some(Rgb(0xffffff))),
];

const ADDING_KEYS: [(&str, &str); 9] = [
    ("shift-a", "editor.table.borders.edges.all.add"),
    ("shift-o", "editor.table.borders.edges.outside.add"),
    ("shift-i", "editor.table.borders.edges.inside.add"),
    ("shift-t", "editor.table.borders.edges.top.add"),
    ("shift-b", "editor.table.borders.edges.bottom.add"),
    ("shift-l", "editor.table.borders.edges.left.add"),
    ("shift-r", "editor.table.borders.edges.right.add"),
    ("shift-h", "editor.table.borders.edges.horizontal.add"),
    ("shift-v", "editor.table.borders.edges.vertical.add"),
];

pub fn commands() -> impl Iterator<Item = (Command, BorderAction)> {
    let edges = EDGE_COMMANDS.iter().flat_map(|edge| {
        let choose = Some((edge.choose, edge.action));
        let add = edge.add.map(|command| (command, edge.adding()));
        choose.into_iter().chain(add)
    });
    let pens = LINE_COMMANDS
        .iter()
        .chain(&WIDTH_COMMANDS)
        .chain(&COLOR_COMMANDS)
        .map(|pen| (pen.command, pen.action));
    edges.chain(pens)
}

pub fn action_of(command: &str) -> Option<BorderAction> {
    commands()
        .find(|(known, _)| known.id == command)
        .map(|(_, action)| action)
}

pub fn shortcuts() -> impl Iterator<Item = Shortcut> {
    let choosing = EDGE_COMMANDS.iter().map(|edge| (edge.key, edge.choose.id));
    let erasing = [
        ("delete", "editor.table.borders.line.none"),
        ("backspace", "editor.table.borders.line.none"),
    ];
    choosing
        .chain(ADDING_KEYS)
        .chain(erasing)
        .map(|(keys, command)| Shortcut {
            keys,
            command,
            context: EDGES_CONTEXT,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_command_has_its_own_name_and_title() {
        let all: Vec<_> = commands().map(|(command, _)| command).collect();
        let ids: HashSet<_> = all.iter().map(|command| command.id).collect();
        let titles: HashSet<_> = all.iter().map(|command| command.title).collect();
        assert_eq!((ids.len(), titles.len()), (all.len(), all.len()));
    }

    #[test]
    fn every_edge_has_a_key_and_shift_adds_it() {
        let shortcuts: Vec<_> = shortcuts().collect();
        let command_of = |keys: &str| {
            shortcuts
                .iter()
                .find(|shortcut| shortcut.keys == keys)
                .map(|shortcut| shortcut.command)
        };
        for edge in &EDGE_COMMANDS {
            assert_eq!(command_of(edge.key), Some(edge.choose.id));
            let adding = command_of(&format!("shift-{}", edge.key));
            assert_eq!(adding, edge.add.map(|command| command.id));
        }
    }

    #[test]
    fn shortcuts_run_known_commands_and_dont_collide() {
        let mut keys = HashSet::new();
        for shortcut in shortcuts() {
            assert!(action_of(shortcut.command).is_some(), "{shortcut:?}");
            assert!(keys.insert(shortcut.keys), "{shortcut:?}");
        }
    }
}
