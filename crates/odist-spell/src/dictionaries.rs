use flate2::read::GzDecoder;
use spellbook::Dictionary;
use std::collections::HashSet;
use std::io::{self, Read};
use thiserror::Error;

macro_rules! file {
    ($path:literal) => {
        include_bytes!(concat!("../dictionaries/", $path, ".gz"))
    };
}

const ENGLISH_ADDITIONS: &str = include_str!("../dictionaries/en/additions.txt");
const ITALIAN_ADDITIONS: &str = include_str!("../dictionaries/it/additions.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictionaryId {
    AmericanEnglish,
    AustralianEnglish,
    BritishEnglish,
    CanadianEnglish,
    AmericanSpanish,
    ArgentineSpanish,
    EuropeanSpanish,
    MexicanSpanish,
    AustrianGerman,
    German,
    SwissGerman,
    BrazilianPortuguese,
    EuropeanPortuguese,
    Dutch,
    French,
    Italian,
    Polish,
    Romanian,
    Russian,
    Ukrainian,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Script {
    Cyrillic,
    Latin,
}

#[derive(Debug, Error)]
#[error("The dictionary {0:?} cannot be read")]
pub struct DictionaryProblem(pub DictionaryId);

struct Files {
    rules: &'static [u8],
    words: &'static [u8],
    changes: Option<&'static [u8]>,
}

impl Files {
    const fn new(rules: &'static [u8], words: &'static [u8]) -> Self {
        Self {
            rules,
            words,
            changes: None,
        }
    }

    const fn changed(rules: &'static [u8], words: &'static [u8], changes: &'static [u8]) -> Self {
        Self {
            rules,
            words,
            changes: Some(changes),
        }
    }
}

impl DictionaryId {
    pub const ALL: [Self; 20] = [
        Self::AmericanEnglish,
        Self::AustralianEnglish,
        Self::BritishEnglish,
        Self::CanadianEnglish,
        Self::AmericanSpanish,
        Self::ArgentineSpanish,
        Self::EuropeanSpanish,
        Self::MexicanSpanish,
        Self::AustrianGerman,
        Self::German,
        Self::SwissGerman,
        Self::BrazilianPortuguese,
        Self::EuropeanPortuguese,
        Self::Dutch,
        Self::French,
        Self::Italian,
        Self::Polish,
        Self::Romanian,
        Self::Russian,
        Self::Ukrainian,
    ];

    pub fn for_language(tag: &str) -> Option<Self> {
        let mut parts = tag.split(['-', '_']);
        let language = parts.next()?.to_ascii_lowercase();
        let region = parts.find(|part| part.len() == 2 || part.len() == 3);
        let region = region.map(str::to_ascii_uppercase).unwrap_or_default();
        Some(match (language.as_str(), region.as_str()) {
            ("en", "" | "US" | "PH" | "PR") => Self::AmericanEnglish,
            ("en", "AU" | "NZ") => Self::AustralianEnglish,
            ("en", "CA") => Self::CanadianEnglish,
            ("en", _) => Self::BritishEnglish,
            ("es", "" | "ES" | "EA" | "IC" | "GQ" | "PH") => Self::EuropeanSpanish,
            ("es", "US" | "PR") => Self::AmericanSpanish,
            ("es", "AR" | "UY" | "PY") => Self::ArgentineSpanish,
            ("es", _) => Self::MexicanSpanish,
            ("de", "AT") => Self::AustrianGerman,
            ("de", "CH" | "LI") => Self::SwissGerman,
            ("de", _) => Self::German,
            ("pt", "" | "BR") => Self::BrazilianPortuguese,
            ("pt", _) => Self::EuropeanPortuguese,
            ("nl", _) => Self::Dutch,
            ("fr", _) => Self::French,
            ("it", _) => Self::Italian,
            ("pl", _) => Self::Polish,
            ("ro", _) => Self::Romanian,
            ("ru", _) => Self::Russian,
            ("uk", _) => Self::Ukrainian,
            _ => return None,
        })
    }

    const fn files(self) -> Files {
        const ENGLISH: &[u8] = file!("en/US.dic");
        const SPANISH: &[u8] = file!("es/ES.dic");
        const GERMAN: &[u8] = file!("de/DE.dic");
        match self {
            Self::AmericanEnglish => Files::new(file!("en/US.aff"), ENGLISH),
            Self::AustralianEnglish => {
                Files::changed(file!("en/AU.aff"), ENGLISH, file!("en/AU.changes"))
            }
            Self::BritishEnglish => {
                Files::changed(file!("en/GB.aff"), ENGLISH, file!("en/GB.changes"))
            }
            Self::CanadianEnglish => {
                Files::changed(file!("en/CA.aff"), ENGLISH, file!("en/CA.changes"))
            }
            Self::EuropeanSpanish => Files::new(file!("es/ES.aff"), SPANISH),
            Self::AmericanSpanish => {
                Files::changed(file!("es/US.aff"), SPANISH, file!("es/US.changes"))
            }
            Self::ArgentineSpanish => {
                Files::changed(file!("es/AR.aff"), SPANISH, file!("es/AR.changes"))
            }
            Self::MexicanSpanish => {
                Files::changed(file!("es/MX.aff"), SPANISH, file!("es/MX.changes"))
            }
            Self::German => Files::new(file!("de/DE.aff"), GERMAN),
            Self::AustrianGerman => {
                Files::changed(file!("de/AT.aff"), GERMAN, file!("de/AT.changes"))
            }
            Self::SwissGerman => Files::changed(file!("de/CH.aff"), GERMAN, file!("de/CH.changes")),
            Self::BrazilianPortuguese => Files::new(file!("pt-BR/BR.aff"), file!("pt-BR/BR.dic")),
            Self::EuropeanPortuguese => Files::new(file!("pt-PT/PT.aff"), file!("pt-PT/PT.dic")),
            Self::Dutch => Files::new(file!("nl/NL.aff"), file!("nl/NL.dic")),
            Self::French => Files::new(file!("fr/FR.aff"), file!("fr/FR.dic")),
            Self::Italian => Files::new(file!("it/IT.aff"), file!("it/IT.dic")),
            Self::Polish => Files::new(file!("pl/PL.aff"), file!("pl/PL.dic")),
            Self::Romanian => Files::new(file!("ro/RO.aff"), file!("ro/RO.dic")),
            Self::Russian => Files::new(file!("ru/RU.aff"), file!("ru/RU.dic")),
            Self::Ukrainian => Files::new(file!("uk/UK.aff"), file!("uk/UK.dic")),
        }
    }

    pub(crate) const fn is_english(self) -> bool {
        matches!(
            self,
            Self::AmericanEnglish
                | Self::AustralianEnglish
                | Self::BritishEnglish
                | Self::CanadianEnglish
        )
    }

    pub(crate) const fn joins_with_apostrophe(self) -> bool {
        matches!(self, Self::French | Self::Italian)
    }

    pub(crate) const fn script(self) -> Script {
        match self {
            Self::Russian | Self::Ukrainian => Script::Cyrillic,
            _ => Script::Latin,
        }
    }

    pub(crate) fn additions(self) -> impl Iterator<Item = &'static str> {
        let additions = match self {
            Self::Italian => ITALIAN_ADDITIONS,
            id if id.is_english() => ENGLISH_ADDITIONS,
            _ => "",
        };
        additions.lines()
    }

    pub(crate) fn load(self) -> Result<Dictionary, DictionaryProblem> {
        let files = self.files();
        let unpack = |file| unpacked(file).map_err(|_| DictionaryProblem(self));
        let rules = unpack(files.rules)?;
        let mut words = unpack(files.words)?;
        if let Some(changes) = files.changes {
            words = with_changes(&words, &unpack(changes)?);
        }
        Dictionary::new(&rules, &words).map_err(|_| DictionaryProblem(self))
    }
}

fn unpacked(file: &[u8]) -> io::Result<String> {
    let mut text = String::new();
    GzDecoder::new(file).read_to_string(&mut text)?;
    Ok(text)
}

fn with_changes(words: &str, changes: &str) -> String {
    let removed = changes.lines().filter_map(|line| line.strip_prefix('-'));
    let removed: HashSet<&str> = removed.collect();
    let added = changes.lines().filter_map(|line| line.strip_prefix('+'));
    let kept = words.lines().filter(|line| !removed.contains(line));
    let mut changed = String::with_capacity(words.len() + changes.len());
    for line in kept.chain(added) {
        changed.push_str(line);
        changed.push('\n');
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_remove_and_add_words() {
        let changed = with_changes("3\ncolor\nhouse\ntheater\n", "-color\n-theater\n+colour\n");
        assert_eq!(changed, "3\nhouse\ncolour\n");
    }

    #[test]
    fn additions_are_missing_in_a_dictionary_and_in_order() {
        let list: Vec<&str> = ENGLISH_ADDITIONS.lines().collect();
        let sorted = list
            .windows(2)
            .all(|pair| pair[0].to_lowercase() < pair[1].to_lowercase());
        assert!(sorted);
        let english = DictionaryId::ALL.into_iter().filter(|id| id.is_english());
        let english: Vec<Dictionary> = english.map(|id| id.load().unwrap()).collect();
        let needless: Vec<&&str> = list
            .iter()
            .filter(|word| english.iter().all(|one| one.check(word)))
            .collect();
        assert!(needless.is_empty(), "{needless:?}");
    }
}
