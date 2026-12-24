use crate::host::{TestHost, check, run};
use scribe_core::{Id, Operation, Position, Selection, Transaction, edit};
use scribe_vim::Engine;

#[test]
fn marks_return_to_their_place() {
    check(&[
        ("one\n  t|wo\nthree", "majj`a", "one\n  t|wo\nthree"),
        ("one\n  t|wo\nthree", "maj'a", "one\n  |two\nthree"),
        ("|one two", "maw`b", "one |two"),
        ("|one two three", "wmbwv`b<Esc>``", "one two |three"),
        ("|one two", "vwma<Esc>0`a", "one |two"),
    ]);
    let mut host = TestHost::new("|one");
    run(&mut host, &mut Engine::default(), "`q");
    assert_eq!(host.messages, ["Mark not set"]);
}

#[test]
fn marks_belong_to_their_chapter() {
    let mut host = TestHost::new("one |two");
    let mut engine = Engine::default();
    let first = Id::generate();
    engine.show_document(first);
    run(&mut host, &mut engine, "ma0");
    engine.show_document(Id::generate());
    assert_eq!(run(&mut host, &mut engine, "`a"), "|one two");
    engine.show_document(first);
    assert_eq!(run(&mut host, &mut engine, "`a"), "one |two");
}

#[test]
fn the_jump_list_goes_back_and_forward_through_places_left_by_jumps() {
    check(&[
        ("|a\nb\nc\nd", "G<C-o>", "|a\nb\nc\nd"),
        ("|a\nb\nc\nd", "G<C-o><C-i>", "a\nb\nc\n|d"),
        ("|a\nb\nc\nd", "2GGgg<C-o><C-o>", "a\n|b\nc\nd"),
        ("|a\nb\nc\nd", "2G3GG2<C-o>", "a\n|b\nc\nd"),
        ("|a\nb\nc\nd", "2G3GG9<C-o>9<C-i>", "a\nb\nc\n|d"),
        ("|a\nb\nc\nd", "jj<C-o>", "a\nb\n|c\nd"),
        ("|a\nb\nc\nd", ":3<CR>''", "|a\nb\nc\nd"),
        ("|a\nb\nc\nd", "G''''", "a\nb\nc\n|d"),
    ]);
}

#[test]
fn a_place_left_by_the_application_is_a_jump() {
    let mut host = TestHost::new("|one\ntwo");
    let mut engine = Engine::default();
    engine.remember_place(&mut host);
    host.go_to(1, 2);
    assert_eq!(run(&mut host, &mut engine, "``"), "|one\ntwo");
}

#[test]
fn places_follow_edits_made_outside_vim() {
    let mut host = TestHost::new("one t|wo\nthree");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "maG");
    let start = Selection::at(host.at(0, 0));
    host.edit(&mut engine, |document| {
        edit::insert_text(document, start, "new ")
    });
    assert_eq!(run(&mut host, &mut engine, "`a"), "new one t|wo\nthree");
    assert_eq!(run(&mut host, &mut engine, "uG`a"), "one t|wo\nthree");
    assert_eq!(
        run(&mut host, &mut engine, "<C-r>gg0`a"),
        "new one t|wo\nthree"
    );
}

#[test]
fn the_last_visual_selection_follows_edits() {
    let mut host = TestHost::new("one\ntwo\n|three\nfour");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "V:<Esc>gg");
    let start = Selection::at(host.at(0, 0));
    host.edit(&mut engine, |document| {
        edit::insert_text(document, start, "a\nb\n")
    });
    assert_eq!(
        run(&mut host, &mut engine, ":'<<CR>"),
        "a\nb\none\ntwo\n|three\nfour"
    );
}

#[test]
fn marks_go_along_when_paragraphs_with_the_same_text_move() {
    let mut host = TestHost::new("same\nsa|me\nend");
    let mut engine = Engine::default();
    run(&mut host, &mut engine, "magg");
    let first = host.document().block_at(0).unwrap().clone();
    let second = host.document().block_at(1).unwrap().clone();
    let marked = second.id;
    let selection = host.selection;
    host.edit(&mut engine, |_| {
        let moving = Transaction::new(vec![
            Operation::RemoveNode {
                after: Some(first.id),
                node: second.clone(),
            },
            Operation::RemoveNode {
                after: None,
                node: first.clone(),
            },
            Operation::InsertNode {
                after: None,
                node: second.clone(),
            },
            Operation::InsertNode {
                after: Some(second.id),
                node: first.clone(),
            },
        ]);
        Transaction {
            selection_before: Some(selection),
            selection_after: Some(selection),
            ..moving
        }
    });
    assert_eq!(host.document().block_at(0).unwrap().id, marked);
    run(&mut host, &mut engine, "G`a");
    assert_eq!(host.selection.caret, Position::new(marked, 2));
}
