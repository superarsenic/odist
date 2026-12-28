use odist_spell::{DictionaryId, MOST_SUGGESTIONS, OwnWords, Speller};
use proptest::prelude::*;
use std::sync::LazyLock;

static BRITISH: LazyLock<Speller> = LazyLock::new(|| speller(DictionaryId::BritishEnglish));
static AMERICAN: LazyLock<Speller> = LazyLock::new(|| speller(DictionaryId::AmericanEnglish));

fn speller(id: DictionaryId) -> Speller {
    match Speller::load(id) {
        Ok(speller) => speller,
        Err(problem) => panic!("{problem}"),
    }
}

fn wrong_with(speller: &Speller, text: &str, own: &[&str]) -> Vec<String> {
    let own: OwnWords = own.iter().copied().collect();
    let letters: Vec<char> = text.chars().collect();
    let mistakes = speller.mistakes(text, &own).into_iter();
    mistakes
        .map(|range| letters[range].iter().collect())
        .collect()
}

fn wrong(text: &str) -> Vec<String> {
    wrong_with(&AMERICAN, text, &[])
}

#[test]
fn every_dictionary_loads_and_finds_a_mistake() {
    for id in DictionaryId::ALL {
        let speller = speller(id);
        assert_eq!(speller.id(), id);
        assert_eq!(
            wrong_with(&speller, "I will recieve the letter.", &[]),
            ["recieve"]
        );
    }
}

#[test]
fn a_language_leads_to_its_dictionary() {
    use DictionaryId::{AmericanEnglish, AustralianEnglish, BritishEnglish, CanadianEnglish};
    for (tag, id) in [
        ("en", AmericanEnglish),
        ("en-US", AmericanEnglish),
        ("EN_us", AmericanEnglish),
        ("en-Latn-US", AmericanEnglish),
        ("en-GB", BritishEnglish),
        ("en-IE", BritishEnglish),
        ("en-001", BritishEnglish),
        ("en-AU", AustralianEnglish),
        ("en-NZ", AustralianEnglish),
        ("en-CA", CanadianEnglish),
    ] {
        assert_eq!(DictionaryId::for_language(tag), Some(id), "{tag}");
    }
    for tag in ["", "de", "eng", "fi-FI", "fr-CA"] {
        assert_eq!(DictionaryId::for_language(tag), None, "{tag}");
    }
}

#[test]
fn spellings_differ_between_countries() {
    let text = "The colour of the theater";
    assert_eq!(wrong(text), ["colour"]);
    assert_eq!(wrong_with(&BRITISH, text, &[]), ["theater"]);
}

#[test]
fn offsets_count_letters_and_not_bytes() {
    let text = "Café 🐉 — teh end, wierd";
    let ranges = AMERICAN.mistakes(text, &OwnWords::default());
    assert_eq!(ranges, [9..12, 18..23]);
}

#[test]
fn ordinary_prose_has_no_mistakes() {
    for text in [
        "Don't worry, it’s the king's horse — isn’t it?",
        "A well-known mother-in-law’s twenty-one e-mails.",
        "Dr. Smith, Mrs. Jones etc. came at 3 p.m., i.e. late, e.g. today.",
        "THE LAST DRAGON",
        "The undead lich cast a cantrip from its spellbook at the Halfling's longsword.",
        "Worldbuilding with Wi-Fi in a naïve café.",
        "It was the 3rd of May, 1920s style, H2O.",
        "",
        " \n\t",
    ] {
        assert_eq!(wrong(text), [""; 0], "{text}");
    }
}

#[test]
fn what_is_no_prose_is_left_out() {
    for text in [
        "See https://exampel.org/pagge?x=wrng for more",
        "(www.exampel.org)",
        "Write to jhon.smyth@exampel.org.",
        "#sideqest and #plott",
        r"C:\Usres\boook",
        "Дракон и 龍",
        "snake_caes",
    ] {
        assert_eq!(wrong(text), [""; 0], "{text}");
    }
    assert_eq!(
        wrong("a wrng/rihgt word @ hoome"),
        ["wrng", "rihgt", "hoome"]
    );
}

#[test]
fn only_the_wrong_part_of_a_compound_is_marked() {
    assert_eq!(wrong("a dragon-slayng hero"), ["slayng"]);
    assert_eq!(wrong("the end.Teh start"), ["end.Teh"]);
}

#[test]
fn own_words_are_accepted_in_all_their_forms() {
    let own = ["Strahd", "blorple", "Barovia’s"];
    let text = "Strahd's blorple, Strahd’s Blorple in Barovia";
    assert_eq!(wrong_with(&AMERICAN, text, &own), [""; 0]);
    assert_eq!(
        wrong_with(&AMERICAN, "strahd bloRple", &own),
        ["strahd", "bloRple"]
    );
}

#[test]
fn own_words_are_kept_once_and_can_be_removed() {
    let mut own = OwnWords::default();
    assert!(own.add(" Strahd ") && !own.add("Strahd's") && !own.add("  "));
    assert_eq!(own.iter().collect::<Vec<_>>(), ["Strahd"]);
    assert!(own.remove("Strahd") && !own.remove("Strahd") && own.is_empty());
}

#[test]
fn the_likely_word_is_suggested_first() {
    let none = OwnWords::default();
    for (word, wanted) in [
        ("recieve", "receive"),
        ("teh", "the"),
        ("definately", "definitely"),
        ("tommorow", "tomorrow"),
        ("alot", "a lot"),
        ("Recieve", "Receive"),
    ] {
        let found = AMERICAN.suggestions(word, &none);
        assert_eq!(found.first().map(String::as_str), Some(wanted), "{word}");
        assert!(found.len() <= MOST_SUGGESTIONS);
    }
    assert!(
        AMERICAN
            .suggestions("dont’t", &none)
            .contains(&"don’t".to_owned())
    );
}

#[test]
fn names_of_the_project_are_suggested() {
    let own: OwnWords = ["Strahd", "Barovia"].into_iter().collect();
    let first = |word| AMERICAN.suggestions(word, &own).swap_remove(0);
    assert_eq!(first("Strhad"), "Strahd");
    assert_eq!(first("Barrovia's"), "Barovia's");
    assert_eq!(first("Strahdd’s"), "Strahd’s");
}

#[test]
fn additions_are_missing_in_a_dictionary_and_in_order() {
    let list: Vec<&str> = include_str!("../dictionaries/en/additions.txt")
        .lines()
        .collect();
    let sorted = list
        .windows(2)
        .all(|pair| pair[0].to_lowercase() < pair[1].to_lowercase());
    assert!(sorted);
    let dictionaries = ["US", "GB", "AU", "CA"].map(|name| {
        let file = |ending: &str| {
            let folder = env!("CARGO_MANIFEST_DIR");
            std::fs::read_to_string(format!("{folder}/dictionaries/en/{name}.{ending}")).unwrap()
        };
        spellbook::Dictionary::new(&file("aff"), &file("dic")).unwrap()
    });
    let needless: Vec<&&str> = list
        .iter()
        .filter(|word| dictionaries.iter().all(|one| one.check(word)))
        .collect();
    assert!(needless.is_empty(), "{needless:?}");
}

proptest! {
    #[test]
    fn any_text_can_be_checked(text in "[a-zA-Z'’.#@/_\\-\\\\ é🐉龍0-9\n]{0,80}") {
        let count = text.chars().count();
        let mut end = 0;
        for range in AMERICAN.mistakes(&text, &OwnWords::default()) {
            prop_assert!(range.start >= end && range.start < range.end && range.end <= count);
            end = range.end;
        }
    }
}
