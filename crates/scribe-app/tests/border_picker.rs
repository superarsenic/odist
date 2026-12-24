#![allow(clippy::unwrap_used)]

use gpui::{
    AppContext, Entity, Modifiers, TestAppContext, VisualTestContext, WindowHandle, px, size,
};
use gpui_component::Root;
use sample_table::{SampleTable, SampleTarget};
use scribe_app::borders::{
    BorderLine, BorderPicker, COLOR_COMMANDS, EDGE_COMMANDS, Edges, LineKind, Rgb, bind_keys,
};
use scribe_app::commands::Run;
use scribe_app::theme::{PALETTES, Theme};
use serde_json::Value;
use std::rc::Rc;

#[path = "../examples/shared/sample_table.rs"]
mod sample_table;

const THIN: BorderLine = BorderLine {
    kind: LineKind::Solid,
    width: 0.5,
    color: None,
};
const RED: Option<Rgb> = Some(Rgb(0xc00000));

struct Desk {
    table: Entity<SampleTable>,
    picker: Entity<BorderPicker>,
    window: VisualTestContext,
}

impl Desk {
    fn new(line: BorderLine, cx: &mut TestAppContext) -> Self {
        cx.update(|cx| {
            gpui_component::init(cx);
            Theme::new(&PALETTES[0], true).apply(cx);
            bind_keys(cx);
        });
        let table = cx.new(|_| SampleTable::new(2, 2, line));
        let target = Rc::new(SampleTarget(table.clone()));
        let mut shown = None;
        let window: WindowHandle<Root> =
            cx.open_window(size(px(320.0), px(400.0)), |window, cx| {
                let picker = cx.new(|cx| BorderPicker::new(target, window, cx));
                picker.update(cx, |picker, cx| picker.focus(window, cx));
                window.activate_window();
                shown = Some(picker.clone());
                Root::new(picker, window, cx)
            });
        let mut window = VisualTestContext::from_window(window.into(), cx);
        window.simulate_accessibility_activation();
        let mut desk = Self {
            table,
            picker: shown.unwrap(),
            window,
        };
        desk.draw();
        desk
    }

    fn draw(&mut self) {
        self.window.run_until_parked();
        self.window.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.window.simulate_keystrokes(key);
            self.draw();
        }
    }

    fn write(&mut self, text: &str) {
        self.window.simulate_input(text);
        self.draw();
    }

    fn lines(&self, edges: Edges) -> BorderLine {
        self.window.read(|cx| {
            let lines = self.table.read(cx).lines_at(edges);
            assert!(lines.iter().all(|line| *line == lines[0]), "{lines:?}");
            lines[0]
        })
    }

    fn changes(&self) -> usize {
        self.window.read(|cx| self.table.read(cx).changes)
    }

    fn nodes(&mut self) -> Vec<Value> {
        let tree = self.tree();
        let nodes = tree["nodes"].as_object().unwrap();
        nodes.values().map(|node| node["aria"].clone()).collect()
    }

    fn focused(&mut self) -> Value {
        let tree = self.tree();
        let id = tree["gpui_focus"].as_str().unwrap();
        tree["nodes"][id]["aria"].clone()
    }

    fn tree(&mut self) -> Value {
        self.draw();
        let json = self
            .window
            .update(|window, _| window.debug_a11y_tree_json());
        serde_json::from_str(&json.unwrap()).unwrap()
    }
}

fn named(nodes: &[Value], role: &str, label: &str) -> Value {
    let node = nodes
        .iter()
        .find(|node| node["role"] == role && node["label"] == label);
    node.unwrap_or_else(|| panic!("no {role} named {label}"))
        .clone()
}

#[gpui::test]
fn screen_readers_get_names_states_and_the_focus(cx: &mut TestAppContext) {
    let mut desk = Desk::new(THIN, cx);
    let nodes = desk.nodes();
    for node in &nodes {
        let is_control = node["on_action"].is_array();
        assert!(!is_control || node["label"].is_string(), "{node}");
    }
    for edge in &EDGE_COMMANDS {
        let button = named(&nodes, "Button", edge.label);
        let state = match edge.label {
            "No borders" => serde_json::Value::Null,
            "All borders" => "True".into(),
            _ => "False".into(),
        };
        assert_eq!(button["toggled"], state, "{button}");
        assert_eq!(button["keyboard_shortcut"], edge.key.to_uppercase());
    }
    for (index, color) in COLOR_COMMANDS.iter().enumerate() {
        let swatch = named(&nodes, "RadioButton", color.label);
        let state = if index == 0 { "True" } else { "False" };
        assert_eq!(swatch["toggled"], state, "{swatch}");
    }
    assert_eq!(named(&nodes, "ComboBox", "Line")["value"], "Solid");
    let width = named(&nodes, "SpinButton", "Thickness in points");
    assert_eq!(width["value"], "0.50");
    assert_eq!(desk.focused()["label"], "All borders");
    desk.press("t");
    assert_eq!(desk.focused()["label"], "Top");
    assert_eq!(desk.focused()["toggled"], "True");
    let stops = ["Line", "Thickness in points", "Automatic", "Colour code"];
    for name in stops {
        desk.press("tab");
        assert_eq!(desk.focused()["label"], name);
    }
}

#[gpui::test]
fn different_lines_are_called_mixed(cx: &mut TestAppContext) {
    let mut desk = Desk::new(THIN, cx);
    desk.press("t tab down down enter tab up tab right right right space");
    desk.press("shift-tab shift-tab shift-tab a");
    let nodes = desk.nodes();
    assert_eq!(named(&nodes, "ComboBox", "Line")["value"], "Mixed");
    let width = named(&nodes, "SpinButton", "Thickness in points");
    assert_eq!(width["value"], "");
    assert_eq!(width["placeholder"], "Mixed");
    for color in &COLOR_COMMANDS {
        let swatch = named(&nodes, "RadioButton", color.label);
        assert_eq!(swatch["toggled"], "False", "{swatch}");
    }
}

#[gpui::test]
fn every_edge_is_switched_on_and_off_by_its_key(cx: &mut TestAppContext) {
    let mut desk = Desk::new(BorderLine::NO_LINE, cx);
    let single = [
        ("t", Edges::TOP),
        ("b", Edges::BOTTOM),
        ("l", Edges::LEFT),
        ("r", Edges::RIGHT),
        ("h", Edges::INSIDE_HORIZONTAL),
        ("v", Edges::INSIDE_VERTICAL),
    ];
    for (key, edges) in single {
        desk.press(key);
        assert_eq!(desk.lines(edges).kind, LineKind::Solid, "{key}");
        let others = Edges::ALL.toggled(edges);
        assert_eq!(desk.lines(others), BorderLine::NO_LINE, "{key}");
        desk.press("delete");
        assert_eq!(desk.lines(Edges::ALL), BorderLine::NO_LINE, "{key}");
    }
}

#[gpui::test]
fn arrows_reach_every_edge_and_space_presses_it_once(cx: &mut TestAppContext) {
    let mut desk = Desk::new(BorderLine::NO_LINE, cx);
    for edge in &EDGE_COMMANDS {
        let before = desk.changes();
        desk.press("space");
        assert_eq!(desk.changes(), before + 1, "{}", edge.label);
        if !edge.drawn_edges().is_empty() {
            assert_eq!(desk.lines(edge.drawn_edges()).kind, LineKind::Solid);
        }
        desk.press("n");
        assert_eq!(desk.lines(Edges::ALL), BorderLine::NO_LINE);
        desk.press("home");
        let index = EDGE_COMMANDS
            .iter()
            .position(|other| other.label == edge.label);
        for _ in 0..=index.unwrap() {
            desk.press("right");
        }
    }
}

#[gpui::test]
fn shift_adds_edges_by_key_space_and_mouse(cx: &mut TestAppContext) {
    let mut desk = Desk::new(BorderLine::NO_LINE, cx);
    desk.press("t shift-b");
    desk.press("delete");
    assert_eq!(desk.lines(Edges::ALL), BorderLine::NO_LINE);
    desk.press("n t right shift-space");
    assert_eq!(desk.lines(Edges::TOP | Edges::BOTTOM).kind, LineKind::Solid);
    let bounds = desk
        .window
        .debug_bounds("editor.table.borders.edges.left")
        .unwrap();
    desk.window
        .simulate_click(bounds.center(), Modifiers::shift());
    desk.draw();
    let three = Edges::TOP | Edges::BOTTOM | Edges::LEFT;
    assert_eq!(desk.lines(three).kind, LineKind::Solid);
    desk.press("delete");
    assert_eq!(desk.lines(Edges::ALL), BorderLine::NO_LINE);
}

#[gpui::test]
fn the_whole_picker_works_by_keyboard(cx: &mut TestAppContext) {
    let mut desk = Desk::new(THIN, cx);
    desk.press("t tab down down enter");
    assert_eq!(desk.lines(Edges::TOP).kind, LineKind::Dashed);
    desk.press("tab up");
    assert_eq!(desk.lines(Edges::TOP).width, 0.75);
    desk.press("tab right right right space");
    assert_eq!(desk.lines(Edges::TOP).color, RED);
    desk.press("tab ctrl-a");
    desk.write("#1F5fbf");
    assert_eq!(desk.lines(Edges::TOP).color, RED);
    desk.press("enter");
    assert_eq!(desk.lines(Edges::TOP).color, Some(Rgb(0x1f5fbf)));
    assert_eq!(desk.lines(Edges::ALL.toggled(Edges::TOP)), THIN);
    desk.press("shift-tab shift-tab shift-tab shift-tab delete");
    assert_eq!(desk.lines(Edges::TOP), BorderLine::NO_LINE);
}

#[gpui::test]
fn a_typed_thickness_counts_when_it_is_finished(cx: &mut TestAppContext) {
    let mut desk = Desk::new(THIN, cx);
    desk.press("tab tab ctrl-a");
    desk.write("2,5");
    assert_eq!(desk.lines(Edges::ALL), THIN);
    desk.press("enter");
    assert_eq!(desk.lines(Edges::ALL).width, 2.5);
    let before = desk.changes();
    desk.press("tab");
    assert_eq!(desk.changes(), before);
    desk.press("shift-tab ctrl-a");
    desk.write("40");
    desk.press("tab");
    assert_eq!(desk.lines(Edges::ALL).width, 12.0);
}

#[gpui::test]
fn commands_work_from_every_field_and_only_in_a_table(cx: &mut TestAppContext) {
    let mut desk = Desk::new(THIN, cx);
    desk.press("tab tab");
    desk.window
        .dispatch_action(Run::new("editor.table.borders.line.double"));
    assert_eq!(desk.lines(Edges::ALL).kind, LineKind::Double);
    let before = desk.changes();
    let Desk {
        table,
        picker,
        window,
    } = &mut desk;
    window.update(|window, cx| {
        table.update(cx, |table, _| table.has_caret = false);
        picker.update(cx, |picker, cx| picker.refresh(window, cx));
    });
    desk.window
        .dispatch_action(Run::new("editor.table.borders.line.solid"));
    assert_eq!(desk.changes(), before);
}
