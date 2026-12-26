use super::{BorderAction, Edges, LineKind, Rgb};
use scribe_commands::LocalCommand;

pub const EDGES_CONTEXT: &str = "BorderEdges";

pub struct EdgeCommand {
    pub label: &'static str,
    pub choose: &'static str,
    pub add: Option<&'static str>,
    pub action: BorderAction,
}

impl EdgeCommand {
    pub fn shortcut(&self) -> &'static str {
        let command = LocalCommand::find(self.choose);
        command
            .and_then(|command| command.shortcuts.first())
            .map_or("", |keys| keys)
    }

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
    ($name:literal, $label:literal, $edges:expr) => {
        EdgeCommand {
            label: $label,
            choose: concat!("editor.table.borders.edges.", $name),
            add: Some(concat!("editor.table.borders.edges.", $name, ".add")),
            action: BorderAction::Choose($edges),
        }
    };
}

pub const EDGE_COMMANDS: [EdgeCommand; 10] = [
    edge!("all", "All borders", Edges::ALL),
    edge!("outside", "Outside", Edges::OUTSIDE),
    edge!("inside", "Inside", Edges::INSIDE),
    edge!("top", "Top", Edges::TOP),
    edge!("bottom", "Bottom", Edges::BOTTOM),
    edge!("left", "Left", Edges::LEFT),
    edge!("right", "Right", Edges::RIGHT),
    edge!("horizontal", "Inside horizontal", Edges::INSIDE_HORIZONTAL),
    edge!("vertical", "Inside vertical", Edges::INSIDE_VERTICAL),
    EdgeCommand {
        label: "No borders",
        choose: "editor.table.borders.edges.none",
        add: None,
        action: BorderAction::EraseAll,
    },
];

pub struct PenCommand {
    pub label: &'static str,
    pub command: &'static str,
    pub action: BorderAction,
}

macro_rules! pen {
    ($name:literal, $label:literal, $action:expr) => {
        PenCommand {
            label: $label,
            command: concat!("editor.table.borders.", $name),
            action: $action,
        }
    };
}

pub const LINE_COMMANDS: [PenCommand; 5] = [
    pen!("line.solid", "Solid", BorderAction::Draw(LineKind::Solid)),
    pen!(
        "line.dashed",
        "Dashed",
        BorderAction::Draw(LineKind::Dashed)
    ),
    pen!(
        "line.dotted",
        "Dotted",
        BorderAction::Draw(LineKind::Dotted)
    ),
    pen!(
        "line.double",
        "Double",
        BorderAction::Draw(LineKind::Double)
    ),
    pen!("line.none", "No line", BorderAction::Erase),
];

pub const WIDTH_COMMANDS: [PenCommand; 2] = [
    pen!("thicker", "Thicker", BorderAction::Thicker),
    pen!("thinner", "Thinner", BorderAction::Thinner),
];

macro_rules! color {
    ($name:literal, $label:literal, $color:expr) => {
        PenCommand {
            label: $label,
            command: concat!("editor.table.borders.color.", $name),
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

pub fn commands() -> impl Iterator<Item = (&'static str, BorderAction)> {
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
        .find(|(known, _)| *known == command)
        .map(|(_, action)| action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scribe_commands::{KeyPress, Place, Shortcut};
    use std::collections::BTreeSet;

    #[test]
    fn the_picker_runs_the_border_commands_of_the_list() {
        let listed: BTreeSet<&str> = [Place::BorderEdges, Place::BorderLine]
            .into_iter()
            .flat_map(LocalCommand::in_place)
            .map(|command| command.id)
            .collect();
        let known: BTreeSet<&str> = commands().map(|(id, _)| id).collect();
        assert_eq!(known, listed);
        assert_eq!(known.len(), commands().count());
    }

    #[test]
    fn titles_name_what_the_buttons_show() {
        for (id, label) in EDGE_COMMANDS
            .iter()
            .filter(|edge| edge.add.is_some())
            .map(|edge| (edge.choose, edge.label))
            .chain(LINE_COMMANDS.iter().map(|pen| (pen.command, pen.label)))
            .chain(COLOR_COMMANDS.iter().map(|pen| (pen.command, pen.label)))
        {
            let title = LocalCommand::find(id).unwrap().title;
            assert!(title.ends_with(label), "{title}");
        }
    }

    #[test]
    fn every_edge_has_a_key_and_shift_adds_it() {
        for edge in &EDGE_COMMANDS {
            let command = LocalCommand::find(edge.choose).unwrap();
            let [shortcut] = command.shortcuts else {
                panic!("{command:?}");
            };
            let shifted: Shortcut = format!("Shift+{shortcut}").parse().unwrap();
            let stroke = shifted.strokes()[0];
            let press = KeyPress::new(stroke.modifiers, stroke.key);
            let adding = LocalCommand::pressed(Place::BorderEdges, &press).next();
            assert_eq!(adding.map(|command| command.id), edge.add);
        }
    }
}
