use crate::containers::{with_callout, with_tables};
use crate::host::{TestHost, press};
use crate::motions::chapter;
use crate::tables::{one_table, with_footnotes};
use odist_core::{Content, Document, Node, NodeKind};
use odist_vim::{BACKSPACE, ENTER, ESCAPE, Engine, Host, Mode, control};
use proptest::prelude::*;

const KEYS: &str =
    "hjklwbeWBE0^${}G;,%nN*#HML()gftFTqq@[]'`mdcyiaAIoOvV:/?u~r.x\"123rphsCtB<>$'<,|!+_-SQz=";

fn keys() -> impl Strategy<Value = Vec<char>> {
    let controls = [ESCAPE, ENTER, BACKSPACE]
        .into_iter()
        .chain("oiduvrw".chars().map(control))
        .collect::<Vec<char>>();
    let plain = KEYS.chars().collect::<Vec<char>>();
    let key = prop_oneof![
        8 => prop::sample::select(plain),
        2 => prop::sample::select(controls),
    ];
    prop::collection::vec(key, 1..60)
}

fn hosts() -> impl Strategy<Value = TestHost> {
    let text = "[ab .,!?()\"'\\\\\u{201C}\u{201D}\u{301}\u{1F468}\u{200D}\u{2028}#]{0,14}";
    let texts = prop::collection::vec(text, 1..6);
    prop_oneof![
        6 => texts.prop_map(|lines| TestHost::new(&lines.join("\n"))),
        1 => Just(()).prop_map(|()| with_tables()),
        2 => (1_usize..5).prop_map(|cell| {
            let mut host = one_table();
            host.go_to(cell, 1);
            host
        }),
        1 => Just(()).prop_map(|()| with_footnotes()),
        1 => Just(()).prop_map(|()| with_callout()),
        1 => Just(()).prop_map(|()| TestHost::of(chapter())),
        1 => Just(()).prop_map(|()| {
            let picture = Node::new(NodeKind::Image, Content::Leaf);
            let mut nodes = chapter();
            nodes.insert(2, picture);
            nodes.insert(1, Node::horizontal_line());
            TestHost::of(nodes)
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn no_keys_lead_out_of_the_document(
        mut host in hosts(),
        keys in keys(),
        display_line_length in 1_u32..12,
    ) {
        host.display_line_length = display_line_length;
        let mut engine = Engine::default();
        let original = host.document().clone();
        for key in &keys {
            press(&mut host, &mut engine, *key);
            prop_assert!(host.document().holds_selection(host.selection));
            prop_assert_eq!(host.document().validate(), Ok(()));
            engine.hints(&host);
            if engine.mode() == Mode::Normal {
                prop_assert!(host.selection.is_empty());
            }
        }
        while host.undo().is_some() {}
        prop_assert_eq!(contents(host.document()), contents(&original));
    }
}

fn contents(document: &Document) -> Vec<Node> {
    document.blocks().map(|node| Node::clone(node)).collect()
}
