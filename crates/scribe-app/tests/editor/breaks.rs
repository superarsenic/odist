use crate::desk::{Desk, after_a_paragraph};
use gpui::TestAppContext;
use scribe_commands::Condition;
use scribe_core::{Node, ParagraphBreak, Text};

impl Desk {
    fn own_break(&mut self, paragraph: usize) -> Option<ParagraphBreak> {
        self.node(paragraph).own_break()
    }

    fn page_count(&mut self) -> u32 {
        self.page(|page| page.layout().page_count().unwrap().pages)
    }

    fn holds(&mut self, condition: Condition) -> bool {
        self.page(|page| page.meets(condition))
    }
}

fn three_paragraphs() -> Vec<Node> {
    ["one", "two", "three"]
        .map(|text| Node::paragraph(Text::plain(text)))
        .to_vec()
}

#[gpui::test]
fn ctrl_enter_starts_a_new_page_and_undo_takes_it_back(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(three_paragraphs(), cx);
    assert_eq!(desk.page_count(), 1);
    desk.put_caret(2, 0);
    desk.press("ctrl-enter");
    assert_eq!(desk.own_break(2), Some(ParagraphBreak::Page));
    assert_eq!(desk.page_count(), 2);
    assert_eq!(desk.caret(), (2, 0));
    desk.press("ctrl-z");
    assert_eq!(desk.own_break(2), None);
    assert_eq!(desk.page_count(), 1);
    desk.put_caret(1, 1);
    desk.press("ctrl-enter");
    assert_eq!(desk.text(), "one\nt\nwo\nthree");
    assert_eq!(desk.caret(), (2, 0));
    assert_eq!(desk.page_count(), 2);
}

#[gpui::test]
fn each_kind_of_break_has_its_command(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(three_paragraphs(), cx);
    desk.put_caret(1, 0);
    let kinds = [
        ("editor.break.page", ParagraphBreak::Page, 2),
        ("editor.break.section", ParagraphBreak::PageSection, 2),
        ("editor.break.continuous", ParagraphBreak::Section, 1),
    ];
    for (command, kind, pages) in kinds {
        desk.run(command);
        assert_eq!(desk.own_break(1), Some(kind), "{command}");
        assert_eq!(desk.page_count(), pages, "{command}");
        assert!(desk.holds(Condition::HasBreak));
    }
    desk.run("editor.break.remove");
    assert_eq!(desk.own_break(1), None);
    assert!(!desk.holds(Condition::HasBreak));
}

#[gpui::test]
fn backspace_removes_a_break_before_it_joins_paragraphs(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one", "two"], cx);
    desk.put_caret(1, 0);
    desk.press("ctrl-enter backspace");
    assert_eq!(desk.own_break(1), None);
    assert_eq!(desk.text(), "one\ntwo");
    desk.press("backspace");
    assert_eq!(desk.text(), "onetwo");
}

#[gpui::test]
fn a_table_breaks_as_a_whole_unless_it_comes_first(cx: &mut TestAppContext) {
    let mut desk = Desk::on_pages(after_a_paragraph("a\tb"), cx);
    desk.put_caret(2, 1);
    desk.press("ctrl-enter");
    assert_eq!(desk.text(), "before\na\nb");
    assert_eq!(desk.page_count(), 2);
    let mut desk = Desk::of_cells("a\tb", cx);
    desk.put_caret(1, 0);
    assert!(!desk.holds(Condition::CanHoldBreak));
}
