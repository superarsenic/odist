use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{EntityInputHandler, TestAppContext, px, size};
use odist_app::editor::{Aids, EditorView, InputMode};
use odist_app::platform::{MemoryClipboard, clipboard, use_clipboard};
use odist_core::edit::table_from_tabs;
use odist_core::{Look, Position, Selection};
use odist_store::DocumentStore;
use odist_text::synthetic_novel;
use odist_workspace::Switch;
use std::time::Duration;

const SWITCH: &str = "ctrl-alt-shift-v";
const HINTS: &str = "key-hints";
const PATIENCE: Duration = Duration::from_millis(300);
const TOLERANCE: f32 = 1.0;

impl Shelf {
    pub fn feed(&mut self, keys: &str) {
        for key in keys.chars() {
            match key {
                '\u{1b}' => self.strike("escape"),
                '\n' => self.strike("enter"),
                ' ' => self.strike("space"),
                _ => {
                    self.cx.simulate_input(&key.to_string());
                    self.cx.run_until_parked();
                }
            }
        }
    }

    pub fn view<R>(
        &mut self,
        act: impl FnOnce(&mut EditorView, &mut gpui::Window, &mut gpui::Context<EditorView>) -> R,
    ) -> R {
        let answer = self.cx.update(|window, cx| {
            let chapter = self.project.read(cx).current().unwrap().clone();
            let view = chapter.read(cx).view().clone();
            view.update(cx, |view, cx| act(view, window, cx))
        });
        self.cx.run_until_parked();
        answer
    }

    pub fn insert(&mut self, text: &str) {
        self.view(|view, window, cx| view.replace_text_in_range(None, text, window, cx));
    }

    fn input_mode(&mut self) -> InputMode {
        self.view(|view, _, _| view.input_mode())
    }

    fn takes_text(&mut self) -> bool {
        self.view(|view, window, cx| view.accepts_text_input(window, cx))
    }

    pub fn selection(&mut self) -> Selection {
        self.view(|view, _, _| view.page().selection())
    }

    pub fn caret(&mut self) -> (usize, u32) {
        let caret = self.selection().caret;
        let block = self.view(|view, _, _| view.page().document().block_index(caret.node));
        (block.unwrap(), caret.offset.0)
    }

    pub fn block(&mut self, index: usize) -> String {
        self.view(|view, _, _| {
            let document = view.page().document();
            let node = document.block_at(index).unwrap();
            node.text().unwrap().as_str().to_owned()
        })
    }

    fn block_count(&mut self) -> usize {
        self.view(|view, _, _| view.page().document().block_count())
    }

    pub fn top_and_left_of(&mut self, position: Position) -> (f64, f32) {
        self.view(|view, _, cx| {
            view.step(cx, |page| {
                let top = page.layout().top();
                let caret = page.layout_mut().caret_rectangle(position).unwrap();
                (top + f64::from(caret.y), caret.x)
            })
        })
    }

    fn caret_top(&mut self) -> f64 {
        let caret = self.selection().caret;
        self.top_and_left_of(caret).0
    }

    pub fn scrolled(&mut self) -> f64 {
        self.view(|view, _, _| view.page().layout().top())
    }

    fn view_height(&mut self) -> f64 {
        self.view(|view, _, _| view.page().layout().view_height())
    }

    fn line(&mut self) -> (usize, usize) {
        let caret = self.selection().caret;
        let line = self.view(|view, _, cx| view.step(cx, |page| page.layout_mut().line_of(caret)));
        let (start, end) = line.unwrap();
        (start.offset.0 as usize, end.offset.0 as usize)
    }

    fn copied(&mut self) -> Option<String> {
        self.cx.update(|_, cx| clipboard(cx)?.read(cx).text)
    }

    fn copy_elsewhere(&mut self, text: &str) {
        self.cx.update(|_, cx| {
            use_clipboard(MemoryClipboard::holding(None, Some(text)), cx);
        });
    }

    fn is_set(&mut self, switch: Switch) -> bool {
        self.cx.read(|cx| {
            let settings = self.project.read(cx).settings();
            settings.unwrap().is_on(switch)
        })
    }
}

pub fn in_vim(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.strike(SWITCH);
    shelf.feed("dd");
    shelf
}

#[gpui::test]
fn vim_is_off_at_first_and_keys_type(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(!shelf.is_set(Switch::Vim));
    assert_eq!(shelf.input_mode(), InputMode::Typing);
    assert!(!shelf.has("NORMAL"));
    shelf.feed("dd");
    assert_eq!(shelf.block(0), "ddtext");
    finish(&mut shelf);
}

#[gpui::test]
fn keys_are_commands_until_insert_mode_types(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    assert_eq!(shelf.block(0), "");
    assert!(shelf.has("NORMAL"));
    assert_eq!(shelf.input_mode(), InputMode::Commands);
    assert!(!shelf.takes_text());
    shelf.insert("nothing");
    assert_eq!(shelf.block(0), "");
    shelf.feed("i");
    assert!(shelf.has("INSERT") && !shelf.has("NORMAL"));
    assert_eq!(shelf.input_mode(), InputMode::Typing);
    assert!(shelf.takes_text());
    shelf.feed("one\ntwo\u{1b}");
    assert_eq!((shelf.block_count(), shelf.block(1)), (2, "two".to_owned()));
    assert_eq!(shelf.caret(), (1, 2));
    shelf.feed("kdd");
    assert_eq!((shelf.block_count(), shelf.block(0)), (1, "two".to_owned()));
    shelf.feed("u");
    assert_eq!(shelf.block_count(), 2);
    shelf.strike("ctrl-r");
    assert_eq!(shelf.block_count(), 1);
    finish(&mut shelf);
}

#[gpui::test]
fn keys_that_change_text_do_nothing_in_normal_mode(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione two\u{1b}0");
    let caret = shelf.caret();
    for keys in [
        "delete",
        "tab",
        "shift-tab",
        "shift-enter",
        "ctrl-backspace",
        "ctrl-delete",
    ] {
        shelf.strike(keys);
        assert_eq!(shelf.written().trim_end(), "one two", "{keys}");
        assert_eq!(shelf.caret(), caret, "{keys}");
    }
    finish(&mut shelf);
}

#[gpui::test]
fn text_objects_and_repeating_work_through_keys(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("isay \"hello there\" and (more) ");
    shelf.insert("été");
    shelf.feed("\u{1b}0fhci\"bye\u{1b}");
    assert_eq!(shelf.block(0), "say \"bye\" and (more) été");
    shelf.feed("f(ldi($b~~");
    assert_eq!(shelf.block(0), "say \"bye\" and () ÉTé");
    shelf.feed("0daw.");
    assert_eq!(shelf.block(0), "bye\" and () ÉTé");
    shelf.feed("u");
    assert_eq!(shelf.block(0), "\"bye\" and () ÉTé");
    finish(&mut shelf);
}

#[gpui::test]
fn whole_characters_are_deleted(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("i");
    shelf.insert("👩\u{200d}👩\u{200d}👧\u{200d}👦e\u{301}x");
    shelf.feed("\u{1b}0x");
    assert_eq!(shelf.block(0), "e\u{301}x");
    shelf.feed("x");
    assert_eq!(shelf.block(0), "x");
    finish(&mut shelf);
}

#[gpui::test]
fn ordinary_shortcuts_keep_working(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("iTitle\u{1b}");
    shelf.strike("alt-1");
    let style = shelf.view(|view, _, _| view.page().document().block_at(0).unwrap().style);
    assert_eq!(style, odist_core::StyleRef::Heading(1));
    shelf.strike("ctrl-s");
    shelf.wait_until_saved();
    assert_eq!(shelf.block(0), "Title");
    finish(&mut shelf);
}

#[gpui::test]
fn the_command_line_is_shown_and_saves(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ihello\u{1b}:w");
    assert!(shelf.has(":w"));
    assert_eq!(shelf.input_mode(), InputMode::CommandLine);
    shelf.feed("\n");
    shelf.wait_until_saved();
    shelf.feed(":nope\n");
    assert!(shelf.has("Not an editor command: nope"));
    shelf.feed("l");
    assert!(!shelf.has("Not an editor command: nope"));
    assert!(shelf.has("NORMAL"));
    shelf.feed("2d");
    assert!(shelf.has("2d"));
    shelf.feed("\u{1b}");
    assert!(!shelf.has("2d"));
    finish(&mut shelf);
}

#[gpui::test]
fn vim_is_switched_by_a_shortcut_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(SWITCH);
    assert!(shelf.is_set(Switch::Vim));
    shelf.feed("x");
    assert_eq!(shelf.block(0), "ext");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert!(again.has("NORMAL"));
    again.strike(SWITCH);
    assert!(!again.is_set(Switch::Vim) && !again.has("NORMAL"));
    assert!(again.takes_text());
    again.feed("x");
    assert_eq!(again.block(0), "xext");
    finish(&mut again);
}

#[gpui::test]
fn lines_are_steps_and_the_column_is_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("i");
    shelf.insert(&synthetic_novel(200, 3).join("\n"));
    shelf.feed("\u{1b}gg05l");
    let start = shelf.selection().caret;
    let (top, left) = shelf.top_and_left_of(start);
    shelf.feed("j");
    let down = shelf.selection().caret;
    assert!(shelf.caret_top() > top);
    shelf.feed("jk");
    assert_eq!(shelf.selection().caret, down);
    shelf.feed("k");
    let back = shelf.selection().caret;
    assert!((shelf.top_and_left_of(back).1 - left).abs() < TOLERANCE);
    finish(&mut shelf);
}

#[gpui::test]
fn steps_never_stick_in_wrapped_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("i");
    let closing = "closing words ".repeat(60);
    shelf.insert(&format!(
        "{}\n{closing}",
        synthetic_novel(3000, 3).join("\n")
    ));
    shelf.feed("\u{1b}ggG");
    let (block, offset) = shelf.caret();
    assert_eq!(block + 1, shelf.block_count());
    assert!(offset > 0);
    for column in ["", "30l", "200l"] {
        shelf.feed("gg0");
        shelf.feed(column);
        let mut top = shelf.caret_top();
        for _ in 0..60 {
            shelf.feed("j");
            let next = shelf.caret_top();
            assert!(next > top, "{column}");
            top = next;
        }
        let scrolled = shelf.scrolled();
        let quarter = shelf.view_height() / 4.0;
        shelf.strike("ctrl-d");
        assert!(shelf.caret_top() - top > quarter);
        assert!(shelf.scrolled() > scrolled);
        top = shelf.caret_top();
        shelf.strike("ctrl-u");
        assert!(top - shelf.caret_top() > quarter);
        top = shelf.caret_top();
        for _ in 0..40 {
            shelf.feed("k");
            let next = shelf.caret_top();
            assert!(next < top, "{column}");
            top = next;
        }
    }
    let look = shelf.view(|view, _, _| view.page().look());
    assert!(!look.contains(Look::UNDERLINE));
    finish(&mut shelf);
}

#[gpui::test]
fn a_shown_line_or_a_paragraph_is_removed_exactly(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("i");
    shelf.insert(&format!("{}\nnext", "alpha beta gamma delta ".repeat(60)));
    shelf.feed("\u{1b}ggjj");
    let (start, end) = shelf.line();
    assert!(start > 0);
    let original = shelf.block(0);
    let mut expected = original.clone();
    expected.replace_range(start..end, "");
    shelf.feed("dd");
    assert_eq!(shelf.block(0), expected);
    shelf.feed("u");
    assert_eq!(shelf.block(0), original);
    shelf.feed("ggjjVd");
    assert_eq!(shelf.block(0), expected);
    shelf.feed("dap");
    assert_eq!(shelf.block_count(), 1);
    finish(&mut shelf);
}

#[gpui::test]
fn replace_mode_types_over_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("iabcdef\u{1b}0R");
    assert!(shelf.has("REPLACE"));
    assert_eq!(shelf.input_mode(), InputMode::TypingOver);
    assert!(shelf.takes_text());
    shelf.feed("XY");
    assert_eq!(shelf.block(0), "XYcdef");
    shelf.view(|view, window, cx| {
        view.replace_and_mark_text_in_range(None, "e", None, window, cx);
    });
    shelf.insert("e\u{301}");
    assert_eq!(shelf.block(0), "XYe\u{301}def");
    shelf.strike("backspace");
    assert_eq!(shelf.block(0), "XYcdef");
    shelf.strike("backspace");
    shelf.strike("backspace");
    assert_eq!(shelf.block(0), "abcdef");
    shelf.insert("- ");
    assert_eq!(shelf.block(0), "- cdef");
    shelf.feed("\u{1b}u");
    assert_eq!(shelf.block(0), "abcdef");
    finish(&mut shelf);
}

#[gpui::test]
fn marks_follow_text_and_belong_to_their_chapter(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "other");
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione two\u{1b}ma");
    let (_, marked) = shelf.caret();
    shelf.feed("0iXX\n\u{1b}gg`a");
    assert_eq!(shelf.caret(), (1, marked));
    shelf.open("Two");
    shelf.feed("`a");
    assert!(shelf.has("Mark not set"));
    finish(&mut shelf);
}

#[gpui::test]
fn jumps_are_stepped_through_and_a_selection_can_be_italic(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione\ntwo\nthree\u{1b}ggG");
    shelf.strike("ctrl-o");
    assert_eq!(shelf.caret().0, 0);
    shelf.strike("ctrl-i");
    assert_eq!(shelf.caret().0, 2);
    let look = |shelf: &mut Shelf| shelf.view(|view, _, _| view.page().look());
    assert!(!look(&mut shelf).contains(Look::ITALIC));
    shelf.feed("V");
    shelf.strike("ctrl-i");
    assert!(look(&mut shelf).contains(Look::ITALIC));
    finish(&mut shelf);
}

#[gpui::test]
fn the_edges_of_the_screen_are_reached_without_scrolling(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.act(|project, _, cx| project.change_page_setup(|setup| setup.pageless = true, cx));
    shelf.feed("i");
    shelf.insert(&synthetic_novel(3000, 3).join("\n"));
    shelf.feed("\u{1b}gg");
    shelf.strike("ctrl-d ctrl-d ctrl-d");
    let scrolled = shelf.scrolled();
    assert!(scrolled > 0.0);
    let mut tops = Vec::new();
    for key in ["H", "M", "L"] {
        shelf.feed(key);
        assert!((shelf.scrolled() - scrolled).abs() < f64::EPSILON, "{key}");
        tops.push(shelf.caret_top() - scrolled);
    }
    let height = shelf.view_height();
    assert!(tops[0] >= 0.0 && tops[0] < height / 4.0);
    assert!(tops[1] > tops[0] && tops[1] < tops[2]);
    assert!(
        tops[2] > height * 0.75 && tops[2] < height,
        "{tops:?} {height}"
    );
    finish(&mut shelf);
}

#[gpui::test]
fn the_clipboard_register_exchanges_text_with_other_programs(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf
        .cx
        .update(|_, cx| use_clipboard(MemoryClipboard::default(), cx));
    shelf.feed("ione two\u{1b}0\"+yiw");
    assert_eq!(shelf.copied().as_deref(), Some("one"));
    shelf.copy_elsewhere("first\r\nsecond\r\n");
    shelf.feed("$\"+p");
    assert_eq!(shelf.block_count(), 2);
    assert_eq!(shelf.block(0), "one twofirst");
    assert_eq!(shelf.block(1), "second");
    shelf.feed("u");
    assert_eq!(shelf.block(0), "one two");
    finish(&mut shelf);
}

#[gpui::test]
fn one_command_can_be_run_while_typing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione two");
    shelf.strike("ctrl-o");
    assert_eq!(shelf.input_mode(), InputMode::Commands);
    shelf.feed("0");
    assert_eq!(shelf.input_mode(), InputMode::Typing);
    shelf.feed("X");
    assert_eq!(shelf.block(0), "Xone two");
    shelf.strike("end ctrl-w");
    assert_eq!(shelf.block(0), "Xone ");
    assert_eq!(shelf.title().as_deref(), Some("One"));
    finish(&mut shelf);
}

#[gpui::test]
fn chapters_and_options_are_reached_by_name(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "other");
    let mut shelf = in_vim(&folder, cx);
    shelf.wait_for("both chapters are listed", |shelf| {
        shelf
            .cx
            .read(|cx| shelf.project.read(cx).chapters().len() == 2)
    });
    shelf.feed(":e nowhere\n");
    assert!(shelf.has("No chapter named nowhere"));
    shelf.feed(":set nonu\n");
    assert!(!shelf.is_set(Switch::LineNumbers));
    shelf.feed(":set rnu\n");
    assert!(shelf.is_set(Switch::RelativeLineNumbers) && shelf.is_set(Switch::LineNumbers));
    let counts = |shelf: &mut Shelf| shelf.worn::<Aids>().counts_from_caret;
    assert!(counts(&mut shelf));
    shelf.feed(":set noic nodl\n");
    assert!(!shelf.is_set(Switch::VimDisplayLines));
    shelf.feed(":set dl?\n");
    assert!(shelf.has("nodisplaylines"));
    shelf.feed(":e TWO\n");
    shelf.wait_for_title(Some("Two"));
    assert!(shelf.has("NORMAL"));
    shelf.feed("x");
    assert_eq!(shelf.block(0), "ther");
    shelf.strike(SWITCH);
    assert!(!counts(&mut shelf));
    finish(&mut shelf);
}

#[gpui::test]
fn words_are_searched_and_repeated(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("n");
    assert!(shelf.has("No previous search"));
    shelf.feed("ione two one twos one\u{1b}0*");
    assert_eq!(shelf.caret(), (0, 8));
    shelf.feed("n");
    assert_eq!(shelf.caret(), (0, 17));
    shelf.feed("N");
    assert_eq!(shelf.caret(), (0, 8));
    shelf.feed("n#");
    assert_eq!(shelf.caret(), (0, 8));
    shelf.feed(":%s/one/1/g\n");
    assert_eq!(shelf.block(0), "1 two 1 twos 1");
    shelf.feed("u");
    assert_eq!(shelf.block(0), "one two one twos one");
    finish(&mut shelf);
}

#[gpui::test]
fn a_caret_put_elsewhere_ends_visual_mode(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione two three\u{1b}0vl");
    assert!(shelf.has("VISUAL"));
    let start = shelf.selection().anchor;
    shelf.view(|view, window, cx| {
        view.with_page(window, cx, |page| {
            page.put_caret(Position::new(start.node, 4), false);
        });
    });
    assert!(shelf.has("NORMAL"));
    shelf.feed("x");
    assert_eq!(shelf.block(0), "one wo three");
    finish(&mut shelf);
}

#[gpui::test]
fn keys_move_through_a_table_and_choose_whole_cells(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let cells = table_from_tabs("ab\tcd\tef\nx\ty\tz").unwrap();
    let store = DocumentStore::create(&folder.chapter("One"), &cells, &[]).unwrap();
    store.close().unwrap();
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf
        .cx
        .update(|_, cx| use_clipboard(MemoryClipboard::default(), cx));
    shelf.open_book(&folder);
    shelf.strike(SWITCH);
    shelf.feed("gg0ll");
    assert_eq!(shelf.caret(), (1, 0));
    shelf.feed("h");
    assert_eq!(shelf.caret(), (0, 1));
    shelf.feed("j");
    assert_eq!(shelf.caret().0, 3);
    shelf.feed("k0gl");
    assert_eq!(shelf.caret().0, 1);
    shelf.feed("gh");
    assert_eq!(shelf.caret().0, 0);
    shelf.strike("ctrl-v");
    assert!(shelf.has("CELLS"));
    assert_eq!(shelf.input_mode(), InputMode::Cells);
    shelf.strike("ctrl-c");
    assert_eq!(shelf.copied().as_deref(), Some("ab"));
    shelf.feed("v");
    assert!(shelf.has("VISUAL"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_leader_key_runs_commands(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("iword\u{1b}viw f");
    assert!(shelf.has("Space f"));
    shelf.feed("b");
    let look = shelf.view(|view, _, _| view.page().look());
    assert!(look.contains(Look::BOLD));
    assert_eq!(shelf.block(0), "word");
    shelf.feed("\u{1b} vl");
    assert!(!shelf.is_set(Switch::LineNumbers));
    shelf.feed(" vv");
    assert!(!shelf.is_set(Switch::Vim) && !shelf.has("NORMAL"));
    assert!(shelf.takes_text());
    finish(&mut shelf);
}

#[gpui::test]
fn the_place_before_a_heading_chosen_in_the_list_is_remembered(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("iOne\ntwo\nthree\u{1b}gg");
    shelf.strike("alt-1");
    shelf.feed("G");
    shelf.strike("ctrl-shift-o");
    shelf.strike("enter");
    assert_eq!(shelf.caret().0, 0);
    shelf.strike("ctrl-o");
    assert_eq!(shelf.caret().0, 2);
    finish(&mut shelf);
}

#[gpui::test]
fn shortcuts_with_shift_are_not_taken_for_keys_of_vim(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("iword\u{1b}u");
    let attributes = |shelf: &mut Shelf| {
        shelf.view(|view, _, _| {
            let block = view.page().document().block_at(0).unwrap();
            block.attributes.clone()
        })
    };
    let before = attributes(&mut shelf);
    shelf.strike("ctrl-shift-r");
    assert_eq!(shelf.block(0), "");
    assert_ne!(attributes(&mut shelf), before);
    finish(&mut shelf);
}

fn hints_come(shelf: &mut Shelf) -> bool {
    shelf.cx.executor().advance_clock(PATIENCE);
    shelf.has(HINTS)
}

#[gpui::test]
fn hints_list_what_can_follow_after_a_moment(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    shelf.feed("ihello\u{1b} ");
    assert!(!shelf.has(HINTS));
    assert!(hints_come(&mut shelf));
    assert!(shelf.has("hint-+chapter") && shelf.has("hint-Go to chapter…"));
    assert!(shelf.has("hints-Groups") && shelf.has("hints-Navigation"));
    shelf.feed("c");
    assert!(shelf.has("hint-New chapter") && !shelf.has("hint-+chapter"));
    shelf.feed("\u{1b}");
    assert!(!shelf.has(HINTS));
    shelf.feed("d");
    assert!(!shelf.has(HINTS));
    assert!(hints_come(&mut shelf));
    assert!(shelf.has("hint-whole line") && shelf.has("hints-Lines"));
    shelf.feed("i");
    assert!(shelf.has("hint-double quotes") && shelf.has("hints-Brackets"));
    shelf.feed("w");
    assert!(!shelf.has(HINTS));
    assert_eq!(shelf.block(0), "");
    shelf.feed("udw");
    assert!(!hints_come(&mut shelf));
    finish(&mut shelf);
}

#[gpui::test]
fn hints_can_be_turned_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.command("view.whichKey.toggle");
    assert!(!shelf.is_set(Switch::VimKeyHints));
    shelf.feed(" ");
    assert!(!hints_come(&mut shelf));
    shelf.feed("\u{1b}");
    shelf.command("view.whichKey.toggle");
    shelf.feed(" ");
    assert!(hints_come(&mut shelf));
    shelf.strike(SWITCH);
    assert!(!shelf.has(HINTS));
    finish(&mut shelf);
}

#[gpui::test]
fn hints_are_small_and_centred_at_the_bottom(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    for (width, height) in [(1400.0, 900.0), (640.0, 760.0)] {
        shelf.cx.simulate_resize(size(px(width), px(height)));
        shelf.feed(" ");
        assert!(hints_come(&mut shelf));
        let area = shelf.area(HINTS).unwrap();
        let tools = shelf
            .area("tool-editorOptions")
            .map_or(px(0.0), |area| area.bottom());
        let status = shelf.area("NORMAL").unwrap().top();
        assert!((area.center().x - px(width / 2.0)).abs() <= px(1.0));
        assert!(area.size.width <= px(width - 32.0));
        assert!(area.top() >= tools && area.bottom() < status);
        assert!(status - area.bottom() <= px(24.0));
        shelf.feed("\u{1b}");
    }
    finish(&mut shelf);
}

fn with_a_table_below_text(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_vim(folder, cx);
    shelf
        .cx
        .update(|_, cx| use_clipboard(MemoryClipboard::default(), cx));
    shelf.feed("iBefore\u{1b} tn");
    for word in ["ab", "cd", "ef"] {
        shelf.feed(&format!("i{word}\u{1b}"));
        shelf.strike("tab");
    }
    shelf
}

fn size_of_table(shelf: &mut Shelf) -> (usize, usize) {
    shelf.view(|view, _, _| {
        let document = view.page().document();
        let cell = document.block_at(1).unwrap().id;
        let table = document.table_at(cell).unwrap();
        (table.row_count(), table.column_count())
    })
}

#[gpui::test]
fn rows_and_columns_are_copied_moved_and_deleted_by_keys(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_table_below_text(&folder, cx);
    assert_eq!(size_of_table(&mut shelf), (3, 3));
    shelf.feed("gg0j0ll");
    assert_eq!(shelf.caret(), (2, 0));
    shelf.feed("h");
    assert_eq!(shelf.caret(), (1, 1));
    shelf.feed("j");
    assert_eq!(shelf.caret().0, 4);
    shelf.feed("kyaC]|p");
    assert_eq!(size_of_table(&mut shelf), (3, 4));
    assert_eq!(shelf.block(3), "ab");
    shelf.feed("daC");
    assert_eq!(size_of_table(&mut shelf), (3, 3));
    shelf.feed("Vj");
    let selection = shelf.selection();
    let cells = shelf.view(|view, _, _| view.page().document().selected_cells(selection).len());
    assert_eq!(cells, 6);
    shelf.feed("d");
    assert_eq!(size_of_table(&mut shelf), (1, 3));
    shelf.feed(" tid");
    assert_eq!(size_of_table(&mut shelf), (2, 3));
    finish(&mut shelf);
}

#[gpui::test]
fn commands_take_the_cells_selected_in_vim(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_table_below_text(&folder, cx);
    shelf.feed("gg0j0");
    shelf.strike("ctrl-v");
    shelf.strike("ctrl-c");
    let html = shelf
        .cx
        .update(|_, cx| clipboard(cx).unwrap().read(cx).html);
    assert!(html.unwrap().contains("<table"));
    shelf.feed("v");
    assert!(shelf.has("VISUAL"));
    assert_eq!(shelf.input_mode(), InputMode::Commands);
    shelf.strike("ctrl-v");
    shelf.feed("l");
    shelf.select_blocks(0, 0);
    assert!(shelf.has("NORMAL"));
    shelf.feed("gg0j0");
    shelf.strike("ctrl-v");
    shelf.feed("l tcm");
    assert!(shelf.has("NORMAL"));
    let merged = shelf.view(|view, _, _| {
        let document = view.page().document();
        let cell = document.block_at(1).unwrap().id;
        let table = document.table_at(cell).unwrap();
        table.cells().iter().map(|cell| cell.column_span).max()
    });
    assert_eq!(merged, Some(2));
    finish(&mut shelf);
}

#[gpui::test]
fn hints_for_tables_come_in_small_groups(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_a_table_below_text(&folder, cx);
    let height = 900.0;
    shelf.cx.simulate_resize(size(px(1400.0), px(height)));
    let half = px(height / 2.0);
    shelf.feed("gg0j0 t");
    assert!(hints_come(&mut shelf));
    assert!(shelf.has("hints-Groups"));
    assert!(shelf.area(HINTS).unwrap().size.height < half);
    shelf.feed("i");
    assert!(shelf.has(HINTS));
    assert!(shelf.area(HINTS).unwrap().size.height < half);
    shelf.feed("b");
    assert_eq!(size_of_table(&mut shelf), (4, 3));
    finish(&mut shelf);
}

#[gpui::test]
fn copied_text_lights_up_for_a_moment(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("ione two\u{1b}0yw");
    let copied = shelf.view(|view, _, _| view.copied()).unwrap();
    assert_eq!((copied.anchor.offset.0, copied.caret.offset.0), (0, 4));
    shelf.cx.executor().advance_clock(PATIENCE);
    assert_eq!(shelf.view(|view, _, _| view.copied()), None);
    shelf.feed("yyp");
    assert_eq!(shelf.view(|view, _, _| view.copied()), None);
    assert_eq!(shelf.block(1), "one two");
    finish(&mut shelf);
}

#[gpui::test]
fn a_macro_repeats_keys_searches_and_shortcuts_in_one_step(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.insert("one cat, two cat, red cat");
    shelf.strike(SWITCH);
    shelf.feed("0qa");
    assert!(shelf.has("Recording @a"));
    shelf.feed("/cat\nve");
    shelf.strike("ctrl-b");
    shelf.feed("\u{1b}");
    shelf.strike("left");
    shelf.feed("q");
    assert!(!shelf.has("Recording @a"));
    let bold = |shelf: &mut Shelf| {
        shelf.view(|view, _, _| {
            let document = view.page().document();
            let text = document.first_block().unwrap().text().unwrap().clone();
            let runs = text
                .runs()
                .iter()
                .filter(|run| run.marks.look.contains(Look::BOLD));
            runs.count()
        })
    };
    assert_eq!(bold(&mut shelf), 1);
    shelf.feed("2@a");
    assert_eq!(bold(&mut shelf), 3);
    shelf.feed("u");
    assert_eq!(bold(&mut shelf), 1);
    finish(&mut shelf);
}

#[gpui::test]
fn a_macro_types_into_several_paragraphs(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.insert("one\ntwo\nthree");
    shelf.strike(SWITCH);
    shelf.feed("ggqqA, and more\u{1b}jq9@q");
    let text = "one, and more\ntwo, and more\nthreetext, and more";
    assert_eq!(shelf.text(), text);
    shelf.feed("u");
    assert_eq!(shelf.text(), "one, and more\ntwo\nthreetext");
    finish(&mut shelf);
}

fn write_mappings(folder: &TestFolder, shelf: &mut Shelf, text: &str) {
    std::fs::write(folder.0.join("data").join("vimrc.txt"), text).unwrap();
    shelf.cx.executor().advance_clock(Duration::from_secs(1));
    shelf.cx.run_until_parked();
}

#[gpui::test]
fn own_mappings_are_read_from_their_file_and_again_after_a_change(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let started = "imap jj <Esc>\nnmap <leader>zz A.<Esc>";
    write_mappings(&folder, &mut shelf, started);
    shelf.insert("one ");
    shelf.strike(SWITCH);
    shelf.feed("Aajjj");
    assert_eq!(shelf.text(), "one texta");
    write_mappings(
        &folder,
        &mut shelf,
        "let mapleader = \",\"\nnmap <leader>zz A!<Esc>",
    );
    shelf.feed(",zz");
    assert!(shelf.text().ends_with('!'));
    write_mappings(&folder, &mut shelf, "nmap <F5> x");
    assert!(shelf.has("problem-text"));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn a_key_that_may_begin_a_mapping_is_typed_after_a_moment(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    write_mappings(&folder, &mut shelf, "imap jk <Esc>");
    shelf.strike(SWITCH);
    shelf.feed("ggIj");
    assert_eq!(shelf.text(), "text");
    assert!(shelf.has("j"));
    shelf.cx.executor().advance_clock(Duration::from_secs(1));
    shelf.cx.run_until_parked();
    assert_eq!(shelf.text(), "jtext");
    shelf.feed("just");
    assert_eq!(shelf.text(), "jjusttext");
    finish(&mut shelf);
}

#[gpui::test]
fn the_file_of_mappings_is_made_from_the_menu_command(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(SWITCH);
    shelf.strike("space");
    shelf.feed("vM");
    let file = folder.0.join("data").join("vimrc.txt");
    shelf.wait_for("the file is made", |_| file.exists());
    let (mappings, mistakes) =
        odist_vim::Mappings::read(&std::fs::read_to_string(file).unwrap(), None);
    assert_eq!(
        (mappings, mistakes.len()),
        (odist_vim::Mappings::default(), 0)
    );
    finish(&mut shelf);
}

#[gpui::test]
fn a_style_becomes_an_operator_that_waits_for_its_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    write_mappings(&folder, &mut shelf, "noremap gb <Op>editor.format.bold<CR>");
    shelf.insert("one two ");
    shelf.strike(SWITCH);
    shelf.feed("0gb");
    assert!(shelf.has("Bold"));
    shelf.feed("iww.");
    let look = |shelf: &mut Shelf, at: u32| {
        shelf.view(|view, _, _| {
            let text = view
                .page()
                .document()
                .first_block()
                .unwrap()
                .text()
                .unwrap()
                .clone();
            text.marks_at(odist_core::CharOffset(at))
                .unwrap()
                .look
                .contains(Look::BOLD)
        })
    };
    assert!(look(&mut shelf, 0) && look(&mut shelf, 5));
    assert!(!look(&mut shelf, 3) && !look(&mut shelf, 8));
    shelf.feed("u");
    assert!(look(&mut shelf, 0) && !look(&mut shelf, 5));
    finish(&mut shelf);
}

#[gpui::test]
fn unknown_words_are_found_corrected_and_learned(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.choose_language_named("English (United States)");
    shelf.strike("ctrl-a");
    shelf.insert("teh letter\nis wierd and blorple");
    shelf.strike(SWITCH);
    shelf.feed("gg0");
    assert_eq!(shelf.unknown_words(), ["teh", "wierd", "blorple"]);
    let place = |shelf: &mut Shelf| {
        let caret = shelf.selection().caret;
        shelf.on_page(|page| {
            let blocks = page.document().blocks();
            let block = blocks.map(|block| block.id).position(|id| id == caret.node);
            (block.unwrap(), caret.offset.0)
        })
    };
    for (keys, to) in [
        ("]s", (1, 3)),
        ("]s", (1, 13)),
        ("]s", (0, 0)),
        ("2]s", (1, 13)),
        ("[s", (1, 3)),
        ("[s", (0, 0)),
        ("[s", (1, 13)),
        ("l[s", (1, 13)),
        ("4[s", (1, 3)),
        ("7]s", (1, 13)),
    ] {
        shelf.feed(keys);
        assert_eq!(place(&mut shelf), to, "{keys}");
    }
    shelf.feed("lzg");
    assert_eq!(shelf.unknown_words(), ["teh", "wierd"]);
    shelf.feed("gg0z=");
    shelf.strike("enter");
    assert_eq!(shelf.written(), "the letter\nis wierd and blorple");
    assert_eq!(shelf.unknown_words(), ["wierd"]);
    shelf.feed("]sz=");
    shelf.strike("escape");
    shelf.feed("x");
    let kept = shelf.written();
    assert_eq!(kept, "the letter\nis ierd and blorple");
    finish(&mut shelf);
}

#[gpui::test]
fn the_line_of_the_cursor_goes_to_the_top_the_middle_and_the_bottom(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("i");
    shelf.insert(&["line"; 200].join("\n"));
    shelf.feed("\u{1b}gg100j");

    for keys in ["zt", "zz", "zb"] {
        shelf.feed(keys);
        assert_eq!(shelf.caret().0, 100);
        let caret = shelf.selection().caret;

        let shown = shelf.on_page(|page| page.lines_in_reach());
        assert!(shown.iter().any(|line| line.node == caret.node), "{keys}");
    }
    let tops = ["zt", "zz", "zb"].map(|keys| {
        shelf.feed(keys);
        shelf.on_page(|page| page.layout().top())
    });
    assert!(
        tops[0] > tops[1] + 100.0 && tops[1] > tops[2] + 100.0,
        "{tops:?}"
    );
    finish(&mut shelf);
}

#[gpui::test]
fn gx_opens_the_link_at_the_cursor(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "other");
    let mut shelf = in_vim(&folder, cx);
    shelf.feed("gx");
    assert!(shelf.has("No link here"));
    shelf.feed("ihere\u{1b}0ve");
    shelf.strike("ctrl-k");
    shelf.cx.simulate_input("two");
    shelf.strike("enter");
    shelf.feed("\u{1b}0lgx");
    shelf.wait_for_title(Some("Two"));
    shelf.strike("ctrl-o");
    shelf.wait_for_title(Some("One"));
    finish(&mut shelf);
}
