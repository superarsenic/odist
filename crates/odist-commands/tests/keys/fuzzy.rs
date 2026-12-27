use odist_commands::{COMMANDS, FuzzyMatch, best_matches};
use proptest::prelude::*;

fn found(pattern: &str, text: &str) -> FuzzyMatch {
    FuzzyMatch::of(pattern, text).unwrap()
}

fn best_commands(pattern: &str) -> Vec<&'static str> {
    best_matches(pattern, COMMANDS, |command| command.title)
        .into_iter()
        .map(|(command, _)| command.title)
        .collect()
}

#[test]
fn letters_are_found_in_order_ignoring_case() {
    assert_eq!(found("tgl", "Toggle line numbers").positions, [0, 2, 7]);
    assert_eq!(FuzzyMatch::of("xyz", "Toggle line numbers"), None);
    assert_eq!(FuzzyMatch::of("lt", "Toggle"), None);
    assert_eq!(FuzzyMatch::of("a", ""), None);
    assert_eq!(found("", "anything"), FuzzyMatch::default());
    assert_eq!(found("small caps", "Small caps").positions.len(), 9);
}

#[test]
fn word_starts_and_runs_of_letters_are_preferred() {
    let initials = found("sc", "Small caps");
    assert_eq!(initials.positions, [0, 6]);
    assert!(initials.score > found("sc", "Description").score);
    assert!(found("bold", "Bold").score > found("bold", "Blank old document").score);
    assert_eq!(found("c", "accCaps").positions, [3]);
}

#[test]
fn scores_count_word_starts_and_runs_of_letters() {
    assert_eq!(found("bold", "Bold").score, 31);
    assert_eq!(found("sc", "Small caps").score, 19);
    assert_eq!(found("sc", "Description").score, 7);
    assert_eq!(found("tgl", "Toggle line numbers").score, 18);
}

#[test]
fn a_word_start_is_passed_over_when_the_rest_would_not_be_found() {
    assert_eq!(found("ss", "class set").positions, [3, 4]);
    assert_eq!(found("ts", "lets try").positions, [2, 3]);
}

#[test]
fn titles_in_other_scripts_are_found_by_character() {
    assert_eq!(found("ää", "Pöytä Äiti").positions, [4, 6]);
    assert_eq!(found("гл", "Первая Глава").positions, [7, 8]);
    assert_eq!(found("ΟΔΟΣ", "οδός οδος").positions, [0, 1, 5, 8]);
    assert_eq!(found("ist", "İstanbul").positions, [0, 1, 2]);
    assert_eq!(found("ß", "Straße").positions, [4]);
    assert_eq!(found("世", "你好世界").positions, [2]);
    assert_eq!(found("🎉", "a🎉").positions, [1]);
}

#[test]
fn a_letter_after_a_combining_accent_does_not_start_a_word() {
    assert_eq!(found("a", "e\u{301}a a").positions, [4]);
}

#[test]
fn neighbouring_letters_are_highlighted_together() {
    assert_eq!(found("ab", "a<b").runs(), [0..1, 2..3]);
    assert_eq!(found("bo", "Bold").runs(), vec![0..2]);
    assert!(found("", "Bold").runs().is_empty());
}

#[test]
fn the_palette_finds_commands_by_their_words() {
    assert_eq!(best_commands("go to heading")[0], "Go to heading…");
    assert_eq!(best_commands("rename chapter")[0], "Rename chapter…");
    assert_eq!(best_commands("bold")[0], "Bold");
}

#[test]
fn equal_matches_and_an_empty_pattern_keep_the_order() {
    let all: Vec<&str> = COMMANDS.iter().map(|command| command.title).collect();
    assert_eq!(best_commands(" "), all);
    let names = ["b1", "xb", "b2"];
    let order: Vec<&str> = best_matches("b", names, |name| name)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(order, ["b1", "b2", "xb"]);
}

proptest! {
    #[test]
    fn positions_rise_and_stay_inside_the_text(pattern in "\\PC{0,8}", text in "\\PC{0,30}") {
        if let Some(found) = FuzzyMatch::of(&pattern, &text) {
            prop_assert!(found.positions.is_sorted_by(|a, b| a < b));
            prop_assert!(found.positions.iter().all(|position| *position < text.chars().count()));
            prop_assert_eq!(found.positions.len(), pattern.chars().filter(|key| !key.is_whitespace()).count());
        }
    }

    #[test]
    fn a_text_contains_its_own_letters(text in "\\PC{0,30}") {
        prop_assert!(FuzzyMatch::of(&text, &text).is_some());
    }
}
