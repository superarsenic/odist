use crate::boxes::in_a_large_window;
use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use serde_json::Value;

const ROLES_THAT_NEED_A_NAME: [&str; 14] = [
    "Button",
    "CheckBox",
    "ComboBox",
    "Dialog",
    "ListBox",
    "ListBoxOption",
    "MenuItem",
    "MenuItemCheckBox",
    "RadioButton",
    "SearchInput",
    "SpinButton",
    "Switch",
    "Tab",
    "TextInput",
];

impl Shelf {
    fn read_aloud(&mut self) -> Vec<Value> {
        self.cx.simulate_accessibility_activation();
        self.cx.run_until_parked();
        let json = self.cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        let tree: Value = serde_json::from_str(&json.unwrap()).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .cloned()
            .collect()
    }

    fn nameless(&mut self) -> Vec<String> {
        let nodes = self.read_aloud();
        assert!(nodes.len() > 3, "{nodes:?}");
        let is_nameless = |node: &&Value| {
            let role = node["aria"]["role"].as_str().unwrap_or_default();
            let actions = node["aria"]["on_action"].as_array();
            let is_clicked =
                actions.is_some_and(|actions| actions.iter().any(|action| action == "Click"));
            let name = node["aria"]["label"].as_str().unwrap_or_default();
            (is_clicked || ROLES_THAT_NEED_A_NAME.contains(&role)) && name.trim().is_empty()
        };
        let nameless = nodes.iter().filter(is_nameless);
        nameless.map(Value::to_string).collect()
    }
}

#[gpui::test]
fn every_control_has_a_name_for_screen_readers(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_large_window(&folder, cx);
    let mut wrong = Vec::new();
    let mut look = |shelf: &mut Shelf, place: &str| {
        for node in shelf.nameless() {
            wrong.push(format!("{place}: {node}"));
        }
    };
    look(&mut shelf, "text");
    shelf.command("view.sidebar.toggle");
    shelf.command("view.outline.toggle");
    look(&mut shelf, "side panels");
    shelf.command("view.minimap.toggle");
    look(&mut shelf, "minimap");
    shelf.command("view.links.toggle");
    look(&mut shelf, "links");
    shelf.command("view.links.toggle");
    shelf.command("view.pageSetup.toggle");
    look(&mut shelf, "page settings");
    shelf.strike("ctrl-a");
    look(&mut shelf, "text settings");
    shelf.strike("ctrl-end");
    shelf.command("editor.table.insert");
    assert!(shelf.has("settings"));
    look(&mut shelf, "table settings");
    shelf.strike("ctrl-end");
    shelf.command("app.extensions.review");
    shelf.command("app.extensions.revisions");
    shelf.command("editor.callout.tip");
    assert_eq!(shelf.tab(), "Box");
    look(&mut shelf, "box settings");
    shelf.command("editor.revision.list");
    look(&mut shelf, "list of revisions");
    shelf.command("editor.comment.list");
    look(&mut shelf, "list of comments");
    for command in [
        "editor.find",
        "editor.replace",
        "palette.commands",
        "workspace.switchProject",
        "app.preferences",
        "app.about",
        "app.checkForUpdates",
        "editor.styles.edit",
        "workspace.chapterDetails",
        "workspace.exportProject",
        "editor.table.insertSized",
        "workspace.renameChapter",
        "workspace.deleteChapter",
    ] {
        shelf.command(command);
        look(&mut shelf, command);
        shelf.strike("escape");
    }
    for tool in [
        "tool-styles",
        "tool-fonts",
        "tool-sizes",
        "tool-text-colors",
    ] {
        shelf.point_and_click(tool);
        look(&mut shelf, tool);
        shelf.strike("escape");
    }
    shelf.strike("shift-f10");
    look(&mut shelf, "menu of the text");
    shelf.strike("escape");
    shelf.command("app.welcome");
    look(&mut shelf, "welcome screen");
    shelf.strike("escape");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    finish(&mut shelf);
}
