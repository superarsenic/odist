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
fn every_dictionary_knows_its_language_and_finds_a_mistake() {
    use DictionaryId as Id;
    for id in Id::ALL {
        let (text, unknown, wanted) = match id {
            Id::AmericanEnglish
            | Id::AustralianEnglish
            | Id::BritishEnglish
            | Id::CanadianEnglish => ("I will recieve the letter.", "recieve", "receive"),
            Id::AmericanSpanish
            | Id::ArgentineSpanish
            | Id::EuropeanSpanish
            | Id::MexicanSpanish => (
                "¿Dónde están los niños? Dámelo, tambien mañana.",
                "tambien",
                "también",
            ),
            Id::AustrianGerman | Id::German | Id::SwissGerman => (
                "Das schöne Schlossgespenst schlief im Bett, nähmlich tagsüber.",
                "nähmlich",
                "nämlich",
            ),
            Id::BrazilianPortuguese | Id::EuropeanPortuguese => (
                "A menina não disse-me nada; o coracao dela é grande.",
                "coracao",
                "coração",
            ),
            Id::Dutch => (
                "De foto's van 's avonds zijn mooi, de zonnebloem is geel en zeeker groot.",
                "zeeker",
                "zeker",
            ),
            Id::French => (
                "L’homme d’aujourd’hui a-t-il vu la maisson ? Qu'est-ce que c'est ?",
                "maisson",
                "maison",
            ),
            Id::Italian => (
                "L’uomo dell'anno è in città perchè possiede una casa.",
                "perchè",
                "perché",
            ),
            Id::Polish => ("Żółty dom i ksiązka leżą tutaj.", "ksiązka", "książka"),
            Id::Romanian => (
                "Într-o zi s-a dus la scoala din oraș și n-a mai venit.",
                "scoala",
                "școala",
            ),
            Id::Russian => (
                "Кто-нибудь по-русски сказал: «Ёлка, превет!»",
                "превет",
                "привет",
            ),
            Id::Ukrainian => ("Її м’яч і чиясь п'ята книга, превіт!", "превіт", "привіт"),
        };
        let speller = speller(id);
        assert_eq!(speller.id(), id);
        assert_eq!(wrong_with(&speller, text, &[]), [unknown], "{id:?}");
        let suggestions = speller.suggestions(unknown, &OwnWords::default());
        assert!(
            suggestions.iter().any(|one| one == wanted),
            "{suggestions:?}"
        );
    }
}

#[test]
fn a_language_leads_to_its_dictionary() {
    use DictionaryId as Id;
    for (tags, id) in [
        ("en en-US EN_us en-Latn-US en-PH", Id::AmericanEnglish),
        ("en-GB en-IE en-001", Id::BritishEnglish),
        ("en-AU en-NZ", Id::AustralianEnglish),
        ("en-CA", Id::CanadianEnglish),
        ("es es-ES", Id::EuropeanSpanish),
        ("es-MX es-CO es-419", Id::MexicanSpanish),
        ("es-AR es-UY", Id::ArgentineSpanish),
        ("es-US", Id::AmericanSpanish),
        ("de de-DE de-LU", Id::German),
        ("de-AT", Id::AustrianGerman),
        ("de-CH de-LI", Id::SwissGerman),
        ("pt pt-BR", Id::BrazilianPortuguese),
        ("pt-PT pt-AO", Id::EuropeanPortuguese),
        ("nl nl-BE", Id::Dutch),
        ("fr fr-CA", Id::French),
        ("it it-CH", Id::Italian),
        ("pl", Id::Polish),
        ("ro ro-MD", Id::Romanian),
        ("ru ru-UA", Id::Russian),
        ("uk uk-UA", Id::Ukrainian),
    ] {
        for tag in tags.split(' ') {
            assert_eq!(DictionaryId::for_language(tag), Some(id), "{tag}");
        }
    }
    for tag in ["", "deu", "eng", "fi-FI", "el"] {
        assert_eq!(DictionaryId::for_language(tag), None, "{tag}");
    }
}

#[test]
fn regions_spell_differently() {
    let german = |id, text| wrong_with(&speller(id), text, &[]);
    assert_eq!(german(DictionaryId::German, "Die Strasse"), ["Strasse"]);
    assert_eq!(german(DictionaryId::SwissGerman, "Die Straße"), ["Straße"]);
    assert_eq!(german(DictionaryId::SwissGerman, "Die Strasse"), [""; 0]);
}

#[test]
fn own_words_are_known_behind_an_apostrophe() {
    let french = speller(DictionaryId::French);
    let text = "Le château d’Ulfgar, l’UNESCO et l'Ulfgarr";
    assert_eq!(wrong_with(&french, text, &["Ulfgar"]), ["l'Ulfgarr"]);
}

#[test]
fn words_in_another_script_are_left_alone() {
    let russian = speller(DictionaryId::Russian);
    assert_eq!(wrong_with(&russian, "Слово wierd здесь", &[]), [""; 0]);
    assert_eq!(wrong("The word превет is here"), [""; 0]);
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
        "Push Ctrl+Shift+Dwn, then (Strg+Alt+P).",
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
