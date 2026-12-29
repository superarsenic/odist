use crate::host::{TestHost, check, check_ending_in, check_wrapped, run};
use odist_commands::{Hint, Key, KeyPress, Leader, Modifiers, Named, Typed};
use odist_core::{Selection, edit};
use odist_vim::{Direction, ESCAPE, Engine, Mode, control};

fn after(keys: &str) -> TestHost {
    let mut host = TestHost::new("|one two");
    run(&mut host, &mut Engine::default(), keys);
    assert_eq!(host.marked(), "|one two", "{keys}");
    host
}

#[test]
fn the_command_line_runs_ex_commands() {
    assert_eq!(after(":w<CR>").commands, ["document.checkpoint"]);
    let saved_and_closed = ["document.checkpoint", "app.quit"];
    assert_eq!(after(":wq<CR>").commands, saved_and_closed);
    assert_eq!(after(":q<CR>").commands, ["app.quit"]);
    let applied = after(":cmd  editor.style.apply.heading1 <CR>");
    assert_eq!(applied.commands, ["editor.style.apply.heading1"]);
    assert_eq!(
        after(":cmd missing.command<CR>:frobnicate<CR>:2,3w<CR>").messages,
        [
            "Unknown command: missing.command",
            "Not an editor command: frobnicate",
            "Not an editor command: 2,3w"
        ]
    );
    check(&[
        ("|one\ntwo\nthree", ":3<CR>", "one\ntwo\n|three"),
        ("one\ntwo\n|three", ":1<CR>", "|one\ntwo\nthree"),
        ("|one\ntwo\nthree", ":99<CR>", "one\ntwo\n|three"),
        ("|one\ntwo\nthree", ":$<CR>", "one\ntwo\n|three"),
        ("|one\ntwo\nthree", "jVj:<Esc>", "one\ntwo\n|three"),
        ("|one\ntwo\nthree", "jVj:<BS><BS>1<CR>", "|one\ntwo\nthree"),
    ]);
}

#[test]
fn a_range_from_the_selection_goes_to_its_end() {
    check_wrapped(5, &[("|aaaa bbbb cccc ", "Vj:<CR>", "aaaa |bbbb cccc ")]);
}

#[test]
fn e_opens_a_chapter_or_the_list_of_chapters() {
    let host = after(":e  My chapter <CR>:edit two<CR>:e<CR>:e missing<CR>:echo<CR>");
    assert_eq!(host.chapters, ["My chapter", "two", "missing"]);
    assert_eq!(host.commands, ["palette.navigate"]);
    assert_eq!(
        host.messages,
        ["No chapter named missing", "Not an editor command: echo"]
    );
}

#[test]
fn set_turns_options_on_and_off_and_shows_them() {
    let mut host = TestHost::new("|one");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, ":set nonu ic<CR>");
    assert!(!host.options["number"] && host.options["ignorecase"]);
    run(&mut host, &mut engine, ":set number!<CR>:se invic<CR>");
    assert!(host.options["number"] && !host.options["ignorecase"]);
    assert!(host.messages.is_empty());
    let keys = ":set ic?<CR>:set<CR>:set nowrap<CR>:set rnu<CR>";
    run(&mut host, &mut engine, keys);
    assert_eq!(
        host.messages,
        [
            "noignorecase",
            "number  noignorecase  displaylines",
            "Unknown option: nowrap",
            "Unknown option: rnu"
        ]
    );
}

#[test]
fn slash_and_question_mark_open_the_find_bar_in_normal_mode() {
    let mut host = TestHost::new("|what? this/that");
    let mut engine = Engine::default();
    assert_eq!(run(&mut host, &mut engine, "?/"), "|what? this/that");
    assert_eq!(host.searches, [Direction::Backward, Direction::Forward]);
    assert_eq!(engine.mode(), Mode::Normal);
    assert_eq!(run(&mut host, &mut engine, "f?"), "what|? this/that");
    assert_eq!(run(&mut host, &mut engine, "f/"), "what? this|/that");
    assert_eq!(host.searches.len(), 2);
}

#[test]
fn noh_clears_the_search_highlight() {
    let host = after(":noh<CR>:nohlsearch<CR>");
    assert_eq!(host.highlights_cleared, 2);
    assert!(host.messages.is_empty());
}

#[test]
fn the_command_line_can_be_edited_and_cancelled() {
    let mut host = TestHost::new("|one\ntwo");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, ":2x");
    assert_eq!(engine.mode(), Mode::CommandLine);
    assert_eq!(engine.command_line(), "2x");
    assert_eq!(run(&mut host, &mut engine, "<BS><CR>"), "one\n|two");
    run(&mut host, &mut engine, ":w<Esc>:<BS>");
    assert_eq!(engine.mode(), Mode::Normal);
    assert!(host.commands.is_empty());
}

#[test]
fn keys_vim_does_not_use_fall_through_to_the_application() {
    let mut host = TestHost::new("|abc");
    let mut engine = Engine::default();
    assert!(!engine.feed(&mut host, control('s')));
    assert!(!engine.feed(&mut host, control('c')));
    assert!(engine.feed(&mut host, 'z'));
    assert!(engine.feed(&mut host, 'Q'));
    assert!(engine.feed(&mut host, 'd'));
    assert_eq!(engine.pending_keys(), ['d']);
    assert!(engine.feed(&mut host, ESCAPE));
    assert!(engine.pending_keys().is_empty());
    assert!(engine.feed(&mut host, 'i'));
    assert!(!engine.feed(&mut host, 'q'));
    assert!(!engine.feed(&mut host, control('s')));
    assert!(engine.feed(&mut host, ESCAPE));
    assert_eq!(engine.mode(), Mode::Normal);
    assert_eq!(host.marked(), "|abc");
}

#[test]
fn typing_starts_and_ends_where_vim_puts_the_cursor() {
    check_ending_in(
        Mode::Insert,
        5,
        &[
            ("a|bc", "a", "ab|c"),
            ("ab|c", "a", "abc|"),
            ("|", "a", "|"),
            ("aaaa b|bbb cccc ", "A", "aaaa bbbb| cccc "),
            ("  a|b", "I", "  |ab"),
        ],
    );
    check(&[("|abc", "i<Esc>", "|abc"), ("a|bc", "a<Esc>", "a|bc")]);
}

#[test]
fn one_command_while_typing() {
    check_ending_in(
        Mode::Insert,
        1000,
        &[
            ("|one two", "i<C-o>w", "one |two"),
            ("|one two", "A<C-o>0", "|one two"),
            ("|one two", "i<C-o>$", "one two|"),
            ("|one two", "A<C-o>h", "one tw|o"),
            ("|one", "i<C-o><Esc>", "|one"),
            ("|one two", "i<C-o>vl<Esc>", "o|ne two"),
        ],
    );
}

#[test]
fn undo_and_redo_are_the_hosts() {
    let mut host = TestHost::new("|abc");
    let mut engine = Engine::default();
    for text in ["1", "2", "3"] {
        let caret = Selection::at(host.at(0, 0));
        host.edit(&mut engine, |document| {
            edit::insert_text(document, caret, text)
        });
    }
    assert_eq!(run(&mut host, &mut engine, "2u"), "|1abc");
    assert_eq!(run(&mut host, &mut engine, "9u"), "|abc");
    assert_eq!(run(&mut host, &mut engine, "2<C-r>"), "2|1abc");
}

#[test]
fn the_window_prefix_and_a_key_work_on_the_splits() {
    for (keys, command) in [
        ("<C-w>v", "view.split.right"),
        ("<C-w>s", "view.split.down"),
        ("<C-w>l", "view.split.focusRight"),
        ("<C-w><C-w>", "view.split.next"),
        ("<C-w>q", "view.split.close"),
        ("<C-w>>", "view.split.wider"),
        ("<C-w><lt>", "view.split.narrower"),
        ("<C-w>+", "view.split.taller"),
        ("<C-w>-", "view.split.shorter"),
        (":vsplit<CR>", "view.split.right"),
    ] {
        assert_eq!(after(keys).commands, [command], "{keys}");
    }
    assert!(after("<C-w>x<C-w><Esc>").commands.is_empty());
    let mut host = TestHost::new("|one");
    host.is_split = true;
    run(&mut host, &mut Engine::default(), ":q<CR>");
    assert_eq!(host.commands, ["view.split.close"]);
}

#[test]
fn the_leader_key_runs_bound_commands_and_can_be_cancelled() {
    let mut host = TestHost::new("|hello");
    let mut engine = Engine::default();
    assert_eq!(run(&mut host, &mut engine, " "), "h|ello");
    let mut leader = Leader::default();
    leader.key = Some(' ');
    leader.bind("pn", "workspace.newPage");
    leader.bind("f", "palette.files");
    leader.name_group("p", "pages");
    engine.set_leader(leader.clone());

    run(&mut host, &mut engine, " ");
    assert!(engine.is_in_leader_sequence());
    let top = engine.hints(&host);
    assert_eq!(keys_of(&top), ["f", "p"]);
    assert_eq!(top[0].command.as_deref(), Some("palette.files"));
    assert!(top[1].group);
    assert_eq!(top[1].label, "pages");
    run(&mut host, &mut engine, "p");
    let inside = engine.hints(&host);
    assert_eq!(inside.len(), 1);
    assert_eq!(inside[0].command.as_deref(), Some("workspace.newPage"));
    run(&mut host, &mut engine, "n");
    assert_eq!(host.commands, ["workspace.newPage"]);
    assert!(!engine.is_in_leader_sequence());
    assert!(engine.pending_keys().is_empty());

    assert_eq!(run(&mut host, &mut engine, " x p<Esc>"), "h|ello");
    assert_eq!(host.commands.len(), 1);
    run(&mut host, &mut engine, "v f");
    assert_eq!(engine.mode(), Mode::Visual);
    assert_eq!(host.commands[1], "palette.files");
    leader.bind("f", "");
    engine.set_leader(leader);
    run(&mut host, &mut engine, " f<Esc>");
    assert_eq!(host.commands.len(), 2);
}

#[test]
fn hints_list_what_can_follow_the_pending_keys() {
    let mut host = TestHost::new("|hello");
    let mut engine = Engine::default();
    let mut hints = |keys: &str| {
        run(&mut host, &mut engine, keys);
        engine.hints(&host)
    };
    assert!(hints("").is_empty());
    let after_operator = hints("d");
    assert!(keys_of(&after_operator).contains(&"i"));
    assert!(keys_of(&after_operator).contains(&"d"));
    let objects = hints("i");
    let has = |keys, label, section| {
        objects
            .iter()
            .any(|hint| hint.keys == keys && hint.label == label && hint.section == section)
    };
    assert!(has("\"", "double quotes", "Quotes"));
    assert!(has("(", "parentheses", "Brackets"));
    assert_eq!(
        keys_of(&hints("<Esc><Esc>2g")),
        [
            "g", "j", "k", "h", "l", "e", "0", "$", "x", "v", "u", "U", "~"
        ]
    );
    for (keys, expected) in [
        ("<Esc>gU", "w"),
        ("i", "p"),
        ("<Esc>\"", "+"),
        ("a", "p"),
        ("d", "i"),
        ("<Esc>vi", "p"),
        ("<Esc><Esc><C-w>", "v"),
    ] {
        assert!(keys_of(&hints(keys)).contains(&expected), "{keys}");
    }
}

#[test]
fn reset_goes_back_to_normal_mode() {
    let mut host = TestHost::new("|one two");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "A<C-o>v");
    engine.reset(&mut host);
    assert_eq!(engine.mode(), Mode::Normal);
    assert_eq!(host.marked(), "one tw|o");
}

fn keys_of(hints: &[Hint]) -> Vec<&str> {
    hints.iter().map(|hint| hint.keys.as_str()).collect()
}

#[test]
fn a_substitution_treats_a_displayed_line_as_the_line() {
    check_wrapped(
        6,
        &[
            ("aa aa aa |aa aa aa ", ":s/aa/b/g<CR>", "aa aa |b b aa aa "),
            ("|aa aa aa aa aa aa ", ":%s/aa/b/<CR>", "b aa b |aa b aa "),
            ("|aa aa aa aa aa aa ", "Vj:s/aa/b/g<CR>", "b b b |b aa aa "),
        ],
    );
}

#[test]
fn a_substitution_reuses_the_last_search_and_explains_failures() {
    let mut host = TestHost::new("|a.b axb");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, ":s//x/<CR>");
    assert_eq!(host.messages, ["No previous search"]);
    host.query.pattern = "a.b".to_owned();
    assert_eq!(run(&mut host, &mut engine, ":s//x/g<CR>"), "|x axb");
    assert_eq!(host.messages.last().unwrap(), "1 replaced");
    assert!(host.words.is_empty());
    for (keys, message) in [
        (":s/zebra/y/<CR>", "Not found: zebra"),
        (":s/(/y/<CR>", "Invalid expression"),
        (":s/x/\\3/<CR>", "Unknown group in replacement"),
        (":s/x/\\u&/<CR>", "Not supported in a replacement: \\u"),
        (":s/x/y/c<CR>", "Flag not supported: c"),
        (":'<,'>s/x/y/<CR>", "No selected lines"),
    ] {
        assert_eq!(run(&mut host, &mut engine, keys), "|x axb", "{keys}");
        assert_eq!(host.messages.last().unwrap(), message, "{keys}");
        assert_eq!(engine.mode(), Mode::Normal);
    }
    assert_eq!(host.words.first().unwrap(), "zebra");
}

const RUSSIAN: [(char, char); 6] = [
    ('d', 'в'),
    ('w', 'ц'),
    ('f', 'а'),
    ('i', 'ш'),
    ('r', 'к'),
    ('x', 'ч'),
];

fn russian(us_key: char) -> KeyPress {
    let (_, typed) = RUSSIAN.into_iter().find(|(us, _)| *us == us_key).unwrap();
    KeyPress::new(Modifiers::NONE, Key::Char(us_key))
        .typing(typed)
        .at_us_key(us_key)
}

fn named(key: Named) -> KeyPress {
    KeyPress::new(Modifiers::NONE, Key::Named(key))
}

fn press_all(host: &mut TestHost, engine: &mut Engine, presses: &[KeyPress]) {
    for press in presses {
        assert!(engine.press(host, press), "{press:?}");
    }
}

#[test]
fn normal_mode_understands_a_russian_keyboard_and_typing_stays_russian() {
    let mut host = TestHost::new("|один два");
    let mut engine = Engine::default();
    press_all(&mut host, &mut engine, &[russian('d'), russian('w')]);
    assert_eq!(host.marked(), "|два");
    press_all(&mut host, &mut engine, &[russian('d'), russian('f')]);
    assert!(engine.expects_text());
    press_all(&mut host, &mut engine, &[russian('f')]);
    assert_eq!(host.marked(), "|");
    press_all(&mut host, &mut engine, &[russian('i')]);
    assert_eq!(engine.mode(), Mode::Insert);
    assert!(!engine.press(&mut host, &russian('x')));
    press_all(&mut host, &mut engine, &[named(Named::Escape)]);

    let mut host = TestHost::new("|один");
    press_all(&mut host, &mut engine, &[russian('r'), russian('w')]);
    assert_eq!(host.marked(), "|цдин");
}

#[test]
fn leader_sequences_work_on_a_russian_keyboard() {
    let mut host = TestHost::new("|один");
    let mut engine = Engine::default();
    let mut leader = Leader::default();
    leader.key = Some(' ');
    leader.bind("fw", "editor.find");
    engine.set_leader(leader);
    let space = named(Named::Space).typing(' ');
    press_all(&mut host, &mut engine, &[space, russian('f'), russian('w')]);
    assert_eq!(host.commands, ["editor.find"]);
}

#[test]
fn a_register_named_like_a_command_does_not_wait_for_text() {
    let mut host = TestHost::new("|раз два");
    let mut engine = Engine::default();
    let quote = KeyPress::new(Modifiers::SHIFT, Key::Char('"')).typing('"');
    let keys = [quote, russian('r'), russian('d'), russian('w')];
    press_all(&mut host, &mut engine, &keys);
    assert_eq!(host.marked(), "|два");
}

#[test]
fn dead_keys_are_commands_but_start_a_letter_while_typing() {
    let circumflex = KeyPress {
        typed: Typed::Dead('^'),
        ..KeyPress::new(Modifiers::SHIFT, Key::Char('^'))
    };
    let mut host = TestHost::new("one t|wo");
    let mut engine = Engine::default();
    assert!(engine.press(&mut host, &circumflex));
    assert_eq!(host.marked(), "|one two");
    engine.feed(&mut host, ':');
    assert!(!engine.press(&mut host, &circumflex));
    assert_eq!(engine.command_line(), "");
}

#[test]
fn keys_with_alt_graph_type_and_those_with_ctrl_and_alt_do_not() {
    let both = Modifiers {
        alt: true,
        ..Modifiers::CONTROL
    };
    let plain = KeyPress::new(both, Key::Char('4')).typing('$');
    let mut host = TestHost::new("|one two");
    let mut engine = Engine::default();
    assert!(!engine.press(&mut host, &plain));
    let alt_graph = KeyPress {
        is_alt_graph: true,
        ..plain
    };
    assert!(engine.press(&mut host, &alt_graph));
    assert_eq!(host.marked(), "one tw|o");
}

#[test]
fn control_keys_escape_enter_and_backspace_reach_vim() {
    let mut host = TestHost::new("|one");
    let mut engine = Engine::default();
    engine.feed(&mut host, 'i');
    let bracket = KeyPress::new(Modifiers::CONTROL, Key::Char('['));
    assert!(engine.press(&mut host, &bracket));
    assert_eq!(engine.mode(), Mode::Normal);
    engine.feed_all(&mut host, &['v', 'l']);
    let shifted_escape = KeyPress::new(Modifiers::SHIFT, Key::Named(Named::Escape));
    assert!(engine.press(&mut host, &shifted_escape));
    assert_eq!(engine.mode(), Mode::Normal);
    engine.feed(&mut host, ':');
    for key in ['w', 'x'] {
        let press = KeyPress::new(Modifiers::NONE, Key::Char(key)).typing(key);
        assert!(engine.press(&mut host, &press));
    }
    assert!(engine.press(&mut host, &named(Named::Backspace)));
    let shifted_enter = KeyPress::new(Modifiers::SHIFT, Key::Named(Named::Enter));
    assert!(!engine.press(&mut host, &shifted_enter));
    assert!(engine.press(&mut host, &named(Named::Enter)));
    assert_eq!(host.commands, ["document.checkpoint"]);
    let digit = KeyPress::new(Modifiers::CONTROL, Key::Char('1'));
    assert!(!engine.press(&mut host, &digit));
    let russian_v = KeyPress::new(Modifiers::CONTROL, Key::Char('м')).at_us_key('v');
    assert!(engine.press(&mut host, &russian_v));
    assert!(engine.mode().is_visual());
}
