use crate::desk::{Desk, after_a_paragraph};
use gpui::{Bounds, Modifiers, MouseButton, Pixels, TestAppContext};
use scribe_app::editor::{EditorCommand, InputMode};
use scribe_commands::Condition;
use scribe_core::{ListItem, ListKind, StyleRef};

const WRAPPING: &str = "some words that are repeated until they wrap some words that are \
    repeated until they wrap some words that are repeated until they wrap some words that are \
    repeated until they wrap";
const LEAST_QUOTE_INDENT: f32 = 10.0;

impl Desk {
    fn type_keys(&mut self, text: &str) {
        for letter in text.chars() {
            self.write(&letter.to_string());
        }
    }

    fn list(&mut self, paragraph: usize) -> Option<ListItem> {
        self.node(paragraph).list()
    }

    fn words(&mut self, paragraph: usize) -> String {
        self.node(paragraph).text().unwrap().as_str().to_owned()
    }

    fn paragraph_count(&mut self) -> usize {
        self.page(|page| page.document().blocks().count())
    }

    fn marker(&mut self, paragraph: usize) -> Option<Bounds<Pixels>> {
        let node = self.node(paragraph).id;
        self.cx.update(|_, cx| {
            self.view.update(cx, |view, cx| {
                let area = view.step(cx, |page| page.layout_mut().marker_area(node));
                area.map(|area| view.in_window(area))
            })
        })
    }

    fn click_marker(&mut self, paragraph: usize, button: MouseButton) {
        let place = self.marker(paragraph).unwrap().center();
        self.cx
            .simulate_mouse_down(place, button, Modifiers::none());
        self.cx.simulate_mouse_up(place, button, Modifiers::none());
    }

    fn is_list_on(&mut self, id: &str) -> bool {
        let Some(EditorCommand::List(command)) = EditorCommand::called(id) else {
            panic!("{id} is not a list command");
        };
        self.page(|page| page.is_on_in_list(command))
    }

    fn allows(&mut self, condition: Condition) -> bool {
        self.page(|page| page.meets(condition))
    }
}

fn bullet(level: u8) -> Option<ListItem> {
    Some(ListItem::new(ListKind::Bullet, level))
}

#[gpui::test]
fn a_list_is_typed_continued_nested_and_left_with_the_keyboard(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.type_keys("- one");
    assert_eq!(desk.words(0), "one");
    assert_eq!(desk.list(0), bullet(0));
    let outer = desk.bounds(0..0).left();
    desk.press("enter tab");
    desk.type_keys("two");
    assert_eq!(desk.list(1), bullet(1));
    assert!(desk.bounds(4..4).left() > outer);
    desk.press("enter shift-tab");
    assert_eq!(desk.list(2), bullet(0));
    desk.press("enter");
    assert_eq!(desk.list(2), None);
    assert_eq!(desk.paragraph_count(), 3);
}

#[gpui::test]
fn undo_after_typing_a_marker_brings_the_typed_characters_back(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.type_keys("1. ");
    assert_eq!(desk.list(0), Some(ListItem::new(ListKind::Number, 0)));
    assert_eq!(desk.words(0), "");
    desk.press("ctrl-z");
    assert_eq!(desk.words(0), "1. ");
    assert_eq!(desk.list(0), None);
}

#[gpui::test]
fn a_marker_starts_a_list_only_when_a_space_is_typed(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.write("- pasted by a program");
    assert_eq!(desk.list(0), None);
    assert_eq!(desk.words(0), "- pasted by a program");
}

#[gpui::test]
fn markers_stand_beside_the_first_line_and_the_text_wraps_inside_its_indent(
    cx: &mut TestAppContext,
) {
    let mut desk = Desk::new(&[WRAPPING], cx);
    let plain = desk.bounds(0..0).left();
    assert_eq!(desk.marker(0), None);
    for command in [
        "editor.list.bullet",
        "editor.list.number",
        "editor.list.task",
    ] {
        desk.run(command);
        let marker = desk.marker(0).unwrap();
        let first = desk.bounds(0..0);
        assert!(first.left() > plain, "{command}");
        assert!(marker.left() >= plain && marker.right() < first.left());
        assert!(marker.center().y > first.top() && marker.center().y < first.bottom());
        desk.put_caret(0, 0);
        desk.press("down home");
        let (_, second) = desk.caret();
        assert!(second > 0);
        let second = second as usize;
        assert_eq!(desk.bounds(second..second).left(), first.left());
    }
}

#[gpui::test]
fn clicking_a_checkbox_ticks_the_task_and_leaves_the_caret_alone(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["other", "task"], cx);
    desk.put_caret(1, 0);
    desk.run("editor.list.task");
    desk.put_caret(0, 2);
    desk.click_marker(1, MouseButton::Left);
    assert!(desk.list(1).unwrap().checked);
    assert_eq!(desk.caret(), (0, 2));
    desk.click_marker(1, MouseButton::Left);
    assert!(!desk.list(1).unwrap().checked);
    desk.press("ctrl-z");
    assert!(desk.list(1).unwrap().checked);
    assert_eq!(desk.caret(), (0, 2));
}

#[gpui::test]
fn only_the_left_button_ticks_and_only_tasks_can_be_ticked(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["item"], cx);
    desk.run("editor.list.task");
    desk.click_marker(0, MouseButton::Right);
    assert!(!desk.list(0).unwrap().checked);
    desk.run("editor.list.bullet");
    let before = desk.list(0);
    desk.click_marker(0, MouseButton::Left);
    assert_eq!(desk.list(0), before);
}

#[gpui::test]
fn the_shortcuts_switch_lists_on_and_off(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    desk.select((0, 0), (1, 3));
    let kinds = [
        ("ctrl-shift-7", "editor.list.number", ListKind::Number),
        ("ctrl-shift-8", "editor.list.bullet", ListKind::Bullet),
        ("ctrl-shift-9", "editor.list.task", ListKind::Task),
    ];
    for (keys, command, kind) in kinds {
        desk.press(keys);
        assert_eq!(desk.list(0).unwrap().kind, kind, "{keys}");
        assert_eq!(desk.list(1).unwrap().kind, kind, "{keys}");
        assert!(desk.is_list_on(command));
    }
    desk.press("alt-enter");
    assert!(desk.list(0).unwrap().checked && desk.list(1).unwrap().checked);
    desk.press("ctrl-shift-9");
    assert_eq!((desk.list(0), desk.list(1)), (None, None));
    assert!(!desk.is_list_on("editor.list.task"));
}

#[gpui::test]
fn commands_run_only_where_they_change_something(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    let conditions = [
        Condition::OnTask,
        Condition::OnNumberedItem,
        Condition::CanIndentListItem,
        Condition::CanOutdentListItem,
        Condition::CanTypeInList,
    ];
    for condition in conditions {
        assert!(!desk.allows(condition), "{condition:?}");
    }
    desk.run("editor.list.number");
    assert!(desk.allows(Condition::OnNumberedItem));
    assert!(!desk.allows(Condition::OnTask));
    assert!(desk.allows(Condition::CanIndentListItem));
    assert!(!desk.allows(Condition::CanOutdentListItem));
    desk.run("editor.list.indent");
    assert!(desk.allows(Condition::CanOutdentListItem));
    desk.run("editor.list.outdent");
    assert_eq!(desk.list(0).unwrap().level, 0);
}

#[gpui::test]
fn numbering_starts_again_and_continues(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    desk.select((0, 0), (1, 3));
    desk.run("editor.list.number");
    desk.put_caret(1, 0);
    desk.run("editor.list.restart");
    assert_eq!(desk.list(1).unwrap().start, Some(1));
    desk.run("editor.list.continue");
    assert_eq!(desk.list(1).unwrap().start, None);
}

#[gpui::test]
fn tab_in_a_table_changes_the_cell_and_not_the_level(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(after_a_paragraph("a\tb"), cx);
    desk.put_caret(1, 0);
    desk.run("editor.list.bullet");
    desk.press("tab");
    assert_eq!(desk.caret(), (2, 1));
    assert_eq!(desk.list(1), bullet(0));
}

#[gpui::test]
fn tab_changes_no_level_while_vim_takes_no_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    desk.run("editor.list.bullet");
    let view = desk.view.clone();
    desk.cx
        .update(|_, cx| view.update(cx, |view, cx| view.set_input_mode(InputMode::Commands, cx)));
    desk.press("tab");
    assert_eq!(desk.list(0), bullet(0));
}

#[gpui::test]
fn a_quote_is_typed_set_in_continued_and_left(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    let plain = desk.bounds(0..0).left();
    desk.type_keys("> said");
    assert_eq!(desk.words(0), "said");
    assert_eq!(desk.styles(), [StyleRef::Quote]);
    let set_in = f32::from(desk.bounds(0..0).left() - plain);
    assert!(set_in > LEAST_QUOTE_INDENT);
    desk.press("enter");
    assert_eq!(desk.styles(), [StyleRef::Quote, StyleRef::Quote]);
    desk.press("enter");
    assert_eq!(desk.styles(), [StyleRef::Quote, StyleRef::Body]);
    desk.run("editor.style.apply.quote");
    assert_eq!(desk.styles(), [StyleRef::Quote, StyleRef::Quote]);
    desk.run("editor.style.apply.quote");
    assert_eq!(desk.styles(), [StyleRef::Quote, StyleRef::Body]);
}
