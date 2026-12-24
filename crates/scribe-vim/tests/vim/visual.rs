use crate::host::{TestHost, check, check_ending_in, run};
use scribe_vim::{Engine, Mode, control};

#[test]
fn visual_mode_moves_and_ends() {
    check(&[
        ("|hello", "vl<Esc>", "h|ello"),
        ("|hello", "vlv", "h|ello"),
        ("|hello", "vlhV<Esc>", "|hello"),
    ]);
    check_ending_in(Mode::Visual, 1000, &[("|hello", "vll", "hel|lo")]);
    check_ending_in(Mode::VisualLine, 1000, &[("|hello", "vlV", "hello|")]);
}

#[test]
fn the_selection_is_shown_inclusively() {
    let mut host = TestHost::new("he|llo");
    let mut engine = Engine::default();
    for (keys, selected) in [
        ("vl", ((0, 2), (0, 4))),
        ("hh", ((0, 3), (0, 1))),
        ("o", ((0, 1), (0, 3))),
        ("V", ((0, 0), (0, 5))),
    ] {
        run(&mut host, &mut engine, keys);
        assert_eq!(host.selected(), selected, "{keys}");
    }
}

#[test]
fn every_j_and_k_in_visual_line_mode_changes_the_selection_by_one_displayed_line() {
    let mut host = TestHost::wrapped("|aaaa bbbb cccc \ntwo", 5);
    let mut engine = Engine::default();
    for (keys, end) in [
        ("V", (0, 4)),
        ("j", (0, 9)),
        ("j", (0, 15)),
        ("j", (1, 3)),
        ("kk", (0, 9)),
    ] {
        run(&mut host, &mut engine, keys);
        assert_eq!(host.selected(), ((0, 0), end), "{keys}");
    }
}

#[test]
fn a_backward_selection_of_lines_keeps_its_first_line() {
    let mut host = TestHost::wrapped("aaaa bbbb |cccc ", 5);
    run(&mut host, &mut Engine::default(), "Vk");
    assert_eq!(host.selected(), ((0, 15), (0, 5)));
}

#[test]
fn matches_and_marks_work_in_visual_mode() {
    let mut host = TestHost::new("a |#b #c #d");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "vn");
    assert_eq!(host.selected(), ((0, 2), (0, 6)));
    assert_eq!(run(&mut host, &mut engine, "ma<Esc>0`a"), "a #b |#c #d");
}

#[test]
fn visual_modes_end_when_the_selection_is_changed_from_outside() {
    for keys in ["<C-v>l", "vl", "V"] {
        let mut host = TestHost::new("|one\ntwo");
        let mut engine = Engine::default();
        run(&mut host, &mut engine, keys);
        assert!(engine.mode().is_visual());
        host.go_to(1, 0);
        engine.follow_host_selection(&mut host);
        assert_eq!(engine.mode(), Mode::Normal);
        assert_eq!(host.marked(), "one\n|two");
    }
}

#[test]
fn a_selection_made_outside_becomes_visual_mode() {
    let mut host = TestHost::new("|hello");
    host.selection.caret = host.at(0, 3);
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "l");
    assert_eq!(engine.mode(), Mode::Visual);
    assert_eq!(host.selected(), ((0, 0), (0, 4)));
}

#[test]
fn select_cells_outside_a_table_is_plain_visual_mode() {
    check_ending_in(Mode::Visual, 1000, &[("|one", "<C-v>", "o|ne")]);
}

#[test]
fn newer_jump_stays_with_the_application_outside_normal_mode() {
    let mut host = TestHost::new("|abc");
    let mut engine = Engine::default();
    assert!(engine.feed(&mut host, control('i')));
    engine.feed(&mut host, 'v');
    assert!(!engine.feed(&mut host, control('i')));
    run(&mut host, &mut engine, "<Esc>i");
    assert!(!engine.feed(&mut host, control('i')));
}
