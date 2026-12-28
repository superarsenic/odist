use crate::host::{TestHost, check, run};
use odist_vim::Engine;

#[test]
fn paragraphs_are_deleted_and_copied_by_their_numbers() {
    check(&[
        ("a\n|b\nc\nd", ":d<CR>", "a\n|c\nd"),
        ("|a\nb\nc\nd", ":2,3d<CR>", "a\n|d"),
        ("|a\nb\nc", ":2d x<CR>gg\"xP", "|b\na\nc"),
        ("|a\nb\nc", ":3y<CR>P", "|c\na\nb\nc"),
        ("|a\nb\nc", "Vj:d<CR>", "|c"),
    ]);
}

#[test]
fn normal_runs_keys_in_every_paragraph_of_a_range() {
    check(&[
        ("|a\nb\nc", ":%normal A.<CR>", "a.\nb.\nc|."),
        ("|a\nb\nc", ":2,3norm A.<lt>Esc>Ix <CR>", "a\nx b.\nx| c."),
        ("|one two\nthree", ":normal wx<CR>", "one |wo\nthree"),
        ("|a b\nc d\ne f", "qqdwqj:2,3normal @q<CR>", "b\nd\n|f"),
    ]);
}

#[test]
fn a_command_runs_for_every_paragraph_with_a_match() {
    check(&[
        ("|cat\ndog\ncat", ":g/cat/d<CR>", "|dog"),
        ("|cat\ndog\ncow", ":v/c/d<CR>", "cat\n|cow"),
        ("|cat\ndog\ncow", ":g!/c/d<CR>", "cat\n|cow"),
        ("|cat\ndog\ncow", ":2,3g/c/d<CR>", "cat\n|dog"),
        ("|cat\ndog\ncow", ":g/^c/s/$/!/<CR>", "cat!\ndog\n|cow!"),
        ("|a\nab\nb", ":g/a/normal Ax<CR>", "ax\nab|x\nb"),
        ("|a\nab\nb", ":g#a#norm 0ix<CR>", "xa\n|xab\nb"),
    ]);
}

#[test]
fn a_command_for_many_paragraphs_is_one_step() {
    check(&[
        ("|cat\ndog\ncat", ":g/cat/d<CR>u", "|cat\ndog\ncat"),
        ("|a\nb\nc", ":%normal A.<CR>u<C-r>", "a.\nb.\nc|."),
        (
            "|a x\nb x\nc",
            "qqA!<Esc>q:g/x/normal @q<CR>uu",
            "a |x\nb x\nc",
        ),
    ]);
}

#[test]
fn a_paragraph_without_a_match_does_not_stop_the_others() {
    check(&[("|a,b\nac\na,d", ":g/a/normal f,x<CR>", "ab\nac\na|d")]);
}

#[test]
fn mistakes_are_told() {
    for (keys, told) in [
        (":g/zebra/d<CR>", "Not found: zebra"),
        (":v/a/d<CR>", "Found in every paragraph: a"),
        (":g/a/<CR>", "What to do is missing after the pattern"),
        (":g/a/g/b/d<CR>", "One :g can't run another"),
        (":g/(/d<CR>", "Invalid expression"),
        (":'<,'>d<CR>", "No selected lines"),
        (":d no<CR>", "Not an editor command: d no"),
    ] {
        let mut host = TestHost::new("|a\nab");
        let text = run(&mut host, &mut Engine::default(), keys);
        assert_eq!(text, "|a\nab", "{keys}");
        let last = host.messages.last().unwrap();
        assert!(last.starts_with(told), "{keys}: {last}");
    }
}
