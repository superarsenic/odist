use crate::host::{TestHost, press, run};
use odist_commands::Leader;
use odist_vim::{Engine, MappingProblem, Mappings, Mode, parse_keys};
use std::sync::Arc;

fn mapped(lines: &str) -> Engine {
    let mut leader = Leader::default();
    leader.key = Some(' ');
    leader.bind("fb", "editor.format.bold");
    leader.bind("w", "document.checkpoint");
    let (mappings, mistakes) = Mappings::read(lines, leader.key);
    assert_eq!(mistakes, []);
    let mut engine = Engine::default();
    engine.set_leader(leader);
    engine.set_mappings(Arc::new(mappings));
    engine
}

fn check(cases: &[(&str, &str, &str, &str)]) {
    for (lines, initial, keys, expected) in cases {
        let mut host = TestHost::new(initial);
        let mut engine = mapped(lines);
        let result = run(&mut host, &mut engine, keys);
        assert_eq!(
            result, *expected,
            "{lines}: {initial:?} after {keys}: {:?}",
            host.messages
        );
    }
}

fn problems(text: &str) -> Vec<(usize, MappingProblem)> {
    let (_, mistakes) = Mappings::read(text, Some(' '));
    let told = mistakes.into_iter().map(|told| (told.line, told.problem));
    told.collect()
}

#[test]
fn keys_stand_for_others_in_their_mode_only() {
    check(&[
        ("nmap Q dw", "|one two three", "Q", "|two three"),
        ("nmap Q dw", "|one two three", "2Q", "|three"),
        ("nmap Q dw", "|one two three", "iQ<Esc>", "|Qone two three"),
        ("imap jj <Esc>", "|one", "iajjx", "|one"),
        ("inoremap ;; —", "|one", "ia;;b<Esc>", "a—|bone"),
        ("vmap s d", "|one two", "ves", "| two"),
        ("omap q iw", "one |two three", "dq", "one | three"),
        ("map L $", "|one two", "dL", "|"),
        ("map L $", "|one two", "L", "one tw|o"),
        ("nmap x :s/o/0/g<CR>", "|foo", "x", "|f00"),
    ]);
}

#[test]
fn a_noremap_uses_the_usual_meaning_of_keys() {
    check(&[
        ("nmap x dd\nnmap a x", "|one\ntwo", "a", "|two"),
        ("nmap x dd\nnnoremap a x", "|one\ntwo", "a", "|ne\ntwo"),
        ("noremap j k\nnoremap k j", "one\n|two", "j", "|one\ntwo"),
        ("nmap x x$", "|abcdef", "x", "bcde|f"),
        (
            "nmap x dd\nnnoremap a :normal x<CR>",
            "|one\ntwo",
            "a",
            "|two",
        ),
        (
            "nmap x dd\nnnoremap a :normal! x<CR>",
            "|one\ntwo",
            "a",
            "|ne\ntwo",
        ),
    ]);
}

#[test]
fn the_character_a_command_waits_for_is_not_mapped() {
    check(&[
        ("map o dd", "|to go", "fo", "t|o go"),
        ("map a dd", "|one", "ra", "|ane"),
        ("map w dd", "|one two", "diw", "| two"),
        ("nmap 0 x", "|abcdefghijklmnop", "10x", "|klmnop"),
        ("nmap g dd", "|one two", "\"gx\"gp", "n|oe two"),
    ]);
}

#[test]
fn a_longer_mapping_is_waited_for_and_time_ends_the_wait() {
    let mut host = TestHost::new("|one");
    let mut engine = mapped("imap jk <Esc>");
    run(&mut host, &mut engine, "ij");
    assert_eq!(host.marked(), "|one");
    assert!(engine.is_waiting_for_time());
    assert_eq!(engine.waiting_keys(), ['j']);
    engine.time_is_up(&mut host);
    assert_eq!(host.marked(), "j|one");
    assert!(!engine.is_waiting_for_time());
    run(&mut host, &mut engine, "jjk");
    assert_eq!(host.marked(), "j|jone");
    assert_eq!(engine.mode(), Mode::Normal);
    run(&mut host, &mut engine, "ijust<Esc>");
    assert_eq!(host.marked(), "jjus|tjone");

    let mut host = TestHost::new("|one two three four");
    let mut engine = mapped("nmap s dw\nnmap st 3dw");
    run(&mut host, &mut engine, "s");
    engine.time_is_up(&mut host);
    assert_eq!(host.marked(), "|two three four");
    run(&mut host, &mut engine, "sl");
    assert_eq!(host.marked(), "t|hree four");
    run(&mut host, &mut engine, "0st");
    assert_eq!(host.marked(), "|");
}

#[test]
fn leader_mappings_join_the_sequences_of_commands() {
    let mut host = TestHost::new("|one two three");
    let mut engine = mapped("nmap <leader>d daw\nvmap <Leader>d <Esc>\nnmap <leader>fo x");
    run(&mut host, &mut engine, "<Space>");
    let hints = engine.hints(&host);
    let hint = |keys: &str| hints.iter().find(|hint| hint.keys == keys).unwrap();
    assert_eq!(hint("d").label, "daw");
    assert!(hint("f").group);
    run(&mut host, &mut engine, "d");
    assert_eq!(host.marked(), "|two three");
    run(&mut host, &mut engine, "<Space>fo");
    assert_eq!(host.marked(), "|wo three");
    run(&mut host, &mut engine, "<Space>fb<Space>w");
    assert_eq!(host.commands, ["editor.format.bold", "document.checkpoint"]);
    run(&mut host, &mut engine, "v<Space>d");
    assert_eq!(engine.mode(), Mode::Normal);
    assert_eq!(host.marked(), "|wo three");
}

#[test]
fn a_shorter_leader_command_waits_for_a_longer_mapping() {
    let mut host = TestHost::new("|one");
    let mut engine = mapped("nmap <leader>wx x");
    run(&mut host, &mut engine, "<Space>w");
    assert!(engine.is_waiting_for_time());
    engine.time_is_up(&mut host);
    assert_eq!(host.commands, ["document.checkpoint"]);
    run(&mut host, &mut engine, "<Space>wx");
    assert_eq!(host.marked(), "|ne");
}

#[test]
fn a_mapping_is_undone_in_one_step_and_recorded_as_it_was_typed() {
    check(&[
        ("nmap Q dwdw", "|a b c d e", "QQu", "|c d e"),
        ("nmap Q A!<Esc>0", "|one\ntwo", "qqQjq@q", "one!\n|two!"),
        ("imap jj <Esc>", "|one\ntwo", "qqA.jjjq@q", "one.\ntwo|."),
    ]);
}

#[test]
fn commands_of_odist_and_of_the_command_line_can_be_mapped() {
    let mut host = TestHost::new("|foo foo");
    let mut engine =
        mapped("nmap Q <Cmd>editor.format.bold<CR>\nnmap S <cmd>s/o/0/g<cr>\nnmap s /");
    run(&mut host, &mut engine, "QS");
    assert_eq!(host.commands, ["editor.format.bold"]);
    assert_eq!(host.marked(), "|f00 f00");
    run(&mut host, &mut engine, "s");
    assert_eq!(host.searches.len(), 2);
}

#[test]
fn mappings_that_start_themselves_are_stopped() {
    let mut host = TestHost::new("|one");
    let mut engine = mapped("nmap a b\nnmap b a\nimap x yx");
    run(&mut host, &mut engine, "a");
    assert!(host.messages[0].contains("again and again"));
    assert!(engine.is_idle());
    engine = mapped("nmap Q <Nop>");
    run(&mut host, &mut engine, "Q");
    assert_eq!(host.messages.len(), 1);
}

#[test]
fn the_file_is_read_like_a_vimrc() {
    let text = "\" comment\n\n  let mapleader = \",\"\nnnoremap <silent> <leader>q :q<CR>\n:nmap <C-k> gg\n";
    let (mappings, mistakes) = Mappings::read(text, Some(' '));
    assert_eq!(mistakes, []);
    assert_eq!(mappings.leader(), Some(','));
    for written in ["let mapleader=\"\\<Space>\"", "let g:mapleader = ' '"] {
        let (mappings, _) = Mappings::read(written, None);
        assert_eq!(mappings.leader(), Some(' '), "{written}");
    }
}

#[test]
fn mistakes_are_told_with_their_line_and_the_rest_is_used() {
    use MappingProblem::{BadLeader, Incomplete, NotAKey, NotSupported};
    let text = "set number\nnmap Q\nnmap <F5> x\nlet mapleader = \",,\"\nnmap <expr> a b\nnmap a x";
    assert_eq!(
        problems(text),
        [
            (1, NotSupported("set".into())),
            (2, Incomplete),
            (3, NotAKey("<F5>".into())),
            (4, BadLeader),
            (5, NotSupported("<expr>".into())),
        ]
    );
    let (mappings, _) = Mappings::read(text, None);
    assert_ne!(mappings, Mappings::default());
    let without_leader = Mappings::read("nmap <leader>a x", None).1;
    assert_eq!(without_leader.len(), 1);
}

#[test]
fn typed_keys_are_not_lost_when_nothing_is_mapped_to_them() {
    let mut host = TestHost::new("|");
    let mut engine = mapped("imap abc x\nimap ab y\nimap b z");
    for key in parse_keys("iabdaab") {
        press(&mut host, &mut engine, key);
    }
    engine.time_is_up(&mut host);
    assert_eq!(host.marked(), "yday|");
}
