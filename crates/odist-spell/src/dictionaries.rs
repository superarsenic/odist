use spellbook::Dictionary;
use thiserror::Error;

macro_rules! files {
    ($folder:literal, $name:literal) => {
        (
            include_str!(concat!("../dictionaries/", $folder, "/", $name, ".aff")),
            include_str!(concat!("../dictionaries/", $folder, "/", $name, ".dic")),
        )
    };
}

const ENGLISH: &str = include_str!("../dictionaries/en/additions.txt");
const LIKE_AMERICAN: [&str; 3] = ["US", "PH", "PR"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictionaryId {
    AmericanEnglish,
    AustralianEnglish,
    BritishEnglish,
    CanadianEnglish,
}

#[derive(Debug, Error)]
#[error("The dictionary {0:?} cannot be read")]
pub struct DictionaryProblem(pub DictionaryId);

impl DictionaryId {
    pub const ALL: [Self; 4] = [
        Self::AmericanEnglish,
        Self::AustralianEnglish,
        Self::BritishEnglish,
        Self::CanadianEnglish,
    ];

    pub fn for_language(tag: &str) -> Option<Self> {
        let mut parts = tag.split(['-', '_']);
        if !parts.next()?.eq_ignore_ascii_case("en") {
            return None;
        }
        let region = parts.find(|part| part.len() == 2 || part.len() == 3);
        let Some(region) = region.map(str::to_ascii_uppercase) else {
            return Some(Self::AmericanEnglish);
        };
        Some(match region.as_str() {
            "AU" | "NZ" => Self::AustralianEnglish,
            "CA" => Self::CanadianEnglish,
            region if LIKE_AMERICAN.contains(&region) => Self::AmericanEnglish,
            _ => Self::BritishEnglish,
        })
    }

    const fn files(self) -> (&'static str, &'static str) {
        match self {
            Self::AmericanEnglish => files!("en", "US"),
            Self::AustralianEnglish => files!("en", "AU"),
            Self::BritishEnglish => files!("en", "GB"),
            Self::CanadianEnglish => files!("en", "CA"),
        }
    }

    pub(crate) fn additions(self) -> impl Iterator<Item = &'static str> {
        ENGLISH.lines()
    }

    pub(crate) fn load(self) -> Result<Dictionary, DictionaryProblem> {
        let (rules, words) = self.files();
        Dictionary::new(rules, words).map_err(|_| DictionaryProblem(self))
    }
}
