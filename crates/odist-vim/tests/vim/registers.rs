use crate::formatting::{bold, object, runs, text_of};
use crate::host::{TestHost, check_ending_in, run};
use odist_core::{
    Document, DocumentParts, Id, ListItem, ListKind, Marks, Node, OBJECT_CHARACTER, StyleRef, Text,
    attribute, edit,
};
use odist_vim::{Engine, Mode};

#[test]
fn operators_take_the_text_of_a_motion() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[("|hello world", "ywP", "hello| hello world")],
    );
}

#[test]
fn line_operators_work_on_whole_paragraphs() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|one\ntwo", "yyp", "one\n|one\ntwo"),
            ("|one\ntwo", "yyP", "|one\none\ntwo"),
            ("|one\ntwo", "Yjp", "one\ntwo\n|one"),
            ("|one\ntwo", "ddp", "two\n|one"),
        ],
    );
}

#[test]
fn single_keys_edit() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[("|hello", "ylp", "h|hello"), ("|abc", "xp", "b|ac")],
    );
}

#[test]
fn visual_operators_take_the_selection() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|hello world", "veyP", "hell|ohello world"),
            ("|one\ntwo", "Vyjp", "one\ntwo\n|one"),
        ],
    );
}

#[test]
fn line_operators_work_on_displayed_lines() {
    check_ending_in(
        Mode::Normal,
        5,
        &[
            ("|aaaa bbbb cccc ", "ddp", "bbbb |aaaa cccc "),
            ("aaaa |bbbb cccc ", "ddP", "aaaa |bbbb cccc "),
            ("|aaaa bbbb cccc", "yyjjp", "aaaa bbbb cccc |aaaa "),
        ],
    );
}

#[test]
fn the_dot_repeats_the_last_change() {
    check_ending_in(Mode::Normal, 1000, &[("|a b c", "dwyw.", "|c")]);
}

#[test]
fn marks_work_with_operators() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[("|one two three", "wmbwv`by``", "one two |three")],
    );
}

#[test]
fn named_registers_keep_text_and_capitals_add_to_it() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|one two", "\"aywwyw\"aP", "one one| two"),
            ("|one two", "\"ayiww\"Ayiw0\"aP", "onetw|oone two"),
            (
                "|one\ntwo\nend",
                "\"ayyj\"AyyG\"ap",
                "one\ntwo\nend\n|one\ntwo",
            ),
            ("|one\ntwo", "\"addp", "two\n|one"),
            ("|one\ntwo", "\"add\"zp", "|two"),
            ("|one two", "v\"ay$\"ap", "one two|o"),
            ("|one two", "\"ayiwwv\"ayviw\"aP", "one |t"),
            ("|one two three", "\"adw.\"aP", "two| three"),
            ("|a\nb\nc\nd", "\"add2.", "|d"),
        ],
    );
}

#[test]
fn deletions_move_through_the_numbered_registers() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|one two", "yiwwdiw\"0p", "one on|e"),
            ("|one two", "yiww\"_diwp", "one on|e"),
            ("|a\nb\nc", "dddd\"2p", "c\n|a"),
            ("|a\nb\nc", "dddd\"1p", "c\n|b"),
            ("|one two\nx", "dwjdd\"-P", "one| two"),
            ("|one two", "\"_dwP", "|two"),
            ("|one two", "\"q", "|one two"),
        ],
    );
}
#[test]
fn an_empty_register_is_explained() {
    let mut host = TestHost::new("|one");
    run(&mut host, &mut Engine::default(), "\"qp");
    assert_eq!(host.messages, ["Nothing in register q"]);
}

#[test]
fn a_paragraph_is_put_as_a_paragraph_however_it_wraps() {
    check_ending_in(
        Mode::Normal,
        5,
        &[(
            "aaaa bb|bb cccc \ntwo",
            "yapGp",
            "aaaa bbbb cccc \ntwo\n|aaaa bbbb cccc ",
        )],
    );
}

#[test]
fn a_removed_paragraph_is_put_back_with_its_style_as_a_new_one() {
    let title = Node::paragraph(Text::plain("Title")).styled(StyleRef::Heading(1));
    let body = Node::paragraph(Text::plain("body"));
    let mut host = TestHost::of(vec![title.clone(), body.clone()]);
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "dd");
    assert_eq!(host.document().block_count(), 1);
    let left = host.document().block_at(0).unwrap();
    assert_eq!((left.id, left.style), (body.id, StyleRef::Body));
    assert_eq!(run(&mut host, &mut engine, "2P"), "|Title\nTitle\nbody");
    let put = |block: usize| host.document().block_at(block).unwrap();
    assert_eq!((put(0).style, put(1).style), (title.style, title.style));
    assert!(put(0).id != title.id && put(0).id != put(1).id);
}

#[test]
fn put_keeps_formatting_and_replaces_a_visual_selection() {
    let text = runs(&[("one", bold()), (" two", Marks::default())]);
    let mut host = TestHost::of(vec![Node::paragraph(text)]);
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "yiw$p");
    let expected = runs(&[("one", bold()), (" two", Marks::default()), ("one", bold())]);
    assert_eq!(text_of(&host, 0), expected);
    run(&mut host, &mut engine, "0wviwp");
    assert_eq!(text_of(&host, 0).as_str(), "one one");
    run(&mut host, &mut engine, "$p");
    assert_eq!(text_of(&host, 0).as_str(), "one onetwoone");
}

#[test]
fn copied_objects_and_formatting_of_a_displayed_line_are_put_whole() {
    let sign = OBJECT_CHARACTER.to_string();
    let text = runs(&[
        ("ab", Marks::default()),
        (&sign, object()),
        ("cde", bold()),
        ("fghijklmno", Marks::default()),
    ]);
    let mut host = TestHost::of(vec![Node::paragraph(text)]);
    host.display_line_length = 10;
    run(&mut host, &mut Engine::default(), "yyp");
    let expected = runs(&[
        ("ab", Marks::default()),
        (&sign, object()),
        ("cde", bold()),
        ("fghi ab", Marks::default()),
        (&sign, object()),
        ("cde", bold()),
        ("fghi jklmno", Marks::default()),
    ]);
    assert_eq!(text_of(&host, 0), expected);
}

#[test]
fn the_clipboard_registers_share_text_with_other_applications() {
    let mut host = TestHost::new("|one\ntwo");
    let mut engine = Engine::default();
    let copied = |host: &TestHost| host.clipboard.as_ref().map(Document::plain_text);
    run(&mut host, &mut engine, "\"+yy");
    assert_eq!(copied(&host).as_deref(), Some("one"));
    assert_eq!(run(&mut host, &mut engine, "j\"+p"), "one\ntwo\n|one");
    let foreign = DocumentParts::in_order(Id::generate(), vec![Node::paragraph(Text::plain("XY"))]);
    host.clipboard = Some(Document::from_parts(foreign).unwrap());
    assert_eq!(run(&mut host, &mut engine, "\"*P"), "one\ntwo\nX|Yone");
    run(&mut host, &mut engine, "yy");
    assert_eq!(copied(&host).as_deref(), Some("XY"));
    host.clipboard = None;
    run(&mut host, &mut engine, "\"+p");
    assert_eq!(host.messages, ["The clipboard holds no text"]);
}

#[test]
fn clearing_formatting_and_indenting_leave_the_registers_alone() {
    let mut host = TestHost::new("|one");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "==>>gUU");
    assert_eq!(engine.held_fragments().count(), 0);
    run(&mut host, &mut engine, "yy");
    assert_eq!(engine.held_fragments().count(), 2);
}

#[test]
fn indents_move_list_items_and_repeat() {
    let item = |level| ListItem::new(ListKind::Bullet, level);
    let listed = |text: &str| {
        let mut node = Node::paragraph(Text::plain(text));
        let list = Some(item(0).to_attribute());
        node.attributes = node.attributes.with(attribute::LIST, list);
        node
    };
    let mut host = TestHost::of(vec![
        listed("one"),
        listed("two"),
        Node::paragraph(Text::plain("three")),
    ]);
    let mut engine = Engine::default();
    for (keys, levels) in [
        (">>", [Some(1), Some(0), None]),
        (".", [Some(2), Some(0), None]),
        ("Vj>", [Some(3), Some(1), None]),
        ("gg<<", [Some(2), Some(1), None]),
    ] {
        run(&mut host, &mut engine, keys);
        let level = |block: usize| {
            let list = host.document().block_at(block).unwrap().list();
            list.map(|item| item.level)
        };
        assert_eq!([level(0), level(1), level(2)], levels, "{keys}");
    }
}

#[test]
fn indents_move_paragraphs_and_repeat() {
    let mut host = TestHost::new("o|ne\ntwo\nthree");
    let mut engine = Engine::default();
    let step = edit::INDENT_STEP;
    for (keys, expected) in [
        (">>.", [Some(2.0 * step), None, None]),
        ("Vj>", [Some(3.0 * step), Some(step), None]),
        ("u", [Some(2.0 * step), None, None]),
        ("<<", [Some(step), None, None]),
    ] {
        run(&mut host, &mut engine, keys);
        let indent = |block: usize| {
            let node = host.document().block_at(block).unwrap();
            node.attributes.get(attribute::INDENT_START)?.as_f64()
        };
        assert_eq!([indent(0), indent(1), indent(2)], expected, "{keys}");
    }
}

#[test]
fn only_copied_text_is_pointed_out() {
    for (keys, copied) in [
        ("yy", vec!["one two"]),
        ("yj", vec!["one two\nthree"]),
        ("yw", vec!["one "]),
        ("yiw", vec!["one"]),
        ("vey", vec!["one"]),
        ("Vjy", vec!["one two\nthree"]),
        ("\"ayw", vec!["one "]),
        ("\"_yw", vec![]),
        ("dw", vec![]),
        ("cw", vec![]),
        ("yhx", vec![""]),
    ] {
        let mut host = TestHost::new("|one two\nthree");
        run(&mut host, &mut Engine::default(), keys);
        let shown: Vec<&str> = host.copied.iter().map(String::as_str).collect();
        assert_eq!(shown, copied, "{keys}");
    }
}
