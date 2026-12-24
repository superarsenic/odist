use crate::host::{TestHost, run};
use crate::motions::chapter;
use scribe_core::Node;
use scribe_vim::{Engine, Mode};

fn selected_by(host: &mut TestHost, keys: &str) -> (String, Mode) {
    let mut engine = Engine::default();
    run(host, &mut engine, keys);
    let text = host.document().selected_text(host.selection);
    (text, engine.mode())
}

fn check(cases: &[(&str, &str, &str)]) {
    for (marked, object, expected) in cases {
        let mut host = TestHost::new(marked);
        let (text, _) = selected_by(&mut host, &format!("v{object}"));
        assert_eq!(text, *expected, "{object} in {marked:?}");
    }
}

#[test]
fn quotes() {
    check(&[
        ("say \"he|llo there\" now", "i\"", "hello there"),
        ("say \"he|llo\" now", "a\"", "\"hello\" "),
        ("say \"he|llo\"", "a\"", " \"hello\""),
        ("|say \"hi\" now", "i\"", "hi"),
        ("a 'b|c' d", "i'", "bc"),
        ("run `l|s` now", "i`", "ls"),
        ("a \"b \\\" |c\" d", "i\"", "b \\\" c"),
        ("she said \u{201C}go |now\u{201D} today", "i\"", "go now"),
        ("no qu|otes", "i\"", "o"),
    ]);
}

#[test]
fn brackets() {
    check(&[
        ("f(a, (b|), c)", "i(", "b"),
        ("f(a, (b|), c)", "2i(", "a, (b), c"),
        ("f(a, (b|), c)", "ib", "b"),
        ("call(x|y) now", "a(", "(xy)"),
        ("call(x|y) now", "a)", "(xy)"),
        ("a[1|2]", "i[", "12"),
        ("if {x|y}", "iB", "xy"),
        ("<a|b>", "i<", "ab"),
        ("(|ab)", "i(", "ab"),
        ("no b|rackets", "i(", "r"),
    ]);
}

#[test]
fn words() {
    check(&[
        ("one tw|o three", "iw", "two"),
        ("one tw|o three", "aw", "two "),
        ("one tw|o", "aw", " two"),
        ("one| two three", "aw", " two"),
        ("|one two three", "3iw", "one two"),
        ("|one two three", "2aw", "one two "),
        ("a foo.b|ar c", "iW", "foo.bar"),
        ("a foo.b|ar c", "iw", "bar"),
    ]);
}

#[test]
fn sentences() {
    let text = "First one. Sec|ond here. Third.";
    check(&[
        (text, "is", "Second here."),
        (text, "as", "Second here. "),
        (text, "2is", "Second here. Third."),
        ("One. Tw|o.", "as", " Two."),
        ("One.|  Two. Three", "as", "  Two."),
        ("One.|  Two. Three", "is", "  "),
    ]);
}

#[test]
fn paragraphs_are_taken_whole_however_they_wrap() {
    for (marked, object, expected) in [
        ("one\ntw|o\nthree", "ip", "two"),
        ("one\n|two\n\nthree", "ap", "two\n"),
        ("one\n\n|two", "ap", "\ntwo"),
        ("one\n|\n\ntwo", "ip", "\n"),
        ("|one\ntwo\nthree", "2ip", "one\ntwo"),
        ("one\naaaa bb|bb cccc \ntwo", "ap", "aaaa bbbb cccc "),
    ] {
        let mut host = TestHost::wrapped(marked, 5);
        let (text, mode) = selected_by(&mut host, &format!("v{object}"));
        assert_eq!(text, expected, "{object} in {marked:?}");
        assert_eq!(mode, Mode::VisualLine);
    }
}

#[test]
fn sections_under_a_heading() {
    for (block, object, expected) in [
        (2, "ih", Some((2, 4))),
        (2, "ah", Some((1, 4))),
        (4, "ah", Some((3, 4))),
        (4, "2ah", Some((1, 4))),
        (3, "ih", Some((4, 4))),
        (6, "ah", Some((5, 6))),
        (0, "ah", None),
    ] {
        let mut host = TestHost::of(chapter());
        host.go_to(block, 0);
        let (_, mode) = selected_by(&mut host, &format!("v{object}"));
        let ((first, _), (last, _)) = host.selected();
        let found = (mode == Mode::VisualLine).then_some((first, last));
        assert_eq!(found, expected, "{object} from {block}");
    }
}

#[test]
fn a_heading_without_text_has_nothing_inside() {
    let nodes: Vec<Node> = chapter().into_iter().take(2).collect();
    let mut host = TestHost::of(nodes);
    host.go_to(1, 0);
    assert_eq!(selected_by(&mut host, "vih").1, Mode::Visual);
}
