use crate::desk::{Desk, after_a_paragraph};
use gpui::TestAppContext;
use scribe_app::editor::{BoxCommand, EditorCommand};
use scribe_app::keys::CommandHost;
use scribe_commands::{Command, Condition};
use scribe_core::style::BoxStyleRef;
use scribe_core::{StyleSheet, edit};

const STYLES: [(&str, BoxStyleRef); 5] = [
    ("editor.callout.note", BoxStyleRef::Note),
    ("editor.callout.tip", BoxStyleRef::Tip),
    ("editor.callout.warning", BoxStyleRef::Warning),
    ("editor.callout.sidebar", BoxStyleRef::Sidebar),
    ("editor.callout.read-aloud", BoxStyleRef::ReadAloud),
];

impl Desk {
    fn box_style(&mut self) -> Option<BoxStyleRef> {
        self.page(|page| {
            let mut styles = BoxStyleRef::BUILT_IN.into_iter();
            styles.find(|style| page.is_on_in_box(BoxCommand::Toggle(*style)))
        })
    }

    fn is_boxed(&mut self, paragraph: usize) -> bool {
        self.node(paragraph).parent.is_some()
    }

    fn may(&mut self, condition: Condition) -> bool {
        self.page(|page| page.meets(condition))
    }
}

#[gpui::test]
fn each_box_style_has_a_command_that_puts_text_in_and_takes_it_out(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two", "three"], cx);
    desk.select((0, 0), (1, 3));
    for (command, style) in STYLES {
        let known = EditorCommand::called(command);
        assert_eq!(known, Some(EditorCommand::Box(BoxCommand::Toggle(style))));
        desk.run(command);
        assert_eq!(desk.box_style(), Some(style), "{command}");
        assert_eq!(
            [0, 1, 2].map(|index| desk.is_boxed(index)),
            [true, true, false]
        );
    }
    desk.run("editor.callout.read-aloud");
    assert_eq!(desk.box_style(), None);
    assert!(!desk.is_boxed(0));
    assert_eq!(desk.text(), "one\ntwo\nthree");
}

#[gpui::test]
fn the_text_of_a_box_moves_down_below_its_label(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    let before = desk.bounds(0..0);
    desk.run("editor.callout.note");
    let inside = desk.bounds(0..0);
    assert!(inside.top() > before.top() && inside.left() > before.left());
    let callout = desk.node(0).parent.unwrap();
    let label = desk.page(|page| page.layout().box_label_area(callout));
    assert!(label.is_some());
    desk.press("ctrl-z");
    assert_eq!(desk.bounds(0..0), before);
}

#[gpui::test]
fn a_box_is_left_with_enter_and_taken_apart_with_backspace(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    desk.run("editor.callout.tip");
    desk.press("end enter");
    assert!(desk.is_boxed(1));
    desk.press("enter");
    assert!(!desk.is_boxed(1));
    assert_eq!(desk.caret(), (1, 0));
    desk.put_caret(0, 0);
    desk.press("backspace");
    assert!(!desk.is_boxed(0));
    assert_eq!(desk.text(), "one\n");
}

#[gpui::test]
fn paragraphs_are_added_around_a_box_and_it_is_removed(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    assert!(desk.may(Condition::CanHoldBox) && !desk.may(Condition::InBox));
    desk.run("editor.callout.note");
    assert!(desk.may(Condition::InBox));
    desk.run("editor.callout.paragraphBefore");
    assert_eq!(desk.caret(), (0, 0));
    assert!(!desk.may(Condition::InBox));
    desk.put_caret(1, 2);
    desk.run("editor.callout.paragraphAfter");
    assert_eq!(desk.caret(), (2, 0));
    assert_eq!(desk.text(), "\none\n");
    desk.put_caret(1, 2);
    desk.run("editor.callout.remove");
    assert!(!desk.is_boxed(1));
    assert_eq!(desk.caret(), (1, 2));
}

#[gpui::test]
fn a_cell_holds_a_box(cx: &mut TestAppContext) {
    let mut desk = Desk::of_nodes(after_a_paragraph("a\tb"), cx);
    desk.put_caret(1, 0);
    desk.run("editor.callout.sidebar");
    assert_eq!(desk.box_style(), Some(BoxStyleRef::Sidebar));
    assert!(desk.may(Condition::InTable));
    let cell_of_box = desk.page(|page| {
        let callout = edit::callout_around(page.document(), page.selection()).unwrap();
        callout.parent
    });
    assert!(cell_of_box.is_some());
}

#[gpui::test]
fn a_box_style_that_the_project_deleted_has_no_command(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    let mut sheet = StyleSheet::default();
    assert!(sheet.change(|styles| styles.boxes.remove(BoxStyleRef::Tip)));
    let resolved = sheet.resolved().clone();
    desk.change(|page| page.set_styles(resolved));
    let can_run = |desk: &mut Desk, id| {
        let command = Command::find(id).unwrap();
        desk.cx
            .read(|cx| CommandHost::can_run(desk.view.read(cx), command, cx))
    };
    assert!(can_run(&mut desk, "editor.callout.note"));
    assert!(!can_run(&mut desk, "editor.callout.tip"));
}
