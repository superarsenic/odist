use crate::host::check_ending_in;
use scribe_vim::Mode;

#[test]
fn operators_take_the_text_of_a_motion() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|hello world", "dw", "|world"),
            ("hello |world", "dw", "hello| "),
            ("|hello world", "de", "| world"),
            ("|hello world", "d$", "|"),
            ("he|llo world", "D", "h|e"),
            ("|a b c d", "d2w", "|c d"),
            ("|a b c d", "2dw", "|c d"),
            ("he|llo", "d0", "|llo"),
            ("|one two\nthree", "dw", "|two\nthree"),
            ("one |two\nthree", "dw", "one| \nthree"),
            ("o|ne\ntwo", "d}", "|o\ntwo"),
            ("|a,b,c", "dt,", "|,b,c"),
            ("|a,b,c", "df,", "|b,c"),
            ("hel|lo world", "cwXY<Esc>", "helX|Y world"),
            ("|one two", "cwthree<Esc>", "thre|e two"),
            ("|a b", "cwx<Esc>", "|x b"),
            ("he|llo", "C!<Esc>", "he|!"),
        ],
    );
    check_ending_in(Mode::Insert, 1000, &[("|one two", "cw", "| two")]);
}

#[test]
fn line_operators_work_on_whole_paragraphs() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|one\ntwo\nthree", "dd", "|two\nthree"),
            ("|one\ntwo\nthree", "2dd", "|three"),
            ("|one\ntwo\nthree", "dj", "|three"),
            ("one\ntwo\n|three", "dk", "|one"),
            ("one\n|two", "dd", "|one"),
            ("|only", "dd", "|"),
            ("|one\ntwo", "dG", "|"),
            ("one\n|two\nthree", "dgg", "|three"),
            ("|one\ntwo", "cchi<Esc>", "h|i\ntwo"),
            ("|one\ntwo", "Shi<Esc>", "h|i\ntwo"),
            ("|one\ntwo\nthree", "2ccx<Esc>", "|x\nthree"),
        ],
    );
}

#[test]
fn single_keys_edit() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|abc", "x", "|bc"),
            ("|abc", "3x", "|"),
            ("ab|c", "x", "a|b"),
            ("ab|c", "X", "a|c"),
            ("|abc", "X", "|abc"),
            ("|one\ntwo", "J", "one| two"),
            ("|one\n   two", "J", "one| two"),
            ("|one \ntwo", "J", "one |two"),
            ("|one\ntwo\nthree", "3J", "one two| three"),
            ("|one\n", "J", "on|e"),
            ("|abc", "rx", "|xbc"),
            ("|abc", "2rx", "x|xc"),
            ("|abc", "5rx", "|abc"),
            ("|abc", "sX<Esc>", "|Xbc"),
            ("|one\ntwo", "onew<Esc>", "one\nne|w\ntwo"),
            ("one\n|two", "Onew<Esc>", "one\nne|w\ntwo"),
            ("|one", "A!<Esc>", "one|!"),
            ("|  x", "I-<Esc>", "  |-x"),
            ("|", "ahi<Esc>", "h|i"),
            ("|abc", "i<Esc>", "|abc"),
            ("a|bc", "aX<Esc>", "ab|Xc"),
        ],
    );
    check_ending_in(Mode::Insert, 1000, &[("|abc", "ihi", "hi|abc")]);
}

#[test]
fn undo_and_redo_take_back_whole_commands() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|abc", "xu", "|abc"),
            ("|abc", "xxu", "|bc"),
            ("|abc", "xxuu<C-r>", "|bc"),
            ("|abc", "xx2u", "|abc"),
            ("|one\ntwo", "ddu", "|one\ntwo"),
            ("|one\ntwo", "Ju", "|one\ntwo"),
        ],
    );
}

#[test]
fn visual_operators_take_the_selection() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|hello world", "vlld", "|lo world"),
            ("|hello world", "vex", "| world"),
            ("hel|lo", "vhhd", "h|o"),
            ("o|ne\ntwo", "vjd", "o|o"),
            ("|one\ntwo\nthree", "Vjd", "|three"),
            ("one\n|two\nthree", "Vkd", "|three"),
            ("|hello world", "vecX<Esc>", "|X world"),
            ("|hello", "vl<Esc>", "h|ello"),
            ("|hello", "vlv", "h|ello"),
            ("he|llo", "vlohd", "h|o"),
            ("he|llo", "vlhd", "he|lo"),
        ],
    );
    check_ending_in(Mode::Visual, 1000, &[("|hello", "vll", "hel|lo")]);
    check_ending_in(Mode::VisualLine, 1000, &[("|hello", "vlV", "hello|")]);
}

#[test]
fn line_operators_work_on_displayed_lines() {
    check_ending_in(
        Mode::Normal,
        5,
        &[
            ("aaaa bb|bb cccc ", "dd", "aaaa |cccc "),
            ("|aaaa bbbb cccc ", "2dd", "|cccc "),
            ("|aaaa bbbb cccc ", "dj", "|cccc "),
            ("aaaa bbbb cc|cc ", "dk", "|aaaa "),
            ("aaaa |bbbb cccc ", "dG", "|aaaa "),
            ("aaaa |bbbb cccc ", "dgg", "|cccc "),
            ("aaaa bbbb |cccc\nnext", "dd", "aaaa bbbb \n|next"),
            ("aaaa |bbbb cccc ", "ccXY<Esc>", "aaaa X|Y cccc "),
            ("aaaa |bbbb cccc ", "SXY<Esc>", "aaaa X|Y cccc "),
            ("aaaa bb|bb cccc ", "0", "aaaa |bbbb cccc "),
            ("aaaa |bbbb cccc ", "$", "aaaa bbb|b cccc "),
            ("aaaa b|bbb cccc ", "D", "aaaa b| cccc "),
            ("aaaa b|bbb cccc ", "CX<Esc>", "aaaa b|X cccc "),
            ("aaaa b|bbb cccc ", "A!<Esc>", "aaaa bbbb|! cccc "),
            ("aaaa bb|bb cccc ", "I-<Esc>", "aaaa |-bbbb cccc "),
            ("|aaaa bbbb cccc ", "<CR>", "aaaa |bbbb cccc "),
            ("|aaaa bbbb cccc ", "G", "aaaa bbbb |cccc "),
            ("aaaa bb|bb cccc ", "Vd", "aaaa |cccc "),
            ("|aaaa bbbb cccc ", "Vjd", "|cccc "),
            ("aaaa bbbb |cccc ", "Vkkd", "|"),
            ("aaaa |bbbb cccc \nnext one", "Vjjd", "aaaa \n|one"),
            (
                "one\naaaa |bbbb cccc \ntwo",
                "3G",
                "one\naaaa bbbb cccc \n|two",
            ),
            ("aaaa |bbbb cccc ", "ddu", "aaaa |bbbb cccc "),
        ],
    );
}

#[test]
fn quote_objects() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("say \"he|llo there\" now", "di\"", "say \"|\" now"),
            ("say \"he|llo\" now", "ci\"bye<Esc>", "say \"by|e\" now"),
            ("say \"he|llo\" now", "da\"", "say |now"),
            ("|say \"hi\" now", "di\"", "say \"|\" now"),
            ("a 'b|c' d", "di'", "a '|' d"),
            ("run `l|s` now", "ci`pwd<Esc>", "run `pw|d` now"),
            (
                "she said \u{201C}go |now\u{201D} today",
                "ci\"stop<Esc>",
                "she said \u{201C}sto|p\u{201D} today",
            ),
            ("no qu|otes", "di\"", "no qu|otes"),
        ],
    );
}

#[test]
fn bracket_objects() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("f(a, (b|), c)", "di(", "f(a, (|), c)"),
            ("f(a, (b|), c)", "2di(", "f(|)"),
            ("f(a, (b|), c)", "dib", "f(a, (|), c)"),
            ("call(x|y) now", "da(", "call| now"),
            ("call(x|y) now", "da)", "call| now"),
            ("a[1|2]", "di[", "a[|]"),
            ("if {x|y}", "ci{z<Esc>", "if {|z}"),
            ("if {x|y}", "diB", "if {|}"),
            ("<a|b>", "di<", "<|>"),
            ("(|ab)", "di(", "(|)"),
            ("no b|rackets", "di(", "no b|rackets"),
        ],
    );
}

#[test]
fn word_sentence_and_paragraph_objects() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("one tw|o three", "diw", "one | three"),
            ("one tw|o three", "daw", "one |three"),
            ("one tw|o", "daw", "on|e"),
            ("one |two three", "ciwfour<Esc>", "one fou|r three"),
            ("a foo.b|ar c", "diW", "a | c"),
            ("a foo.b|ar c", "diw", "a foo.| c"),
            (
                "First one. Sec|ond here. Third.",
                "dis",
                "First one. | Third.",
            ),
            (
                "First one. Sec|ond here. Third.",
                "das",
                "First one. |Third.",
            ),
            ("one\ntw|o\nthree", "dip", "one\n|three"),
            ("one\n|two\n\nthree", "dap", "one\n|three"),
            ("one\n|two\nthree", "cipnew<Esc>", "one\nne|w\nthree"),
        ],
    );
}

#[test]
fn objects_extend_the_visual_selection() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("one t|wo three", "viwd", "one | three"),
            ("x (a|b) y", "va(d", "x | y"),
            ("one\n|two\nthree", "vipd", "one\n|three"),
        ],
    );
}

#[test]
fn the_dot_repeats_the_last_change() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|f(a(b)c)", "%", "f(a(b)c|)"),
            ("f(a(b)c|)", "%", "f|(a(b)c)"),
            ("x |(a) y", "d%", "x | y"),
            ("|abc", "~", "A|bc"),
            ("|abc", "2~", "AB|c"),
            ("ab|C", "~", "ab|c"),
            ("|a b c d", "dw.", "|c d"),
            ("|one two three", "cwX<Esc>w.", "X |X three"),
            ("|a b c d e", "dw3.", "|e"),
            ("|abc", "x.", "|c"),
            ("|one\ntwo", "A!<Esc>j.", "one!\ntwo|!"),
            ("|a", "ob<Esc>.", "a\nb\n|b"),
            ("|foo bar", "ciwx<Esc>w.", "x |x"),
            ("|abc", ".", "|abc"),
        ],
    );
}

#[test]
fn search_matches_work_with_operators() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|a #b #c #d", "n", "a |#b #c #d"),
            ("|a #b #c #d", "2n", "a #b |#c #d"),
            ("a #b |#c #d", "N", "a |#b #c #d"),
            ("a #b #c |#d", "n", "a #b #c |#d"),
            ("|a #b #c #d", "dn", "|#b #c #d"),
            ("a |#b #c #d", "vnd", "a |c #d"),
        ],
    );
}

#[test]
fn control_w_deletes_the_word_before_the_cursor() {
    check_ending_in(
        Mode::Insert,
        1000,
        &[
            ("one two|", "i<C-w>", "one |"),
            ("one two |three", "i<C-w>x", "one x|three"),
            ("one, |x", "i<C-w>", "one|x"),
            ("one\n|two", "i<C-w>", "one|two"),
            ("|one", "i<C-w>", "|one"),
        ],
    );
    check_ending_in(
        Mode::Normal,
        1000,
        &[("|one", "iab cd<C-w>e<Esc>0.", "ab |eab eone")],
    );
    check_ending_in(
        Mode::Replace,
        1000,
        &[
            ("|one two", "RXY ZW<C-w>", "XY | two"),
            ("one |two", "R<C-w>", "|one two"),
        ],
    );
}

#[test]
fn control_o_runs_one_command_while_typing() {
    check_ending_in(
        Mode::Insert,
        1000,
        &[
            ("|one two", "i<C-o>wX", "one X|two"),
            ("|one two", "A<C-o>0X", "X|one two"),
            ("|one two", "i<C-o>$X", "one twoX|"),
            ("|one two", "A<C-o>hX", "one twX|o"),
            ("|one two", "i<C-o>2dwX", "X|"),
            ("|one two", "i<C-o>cwX", "X| two"),
            ("|one two", "i<C-o>vldX", "X|e two"),
            ("|one", "i<C-o><Esc>X", "X|one"),
        ],
    );
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|one two", "iab <C-o>dw<Esc>0.", "|two"),
            ("|one two", "i<C-o>wXY<Esc>0.", "X|Yone XYtwo"),
        ],
    );
    check_ending_in(
        Mode::Replace,
        1000,
        &[("|one two", "R<C-o>wXY", "one XY|o")],
    );
}

#[test]
fn typing_replaces_text_and_backspace_brings_it_back() {
    check_ending_in(
        Mode::Replace,
        1000,
        &[
            ("a|bcd", "RXY", "aXY|d"),
            ("a|bcd", "RXY<BS>", "aX|cd"),
            ("ab|c", "RXYZ<BS><BS><BS>", "ab|c"),
            ("ab|cd", "RX<BS><BS>", "a|bcd"),
            ("a|bcd", "RX<CR><BS><BS>", "a|bcd"),
        ],
    );
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("a|bcd", "RXY<Esc>", "aX|Yd"),
            ("ab|c", "RXYZ<Esc>", "abXY|Z"),
            ("a|bcd", "RXY<BS><BS><Esc>", "|abcd"),
            ("a|bcd", "RX<CR>Y<Esc>", "aX\n|Yd"),
            ("|abc\ndef", "RXY<Esc>j0.", "XYc\nX|Yf"),
            ("|abc", "RXY<Esc>u", "|abc"),
        ],
    );
}

#[test]
fn marks_work_with_operators() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("one\n  t|wo\nthree", "majj`a", "one\n  t|wo\nthree"),
            ("one\n  t|wo\nthree", "maj'a", "one\n  |two\nthree"),
            ("one t|wo three", "mawd`a", "one t|three"),
            ("o|ne\ntwo\nthree", "majd'a", "|three"),
            ("|one two", "maw`b", "one |two"),
            ("|one two", "vwma<Esc>0`a", "one |two"),
        ],
    );
}

#[test]
fn marks_stay_with_their_text() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("one t|wo", "ma0iX<Esc>`a", "Xone t|wo"),
            ("one |two", "ma0dw`a", "|two"),
            ("one |two", "ma0dwu`a", "one |two"),
            ("one |two", "madwu`a", "one |two"),
            ("one t|wo", "mabdwu`a", "one t|wo"),
            ("one |two", "marXgg0`a", "one |Xwo"),
            ("one |two", "marXu0`a", "one |two"),
            ("one two t|hree", "ma0wi<CR><Esc>gg`a", "one \ntwo t|hree"),
            ("one two t|hree", "ma0wi<CR><Esc>ugg0`a", "one two t|hree"),
            ("one\nt|wo", "maggJ0`a", "one t|wo"),
            ("one\nt|wo", "maggJu`a", "one\nt|wo"),
            ("one\nt|wo\nthree", "maddu gg`a", "one\nt|wo\nthree"),
            ("one\nt|wo\nthree", "maddgg`a", "|one\nthree"),
        ],
    );
}

#[test]
fn case_operators_change_letters() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("|one two", "gUw", "|ONE two"),
            ("ONE T|WO", "guiw", "ONE |two"),
            ("|One Two", "g~$", "|oNE tWO"),
            ("o|ne\ntwo", "gUU", "O|NE\ntwo"),
            ("O|NE\ntwo", "gugu", "o|ne\ntwo"),
            ("o|ne", "g~~", "O|NE"),
            ("o|ne\ntwo\nthree", "gUj", "O|NE\nTWO\nthree"),
            ("one\nt|wo", "gUk", "|ONE\nTWO"),
            ("|one two", "vlU", "|ONe two"),
            ("|ONE TWO", "Vu", "|one two"),
            ("|One", "vl~", "|oNe"),
            ("|one", "vlgU", "|ONe"),
            ("|one two three", "gUww.", "ONE |TWO three"),
            ("|one", "gUwu", "|one"),
            ("|one\ntwo", "mxgUU``", "|ONE\ntwo"),
        ],
    );
}

#[test]
fn case_operators_work_on_paragraphs() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("o|ne\ntwo", "gUap", "O|NE\ntwo"),
            ("o|ne\ntwo", "gUgj", "O|NE\nTWO"),
        ],
    );
}

#[test]
fn substitutions_replace_in_lines() {
    check_ending_in(
        Mode::Normal,
        1000,
        &[
            ("a |cat cat\ncat", ":s/cat/dog<CR>", "|a dog cat\ncat"),
            ("a |cat cat\ncat", ":s/cat/dog/g<CR>", "|a dog dog\ncat"),
            ("|cat cat\ncat", ":%s/cat/dog/<CR>", "dog cat\n|dog"),
            ("|cat cat\ncat", ":%s/cat/dog/g<CR>", "dog dog\n|dog"),
            (
                "|cat\ncat\ncat\ncat",
                ":2,3s/cat/dog/<CR>",
                "cat\ndog\n|dog\ncat",
            ),
            ("|cat\ncat\ncat", ":3,2s/cat/dog/<CR>", "cat\ndog\n|dog"),
            ("cat\n|cat\ncat", ":.,$s/cat/dog/<CR>", "cat\ndog\n|dog"),
            (
                "cat\n|cat\ncat\ncat",
                "Vj:s/cat/dog/<CR>",
                "cat\ndog\n|dog\ncat",
            ),
            ("|Cat cat", ":s/cat/dog/g<CR>", "|dog dog"),
            ("|Cat cat", ":s/cat/dog/gI<CR>", "|Cat dog"),
            (
                "|john smith",
                ":s/(\\w+) (\\w+)/\\2, \\1/<CR>",
                "|smith, john",
            ),
            ("|price", ":s/price/[&] \\& $1/<CR>", "|[price] & $1"),
            ("|a/b", ":s/a\\/b/c\\/d/<CR>", "|c/d"),
            ("|a/b", ":s#a/b#c/d#<CR>", "|c/d"),
            ("|a b", ":s/ //<CR>", "|ab"),
            ("|ab", ":s/b/ <CR>", "|a "),
            ("|cat cat", ":%s/cat/dog/g<CR>u", "|cat cat"),
            ("|cat\ncat", ":%s/cat/dog/<CR>u", "|cat\ncat"),
            ("|one\ntwo\nthree", ":$<CR>", "one\ntwo\n|three"),
        ],
    );
}

#[test]
fn redo_returns_to_a_line_that_is_still_there() {
    check_ending_in(
        Mode::Normal,
        2,
        &[
            ("|\nabcd", "dj", "|cd"),
            ("|\nabcd", "dju", "|\nabcd"),
            ("|\nabcd", "dju<C-r>", "|cd"),
        ],
    );
}
