#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../support/random_edits.rs"]
mod random_edits;

use proptest::prelude::*;
use random_edits::{choices, mixed_document, random_edit};
use scribe_core::{History, Id};
use scribe_search::{DocumentSearcher, Options, Pattern, TextCounter};

fn searcher_for(source: &str) -> DocumentSearcher {
    let options = Options {
        regular_expression: true,
        ..Options::default()
    };
    let mut searcher = DocumentSearcher::default();
    searcher.set_pattern(Some(Pattern::compile(source, options).unwrap()));
    searcher
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn following_random_edits_gives_the_same_as_starting_afresh(
        choices in choices(),
        goes_back in any::<bool>(),
    ) {
        let mut history = History::new(mixed_document(), Id::generate(), Id::generate());
        let mut searcher = searcher_for("a+b");
        let mut counter = TextCounter::default();
        searcher.update(history.document()).unwrap();
        counter.count(history.document());
        for (step, choice) in choices.iter().enumerate() {
            let entry = if goes_back && step % 3 == 2 {
                history.undo(0).unwrap()
            } else {
                let edit = random_edit(history.document(), choice);
                history.commit(edit).unwrap()
            };
            let Some(entry) = entry else {
                continue;
            };
            let document = history.document();
            searcher.follow(document, &entry.transaction).unwrap();
            let counted = counter.follow(document, &entry.transaction);
            let mut fresh = searcher_for("a+b");
            fresh.update(document).unwrap();
            prop_assert_eq!(searcher.count(), fresh.count());
            for index in 0..=fresh.count() {
                prop_assert_eq!(searcher.match_at(index), fresh.match_at(index));
            }
            for block in document.blocks() {
                prop_assert_eq!(searcher.matches_in(block.id), fresh.matches_in(block.id));
            }
            prop_assert_eq!(counted, TextCounter::default().count(document));
        }
    }
}
