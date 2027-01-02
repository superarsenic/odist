#![allow(clippy::unwrap_used)]

use gpui::{
    Context, Entity, FocusHandle, InteractiveElement, IntoElement, Keystroke, Modifiers,
    ParentElement, Render, Styled, TestAppContext, VisualTestContext, Window, div, px, size,
};
use odist_app::keys::{CommandHost, KeyPlaces, Keyboard, Keys};
use odist_app::start::prepare;
use odist_commands::{Command, Condition, Focus};
use std::sync::Arc;
use std::time::Duration;

struct Notebook {
    focus: FocusHandle,
    key_focus: Focus,
    impossible: Vec<Condition>,
    ran: Vec<&'static str>,
}

impl CommandHost for Notebook {
    fn key_focus(&self, _: &Window, _: &gpui::App) -> Focus {
        self.key_focus
    }

    fn can_run(&self, command: &Command, _: &gpui::App) -> bool {
        !self.impossible.contains(&command.needs)
    }

    fn run_command(&mut self, command: &'static Command, _: &mut Window, _: &mut Context<Self>) {
        self.ran.push(command.id);
    }
}

impl Render for Notebook {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(div().track_focus(&self.focus))
    }
}

struct Desk {
    notebook: Entity<Notebook>,
    _keyboard: Entity<Keyboard<Notebook>>,
    cx: VisualTestContext,
}

impl Desk {
    fn new(cx: &mut TestAppContext) -> Self {
        cx.update(prepare).unwrap();
        let window = cx.open_window(size(px(200.0), px(200.0)), |_, cx| Notebook {
            focus: cx.focus_handle(),
            key_focus: Focus::Document,
            impossible: Vec::new(),
            ran: Vec::new(),
        });
        let notebook = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let keyboard = cx.update(|window, cx| {
            let focus = notebook.read(cx).focus.clone();
            window.focus(&focus, cx);
            Keyboard::listen(&notebook, window, cx)
        });
        Self {
            notebook,
            _keyboard: keyboard,
            cx,
        }
    }

    fn press(&mut self, keys: &str) -> Vec<&'static str> {
        self.cx.simulate_keystrokes(keys);
        self.ran()
    }

    fn press_with_shift(&mut self, keys: &'static str) -> Vec<&'static str> {
        self.cx.simulate_modifiers_change(Modifiers::shift());
        let keystroke = Keystroke::parse(keys).unwrap();
        self.cx.update(|window, cx| {
            window.dispatch_keystroke(keystroke, cx);
        });
        self.cx.simulate_modifiers_change(Modifiers::none());
        self.ran()
    }

    fn ran(&mut self) -> Vec<&'static str> {
        let ran =
            |notebook: &mut Notebook, _: &mut Context<Notebook>| std::mem::take(&mut notebook.ran);
        self.notebook.update(&mut self.cx, ran)
    }

    fn forbid(&mut self, condition: Condition) {
        self.notebook.update(&mut self.cx, |notebook, _| {
            notebook.impossible.push(condition);
        });
    }

    fn assign(&mut self, command: &str, shortcut: &str) {
        let shortcut = shortcut.parse().unwrap();
        self.cx.update(|_, cx| {
            let keys = cx.global_mut::<Keys>();
            Arc::make_mut(&mut keys.keymap).assign(command, vec![shortcut]);
        });
    }
}

#[gpui::test]
fn shortcuts_and_the_keys_of_the_text_run_commands(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    assert_eq!(desk.press("ctrl-b"), ["editor.format.bold"]);
    assert_eq!(desk.press("shift-enter"), ["editor.lineBreak"]);
    assert_eq!(
        desk.press("left ctrl-shift-end backspace"),
        [
            "editor.move.left",
            "editor.select.document.end",
            "editor.delete.backward"
        ]
    );
    assert_eq!(desk.press("a tab"), ["editor.tag.take"]);
    desk.forbid(Condition::OnOfferedTag);
    assert_eq!(desk.press("a tab"), ["editor.table.nextCell"]);
    desk.forbid(Condition::InTable);
    assert_eq!(desk.press("a tab"), ["editor.list.tab"]);
    desk.forbid(Condition::CanTypeInList);
    assert_eq!(desk.press("a tab"), ["editor.tab.type"]);
    desk.forbid(Condition::CanType);
    assert!(desk.press("a tab").is_empty());
}

#[gpui::test]
fn shift_is_found_again_for_the_number_row(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.cx.update(|_, cx| {
        let mapper = cx.keyboard_mapper().clone();
        cx.global_mut::<Keys>().places = KeyPlaces::of(mapper.as_ref(), "Finnish");
    });
    assert_eq!(desk.press_with_shift("ctrl-/"), ["editor.list.number"]);
    assert_eq!(desk.press_with_shift("ctrl-)"), ["editor.list.task"]);
    assert_eq!(desk.press("ctrl-9"), ["workspace.lastChapter"]);
}

#[gpui::test]
fn the_first_possible_command_of_a_shared_shortcut_runs(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    assert_eq!(desk.press("alt-shift-up"), ["editor.table.moveRowUp"]);
    for (impossible, expected) in [
        (vec![Condition::InTable], "editor.paragraph.moveUp"),
        (
            vec![Condition::InTable, Condition::CanMoveParagraph],
            "editor.section.moveUp",
        ),
    ] {
        desk.notebook.update(&mut desk.cx, |notebook, _| {
            notebook.impossible = impossible;
        });
        assert_eq!(desk.press("alt-shift-up"), [expected]);
    }
}

#[gpui::test]
fn dialogs_keep_their_keys_and_panels_have_shortcuts_only(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    for (focus, expected) in [
        (Focus::Dialog, vec![]),
        (Focus::Panel, vec!["editor.format.bold"]),
    ] {
        desk.notebook.update(&mut desk.cx, |notebook, _| {
            notebook.key_focus = focus;
        });
        assert_eq!(desk.press("ctrl-b left"), expected);
    }
}

#[gpui::test]
fn a_begun_shortcut_ends_with_the_next_key_or_when_time_is_up(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    desk.assign("editor.find", "Ctrl+K Ctrl+S");
    assert!(desk.press("ctrl-k").is_empty());
    assert_eq!(desk.press("ctrl-s"), ["editor.find"]);
    assert_eq!(
        desk.press("ctrl-k left"),
        ["editor.link.edit", "editor.move.left"]
    );
    assert!(desk.press("ctrl-k").is_empty());
    desk.cx
        .executor()
        .advance_clock(Duration::from_millis(1100));
    desk.cx.run_until_parked();
    assert_eq!(desk.ran(), ["editor.link.edit"]);
    assert_eq!(desk.press("ctrl-s"), ["document.checkpoint"]);
}

#[gpui::test]
fn each_window_hears_only_its_own_keys(cx: &mut TestAppContext) {
    let mut first = Desk::new(cx);
    let mut second = Desk::new(cx);
    assert_eq!(second.press("ctrl-b"), ["editor.format.bold"]);
    assert!(first.ran().is_empty());
}

#[cfg(windows)]
#[test]
fn windows_tells_the_place_of_every_shifted_digit_whatever_the_layout() {
    let mapper = gpui_platform::current_platform(true).keyboard_mapper();
    let places = KeyPlaces::of(mapper.as_ref(), "no such layout");
    let typed_with_shift = |digit: char| {
        let keystroke = Keystroke {
            modifiers: Modifiers::shift(),
            key: digit.to_string(),
            key_char: None,
        };
        let shifted = mapper.map_key_equivalent(keystroke, true);
        let inner = shifted.inner();
        let typed = inner.key.chars().next();
        typed.filter(|_| !inner.modifiers.shift && inner.key.chars().count() == 1)
    };
    for typed in ('0'..='9').filter_map(typed_with_shift) {
        let place = places.us_key(odist_commands::Key::Char(typed), true);
        assert_eq!(place.and_then(typed_with_shift), Some(typed));
    }
}
