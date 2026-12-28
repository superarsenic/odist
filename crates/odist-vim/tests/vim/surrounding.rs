use crate::formatting::{bold, runs, text_of};
use crate::host::{TestHost, check, run};
use odist_core::{Look, Marks, Node};
use odist_vim::{Engine, Mappings, Mode};
use std::sync::Arc;

fn looks(host: &TestHost, block: usize, look: Look) -> String {
    let text = text_of(host, block);
    let mut characters = text.as_str().chars();
    let mut found = String::new();
    for run in text.runs() {
        let part: String = characters.by_ref().take(run.length as usize).collect();
        if run.marks.look.contains(look) {
            found.push_str(&part);
        } else if !found.ends_with('|') {
            found.push('|');
        }
    }
    found
}

fn mapped(lines: &str) -> Engine {
    let (mappings, mistakes) = Mappings::read(lines, None);
    assert_eq!(mistakes, []);
    let mut engine = Engine::default();
    engine.set_mappings(Arc::new(mappings));
    engine
}

#[test]
fn text_is_surrounded_by_brackets_and_quotes() {
    check(&[
        ("one t|wo three", "ysiw)", "one |(two) three"),
        ("one t|wo three", "ysiw(", "one |( two ) three"),
        ("one t|wo three", "ysiwb", "one |(two) three"),
        ("|one two three", "ys2w]", "|[one two] three"),
        ("one t|wo three", "ys$\"", "one t|\"wo three\""),
        ("  one t|wo ", "yssB", "  |{one two} "),
        ("one t|wo", "ysiwq", "one |\u{201C}two\u{201D}"),
        ("one t|wo three", "viwS>", "one |<two> three"),
        ("|one\ntwo", "VjS)", "|(one\ntwo)"),
        ("|one two", "ysiw)W.", "(one) |(two)"),
    ]);
}

#[test]
fn surroundings_are_removed_and_changed() {
    check(&[
        ("a (b|c) d", "ds)", "a |bc d"),
        ("a ( b|c ) d", "ds(", "a |bc d"),
        ("a ( b|c ) d", "ds)", "a | bc  d"),
        ("a (b (c|d))", "2ds)", "a |b (cd)"),
        ("a \"b|c\" d", "ds\"", "a |bc d"),
        ("a \u{201C}b|c\u{201D}", "ds\"", "a |bc"),
        ("a (b|c) d", "cs)]", "a |[bc] d"),
        ("a \"b|c\" d", "cs\"q", "a |\u{201C}bc\u{201D} d"),
        ("a (b|c) d", "cs){", "a |{ bc } d"),
        ("(|a) (b)", "ds)W.", "a |b"),
        ("a (b|c) d", "cs)]u", "a (b|c) d"),
        ("a |b (c)", "ds)", "a |b (c)"),
        ("a |b", "cs)]", "a |b"),
        ("a (b|c)", "cs)z", "a (b|c)"),
    ]);
}

#[test]
fn bold_and_the_like_are_surroundings_too() {
    let mut host = TestHost::new("one t|wo three");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "ysiw*");
    assert_eq!(looks(&host, 0, Look::BOLD), "|two|");
    run(&mut host, &mut engine, "cs*/");
    assert_eq!(looks(&host, 0, Look::BOLD), "|");
    assert_eq!(looks(&host, 0, Look::ITALIC), "|two|");
    run(&mut host, &mut engine, "u");
    assert_eq!(looks(&host, 0, Look::BOLD), "|two|");
    run(&mut host, &mut engine, "cs*)");
    assert_eq!(host.marked(), "one |(two) three");
    assert_eq!(looks(&host, 0, Look::BOLD), "|");
}

#[test]
fn a_look_is_removed_from_all_text_that_carries_it_without_a_break() {
    let both = Marks {
        look: Look::BOLD.with(Look::ITALIC),
        ..Marks::default()
    };
    let text = runs(&[
        ("a ", bold()),
        ("b", Marks::default()),
        ("cd", bold()),
        ("ef", both),
    ]);
    let mut host = TestHost::of(vec![Node::paragraph(text)]);
    host.go_to(0, 6);
    run(&mut host, &mut Engine::default(), "ds*");
    assert_eq!(looks(&host, 0, Look::BOLD), "a |");
    assert_eq!(looks(&host, 0, Look::ITALIC), "|ef");
}

#[test]
fn a_command_becomes_an_operator_by_a_mapping() {
    let lines = "map s <Op>editor.format.bold<CR>";
    let mut host = TestHost::new("one t|wo three four");
    let mut engine = mapped(lines);
    run(&mut host, &mut engine, "s");
    assert_eq!(engine.operator_command(), Some("editor.format.bold"));
    assert!(!engine.is_idle());
    run(&mut host, &mut engine, "iw");
    assert_eq!(looks(&host, 0, Look::BOLD), "|two|");
    assert_eq!(host.marked(), "one |two three four");
    run(&mut host, &mut engine, "ww.");
    assert_eq!(looks(&host, 0, Look::BOLD), "|two|four");
    run(&mut host, &mut engine, "u0vs");
    assert_eq!(looks(&host, 0, Look::BOLD), "o|two|");
    assert_eq!(engine.mode(), Mode::Normal);
    run(&mut host, &mut engine, "s_");
    assert_eq!(looks(&host, 0, Look::BOLD), "one two three four");
}

#[test]
fn an_operator_whose_command_changes_nothing_keeps_the_text_selected() {
    let mut host = TestHost::new("one t|wo three");
    let mut engine = mapped("nmap s <Op>editor.link.edit<CR>");
    run(&mut host, &mut engine, "siw");
    assert_eq!(host.commands, ["editor.link.edit"]);
    assert_eq!(host.selected(), ((0, 4), (0, 7)));
    run(&mut host, &mut engine, "s<Esc>x");
    assert_eq!(host.commands.len(), 1);
}

#[test]
fn hints_list_the_signs() {
    let mut host = TestHost::new("|one");
    let mut engine = Engine::default();
    for (keys, expected) in [
        ("ds", "*"),
        ("cs)", "q"),
        ("ysiw", "/"),
        ("ys", "s"),
        ("ysi", "w"),
        ("vS", "]"),
        ("d", "s"),
    ] {
        run(&mut host, &mut engine, "<Esc><Esc>");
        run(&mut host, &mut engine, keys);
        let hints = engine.hints(&host);
        assert!(hints.iter().any(|hint| hint.keys == expected), "{keys}");
    }
}

#[test]
fn surrounding_only_spaces_changes_nothing_and_drops_the_selection() {
    let mut host = TestHost::new("a    b");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "lvlS)");
    assert!(host.selection.is_empty());
    assert_eq!(engine.mode(), Mode::Normal);
    assert_eq!(text_of(&host, 0).as_str(), "a    b");
}
