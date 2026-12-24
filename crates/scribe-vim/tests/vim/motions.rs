use crate::host::{TestHost, check, check_wrapped, run};
use scribe_core::{Document, Id, Node, StyleRef, Text};
use scribe_vim::{Direction, ENTER, Engine, Mode, control, parse_keys};

#[test]
fn character_line_and_document_motions() {
    check(&[
        ("|hello world", "l", "h|ello world"),
        ("|a b c", "ll", "a |b c"),
        ("ab|c", "l", "ab|c"),
        ("ab|c", "h", "a|bc"),
        ("|abc", "h", "|abc"),
        ("|hello world", "$", "hello worl|d"),
        ("hello wor|ld", "0", "|hello world"),
        ("|    indented", "^", "    |indented"),
        ("|one\ntwo\nthree", "j", "one\n|two\nthree"),
        ("one\ntwo\nthr|ee", "k", "one\ntw|o\nthree"),
        ("|one\ntwo\nthree", "G", "one\ntwo\n|three"),
        ("one\ntwo\nthr|ee", "gg", "|one\ntwo\nthree"),
        ("|one\ntwo\nthree", "2G", "one\n|two\nthree"),
        ("|one\n  two", "<CR>", "one\n  |two"),
        ("o|ne\ntwo", "}", "one\n|two"),
        ("one\ntw|o", "{", "one\n|two"),
        ("one\n|two", "{", "|one\ntwo"),
        ("one\ntwo\nthr|ee", "2{", "one\n|two\nthree"),
        ("|one\ntwo", "9}", "one\ntw|o"),
        ("|one\ntwo\nthree", "9j", "one\ntwo\n|three"),
    ]);
}

#[test]
fn a_character_of_several_code_points_is_one_step() {
    check(&[
        ("|e\u{301}a", "l", "e\u{301}|a"),
        (
            "a\u{1F468}\u{200D}\u{1F469}|b",
            "h",
            "a|\u{1F468}\u{200D}\u{1F469}b",
        ),
        (
            "|ab\u{1F468}\u{200D}\u{1F469}",
            "$",
            "ab|\u{1F468}\u{200D}\u{1F469}",
        ),
    ]);
}

#[test]
fn word_motions_follow_vims_word_classes_across_blocks() {
    check(&[
        ("|hello world", "w", "hello |world"),
        ("hello |world", "b", "|hello world"),
        ("|hello world", "e", "hell|o world"),
        ("|one two three", "2w", "one two |three"),
        ("|foo.bar baz", "w", "foo|.bar baz"),
        ("|foo.bar baz", "W", "foo.bar |baz"),
        ("foo.bar |baz", "B", "|foo.bar baz"),
        ("|foo.bar baz", "E", "foo.ba|r baz"),
        ("one |two\nthree", "w", "one two\n|three"),
        ("|one\n\ntwo", "w", "one\n|\ntwo"),
        ("|one\n\ntwo", "ww", "one\n\n|two"),
        ("one\n\n|two", "b", "one\n|\ntwo"),
        ("one\n|two", "b", "|one\ntwo"),
        ("one |two", "w", "one tw|o"),
        ("|h\u{e9}llo w\u{f6}rld", "w", "h\u{e9}llo |w\u{f6}rld"),
    ]);
}

#[test]
fn the_end_of_the_previous_word() {
    check(&[
        ("one two th|ree", "ge", "one tw|o three"),
        ("one two th|ree", "2ge", "on|e two three"),
        ("one, |two", "ge", "one|, two"),
        ("one,b |two", "gE", "one,|b two"),
        ("one-t|wo", "ge", "one|-two"),
        ("one-t|wo x", "gE", "|one-two x"),
        ("one\n|two", "ge", "on|e\ntwo"),
        ("one\n\n|two", "ge", "one\n|\ntwo"),
        ("o|ne", "ge", "|one"),
    ]);
}

#[test]
fn find_motions_and_their_repeats() {
    check(&[
        ("|a,b,c", "f,", "a|,b,c"),
        ("|a,b,c", "f,;", "a,b|,c"),
        ("|a,b,c", "f,;,", "a|,b,c"),
        ("|a,b,c", "2f,", "a,b|,c"),
        ("|abc,d", "t,", "ab|c,d"),
        ("a,b,|c", "F,", "a,b|,c"),
        ("a,b,|c", "T,", "a,b,|c"),
        ("|a.b.c", "t.;", "a.|b.c"),
        ("|abc", "fz", "|abc"),
        ("|abc", ";", "|abc"),
    ]);
}

#[test]
fn matching_brackets() {
    check(&[
        ("|f(a(b)c)", "%", "f(a(b)c|)"),
        ("f(a(b)c|)", "%", "f|(a(b)c)"),
    ]);
}

#[test]
fn sentences() {
    check(&[
        ("|One. Two! Three", ")", "One. |Two! Three"),
        ("|One. Two! Three", "2)", "One. Two! |Three"),
        ("|One. Two\nThree. Four", "2)", "One. Two\n|Three. Four"),
        ("|One. Two", "9)", "One. Tw|o"),
        ("One. Tw|o", "(", "One. |Two"),
        ("One. |Two", "(", "|One. Two"),
        ("One. Two\n\n|Three", "(", "One. Two\n|\nThree"),
        ("One. Two\n|Three", "(", "One. |Two\nThree"),
        ("|One. Two", "9(", "|One. Two"),
        ("|One. Two", ")``", "|One. Two"),
    ]);
}

#[test]
fn line_motions_work_on_the_displayed_line_of_a_wrapped_paragraph() {
    check_wrapped(
        5,
        &[
            ("aaaa bb|bb cccc ", "0", "aaaa |bbbb cccc "),
            ("aaaa |bbbb cccc ", "$", "aaaa bbb|b cccc "),
            ("|aaaa bbbb cccc ", "<CR>", "aaaa |bbbb cccc "),
            ("|aaaa bbbb cccc ", "G", "aaaa bbbb |cccc "),
            (
                "one\naaaa |bbbb cccc \ntwo",
                "3G",
                "one\naaaa bbbb cccc \n|two",
            ),
        ],
    );
}

#[test]
fn the_edges_of_the_whole_paragraph() {
    let mut host = TestHost::wrapped("abcdefgh|ijkl\nmnop", 5);
    let mut engine = Engine::default();
    for (keys, expected) in [
        ("0", "abcde|fghijkl\nmnop"),
        ("g0", "|abcdefghijkl\nmnop"),
        ("g$", "abcdefghijk|l\nmnop"),
        ("2g$", "abcdefghijkl\nmno|p"),
    ] {
        assert_eq!(run(&mut host, &mut engine, keys), expected, "{keys}");
    }
}

#[test]
fn gj_and_gk_do_the_opposite_of_j_and_k() {
    let mut host = TestHost::wrapped("abcd|efgh\nijklmnop\nqr", 4);
    let mut engine = Engine::default();
    for (keys, expected) in [
        ("gj", "abcdefgh\nijkl|mnop\nqr"),
        ("k", "abcdefgh\n|ijklmnop\nqr"),
        ("gk", "|abcdefgh\nijklmnop\nqr"),
        (":set nodl<CR>j", "abcdefgh\n|ijklmnop\nqr"),
        ("gj", "abcdefgh\nijkl|mnop\nqr"),
    ] {
        assert_eq!(run(&mut host, &mut engine, keys), expected, "{keys}");
    }
}

#[test]
fn half_pages() {
    let mut host = TestHost::new("|a\nb\nc\nd\ne\nf");
    let mut engine = Engine::default();
    for (keys, block) in [("<C-d>", 3), ("<C-u>", 0), ("2<C-d>", 2), ("v<C-d>", 5)] {
        run(&mut host, &mut engine, keys);
        assert_eq!(host.block(), block, "{keys}");
    }
    run(&mut host, &mut engine, "<Esc>i");
    assert!(!engine.feed(&mut host, control('u')));
}

#[test]
fn lines_on_the_screen() {
    check(&[
        ("a\nb\nc\n|d\ne\nf", "H", "|a\nb\nc\nd\ne\nf"),
        ("a\nb\nc\n|d\ne\nf", "2H", "a\n|b\nc\nd\ne\nf"),
        ("|a\nb\n  c\nd\ne\nf", "M", "a\nb\n  |c\nd\ne\nf"),
        ("|a\nb\nc\nd\ne\nf", "L", "a\nb\nc\nd\n|e\nf"),
        ("|a\nb\nc\nd\ne\nf", "2L", "a\nb\nc\n|d\ne\nf"),
        ("a\nb\n|c\nd\ne\nf", "L<C-o>", "a\nb\n|c\nd\ne\nf"),
    ]);
}

#[test]
fn columns_with_counts_and_in_visual_mode() {
    let mut host = TestHost::new("|one\ntwo\nthree");
    let mut engine = Engine::default();
    for (keys, block) in [("gl", 1), ("2gh", 0), ("2gl", 2), ("vgh", 1)] {
        run(&mut host, &mut engine, keys);
        assert_eq!(host.block(), block, "{keys}");
    }
    assert_eq!(engine.mode(), Mode::Visual);
    run(&mut host, &mut engine, "<Esc>gg");
    assert_eq!(host.block(), 0);
}

#[test]
fn headings_and_headings_of_the_same_level() {
    let mut host = TestHost::of(chapter());
    let mut engine = Engine::default();
    for (keys, block) in [
        ("]]", 1),
        ("]]", 3),
        ("[[", 1),
        ("]h", 5),
        ("]]", 5),
        ("[h", 1),
        ("j]h", 5),
        ("gg2]]", 3),
        ("ll[[", 3),
    ] {
        run(&mut host, &mut engine, keys);
        assert_eq!(host.block(), block, "{keys}");
    }
    assert_eq!(host.selection.caret.offset.0, 0);
    run(&mut host, &mut engine, "<C-o>");
    assert_eq!(host.block(), 0);
}

#[test]
fn matches_of_the_search() {
    check(&[
        ("|a #b #c #d", "n", "a |#b #c #d"),
        ("|a #b #c #d", "2n", "a #b |#c #d"),
        ("a #b |#c #d", "N", "a |#b #c #d"),
        ("a #b #c |#d", "n", "a #b #c |#d"),
    ]);
}

#[test]
fn star_and_hash_search_for_the_word_under_or_after_the_cursor() {
    for (marked, keys, word, direction) in [
        ("a sto|rm came", "*", "storm", Direction::Forward),
        ("a sto|rm came", "#", "storm", Direction::Backward),
        ("a |, (storm) came", "*", "storm", Direction::Forward),
        ("|don't", "*", "don", Direction::Forward),
        ("|h\u{e9}llo there", "*", "h\u{e9}llo", Direction::Forward),
    ] {
        let mut host = TestHost::new(marked);
        run(&mut host, &mut Engine::default(), keys);
        assert_eq!(host.words, [word], "{marked}");
        assert_eq!(host.searches, [direction], "{marked}");
        assert!(host.query.options.whole_word);
    }
    let mut host = TestHost::new("one |...");
    run(&mut host, &mut Engine::default(), "*");
    assert!(host.words.is_empty());
    assert_eq!(host.messages, ["No word under the cursor"]);
}

#[test]
fn an_empty_document_takes_no_keys() {
    let mut host = TestHost::new("|");
    host.document = Document::empty(Id::generate());
    let mut engine = Engine::default();
    for key in parse_keys("wGi]]vip:1") {
        assert!(!engine.feed(&mut host, key));
    }
    assert!(!engine.feed(&mut host, ENTER));
}

pub fn chapter() -> Vec<Node> {
    [
        ("intro", 0),
        ("One", 1),
        ("text", 0),
        ("Sub", 2),
        ("text", 0),
        ("Two", 1),
        ("end", 0),
    ]
    .map(|(text, level)| Node::paragraph(Text::plain(text)).styled(StyleRef::heading(level)))
    .into()
}
