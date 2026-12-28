use crate::host::{TestHost, check, run};
use odist_vim::{Engine, Host, Mode};

fn after(marked: &str, keys: &str) -> (TestHost, Engine) {
    let mut host = TestHost::new(marked);
    let mut engine = Engine::default();
    run(&mut host, &mut engine, keys);
    (host, engine)
}

#[test]
fn a_macro_is_recorded_and_played() {
    check(&[
        ("|one\ntwo", "qaA!<Esc>jq@a", "one!\ntwo|!"),
        ("|a b c d e", "qqdwq2@q", "|d e"),
        ("|a b c d e", "qqdwq@q@@", "|d e"),
        ("|a b c d e f", "qqdwq@q2@@", "|e f"),
        ("|one two", "qacwx y<Esc>wq@a", "x y x |y"),
        ("|ab\ncd\nef", "qaxjqqAxq2@a", "b\n\n|"),
        ("|word", "qaRab<Esc>q@a", "aa|bd"),
    ]);
}

#[test]
fn a_macro_ends_when_a_command_fails() {
    check(&[
        ("|a\nb\nc", "qaA.<Esc>jq9@a", "a.\nb.\nc|."),
        ("|a,b,c", "qaf,r;q9@a", "a;b|;c"),
        ("|a\nb\nc\nd", "qaqqaA.<Esc>j@aq@a", "a.\nb.\nc.\nd|."),
        ("|one", "qa:nonsense<CR>xq@a", "|ne"),
    ]);
}

#[test]
fn a_macro_is_undone_and_redone_in_one_step() {
    check(&[
        ("|a b c d e", "qqdwq3@qu", "|b c d e"),
        ("|a b c d e", "qqdwq3@quu", "|a b c d e"),
        ("|a b c d e", "qqdwq3@qu<C-r>", "|e"),
        ("|a b c", "qqxiX <Esc>uq", "| b c"),
    ]);
}

#[test]
fn macros_are_text_in_registers() {
    let (host, mut engine) = after("|one two", "qacwx<Esc>wq\"ap");
    assert_eq!(host.marked(), "x tcwx<Esc>|wwo");
    let mut host = TestHost::new("|dwx\nlong line");
    let result = run(&mut host, &mut engine, "\"bY\"_ddx@b");
    assert_eq!(result, "|ine");
    let mut host = TestHost::new("|abcdef");
    run(&mut host, &mut engine, "qcxqqCxq@c");
    assert_eq!(host.marked(), "|ef");
}

#[test]
fn the_status_names_the_macro_that_is_recorded() {
    let (_, mut engine) = after("|one", "qa");
    assert_eq!(engine.recorded_macro(), Some('a'));
    let mut host = TestHost::new("|one");
    run(&mut host, &mut engine, "vq");
    assert_eq!(engine.recorded_macro(), None);
    assert_eq!(engine.mode(), Mode::Visual);
}

#[test]
fn searches_and_commands_of_the_window_are_part_of_a_macro() {
    let mut host = TestHost::new("|a # b # c");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "qa/");
    engine.note_search(Some("#"));
    host.selection.anchor = host.at(0, 2);
    host.selection.caret = host.at(0, 2);
    run(&mut host, &mut engine, "r+");
    engine.note_command("editor.format.bold");
    run(&mut host, &mut engine, "q@a");
    assert_eq!(host.marked(), "a + b |+ c");
    assert_eq!(host.commands, ["editor.format.bold"]);
    assert_eq!(host.last_search().pattern, "#");
    run(&mut host, &mut engine, "\"ap");
    assert!(host.marked().contains("/#<CR>r+<Cmd>editor.format.bold<CR"));
}

#[test]
fn a_cancelled_search_is_repeated_as_one() {
    let mut host = TestHost::new("|abc");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "qa/");
    engine.note_search(None);
    run(&mut host, &mut engine, "xq@a");
    assert_eq!(host.marked(), "|c");
}

#[test]
fn a_macro_that_never_ends_is_stopped() {
    let typed = "hi".repeat(200);
    let (host, engine) = after("|abc", &format!("qaqqai{typed}<Esc>@aq@a"));
    assert!(host.messages.iter().any(|told| told.contains("Stopped")));
    assert!(engine.is_idle());
    let (host, engine) = after("|abc", "qaqqa~h@a~qhh@a");
    assert!(host.messages.len() <= 2);
    assert!(engine.is_idle());
}

#[test]
fn missing_macros_are_explained() {
    let (host, _) = after("|abc", "@z@@");
    assert_eq!(
        host.messages,
        ["Nothing in register z", "No macro was played before"]
    );
}
