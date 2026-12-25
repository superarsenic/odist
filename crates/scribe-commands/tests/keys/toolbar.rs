use scribe_commands::{
    COMFORTABLE_PICKER, Command, Contents, FIXED_TOOLS, Face, LEFT_TOOLS, NARROWEST_PICKER,
    RIGHT_TOOLS, Shown, TOOL_GROUPS, Tool, ToolGroup, ToolbarRoom, ToolbarRows,
};
use scribe_commands::{Condition, EDITOR_OPTIONS};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MENUS_OF_CPP: &str = include_str!("reference/menus.json");

fn all_tools() -> impl Iterator<Item = &'static Tool> {
    [LEFT_TOOLS, FIXED_TOOLS, RIGHT_TOOLS]
        .into_iter()
        .chain(TOOL_GROUPS.iter().map(|group| group.tools))
        .flatten()
}

fn commands(tools: &[Tool]) -> Vec<&'static str> {
    tools
        .iter()
        .filter_map(|tool| match tool {
            Tool::Button(button) => Some(button.command),
            Tool::Filled { command, .. } => Some(*command),
            Tool::Separator | Tool::Options { .. } | Tool::Colors(_) => None,
        })
        .collect()
}

fn described(tool: &Tool) -> Value {
    match tool {
        Tool::Button(button) => match button.face {
            Face::Icon(icon) => json!({ "command": button.command, "icon": icon }),
            Face::Letters { text, bold, italic } => {
                let mut described = json!({ "command": button.command, "letter": text });
                if bold {
                    described["bold"] = true.into();
                }
                if italic {
                    described["italic"] = true.into();
                }
                described
            }
            Face::IconBySwitch { .. } | Face::Word(_) => panic!("{tool:?}"),
        },
        Tool::Colors(color) => {
            json!({ "title": color.title, "automatic": color.no_color, "letter": color.letter })
        }
        Tool::Separator | Tool::Options { .. } | Tool::Filled { .. } => panic!("{tool:?}"),
    }
}

fn width(group: &ToolGroup) -> f32 {
    group.tools.iter().map(|_| 34.0).sum::<f32>() + 17.0
}

fn rows_in(window: f32) -> ToolbarRows {
    ToolbarRoom {
        between_sides: window - 160.0,
        centred: window - 224.0,
        fixed_without_pickers: 270.0,
        arrow: 34.0,
    }
    .rows(width)
}

fn names(groups: &[&ToolGroup]) -> Vec<&'static str> {
    groups.iter().map(|group| group.name).collect()
}

#[test]
fn the_groups_have_the_tools_ranks_and_order_of_the_cpp_version() {
    let reference: Value = serde_json::from_str(MENUS_OF_CPP).unwrap();
    let groups: Vec<Value> = TOOL_GROUPS
        .iter()
        .map(|group| {
            json!({
                "name": group.name,
                "rank": group.rank,
                "tools": group.tools.iter().map(described).collect::<Vec<_>>(),
            })
        })
        .collect();
    assert_eq!(Value::from(groups), reference["toolGroups"]);
}

#[test]
fn the_fixed_tools_stand_in_the_order_of_the_cpp_version() {
    assert_eq!(commands(LEFT_TOOLS), ["view.sidebar.toggle"]);
    assert_eq!(
        commands(FIXED_TOOLS),
        [
            "editor.undo",
            "editor.redo",
            "editor.vim.toggle",
            "editor.styles.edit",
            "editor.format.font",
            "editor.format.size"
        ]
    );
    assert_eq!(
        commands(RIGHT_TOOLS),
        [
            "view.whitePages.toggle",
            "view.pageSetup.toggle",
            "view.theme.toggle"
        ]
    );
    let after_vim = FIXED_TOOLS
        .iter()
        .skip_while(
            |tool| !matches!(tool, Tool::Button(button) if button.command == "editor.vim.toggle"),
        )
        .nth(1);
    assert!(matches!(after_vim, Some(Tool::Options { menu, .. }) if *menu == EDITOR_OPTIONS));
}

#[test]
fn white_pages_have_a_button_only_with_dark_pages() {
    let conditional: Vec<_> = all_tools()
        .filter_map(|tool| match tool {
            Tool::Button(button) => button.shown.map(|shown| (button.command, shown)),
            _ => None,
        })
        .collect();
    assert_eq!(
        conditional,
        [(
            "view.whitePages.toggle",
            Shown::When(Condition::HasDarkPages)
        )]
    );
}

#[test]
fn every_tool_names_a_command_and_stands_in_one_place() {
    let commands: Vec<_> = all_tools()
        .flat_map(|tool| commands(std::slice::from_ref(tool)))
        .collect();
    for id in &commands {
        assert!(Command::find(id).is_some(), "{id}");
    }
    assert_eq!(
        commands.iter().collect::<BTreeSet<_>>().len(),
        commands.len()
    );
}

#[test]
fn lists_filled_by_the_interface_are_named_once() {
    let filled: Vec<_> = all_tools()
        .filter_map(|tool| match tool {
            Tool::Filled { contents, .. } => Some(*contents),
            Tool::Colors(color) => Some(color.contents),
            _ => None,
        })
        .collect();
    assert_eq!(
        filled,
        [
            Contents::ParagraphStyles,
            Contents::Fonts,
            Contents::TextSizes,
            Contents::TextColors,
            Contents::Highlights
        ]
    );
}

#[test]
fn a_wider_window_never_shows_fewer_groups_and_no_group_is_lost() {
    let mut before = 0;
    for window in (400_u16..2000).step_by(10) {
        let rows = rows_in(window.into());
        assert!(rows.first.len() >= before, "{window}");
        before = rows.first.len();
        assert_eq!(rows.first.len() + rows.second.len(), TOOL_GROUPS.len());
        let last_shown = rows.first.iter().map(|group| group.rank).max();
        let first_hidden = rows.second.iter().map(|group| group.rank).min();
        assert!(first_hidden.is_none_or(|hidden| last_shown < Some(hidden)));
    }
    assert_eq!(before, TOOL_GROUPS.len());
}

#[test]
fn the_least_used_groups_move_to_the_second_row_and_keep_their_order() {
    let rows = rows_in(1150.0);
    assert_eq!(names(&rows.first), ["textTools", "inkTools", "alignTools"]);
    assert_eq!(
        names(&rows.second),
        ["moreTextTools", "listTools", "insertTools"]
    );
}

#[test]
fn bold_and_alignment_may_leave_the_centre_and_bold_squeezes_the_pickers() {
    let rank = |rank| {
        TOOL_GROUPS
            .iter()
            .find(|group| group.rank == rank)
            .map(width)
            .unwrap()
    };
    let shown = |between_sides| {
        let room = ToolbarRoom {
            between_sides,
            centred: 0.0,
            fixed_without_pickers: 270.0,
            arrow: 34.0,
        };
        names(&room.rows(width).first)
    };
    let with_bold = 304.0 + rank(1) + 2.0 * NARROWEST_PICKER;
    assert!(shown(with_bold - 1.0).is_empty());
    assert_eq!(shown(with_bold), ["textTools"]);
    let with_alignment = 304.0 + rank(1) + rank(2) + 2.0 * COMFORTABLE_PICKER;
    assert_eq!(shown(with_alignment - 1.0), ["textTools"]);
    assert_eq!(shown(with_alignment), ["textTools", "alignTools"]);
    assert_eq!(shown(5000.0), ["textTools", "alignTools"]);
}
