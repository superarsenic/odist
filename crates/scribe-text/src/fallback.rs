use crate::fonts::{
    BUNDLED_ARABIC, BUNDLED_EMOJI, BUNDLED_FIXED_WIDTH, BUNDLED_HEBREW, BUNDLED_MATH,
    BUNDLED_SERIF, BUNDLED_SYMBOLS, Fonts,
};
use crate::graphemes::{Graphemes, as_u32};
use icu_properties::props::{DefaultIgnorableCodePoint, NamedEnumeratedProperty, Script};
use icu_properties::{CodePointMapData, CodePointSetData};
use parley::GenericFamily;
use parley::fontique::{self, Collection, FamilyId, SourceCache};
use scribe_core::OBJECT_CHARACTER;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

pub(crate) const BUNDLED_FAMILIES: [&str; 6] = [
    BUNDLED_SERIF,
    BUNDLED_HEBREW,
    BUNDLED_ARABIC,
    BUNDLED_FIXED_WIDTH,
    BUNDLED_SYMBOLS,
    BUNDLED_MATH,
];
const SYMBOL_FAMILIES: [&str; 6] = [
    "Segoe UI Symbol",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
    "Noto Sans Math",
    "Cambria Math",
    "DejaVu Sans",
];
const SYSTEM_EMOJI: &str = "emoji";
const HAN_LANGUAGES: [&str; 4] = ["zh-CN", "ja", "zh-TW", "ko"];
const MOST_LACKING_IN_A_CHOSEN_FONT: f32 = 0.1;
const PAGE_BITS: u32 = 8;
const WORD_BITS: u32 = 6;

type Page = [u64; 4];

#[derive(Clone, Default)]
struct Coverage {
    pages: HashMap<u32, Page>,
}

impl Coverage {
    fn covers(&mut self, character: char, read: impl FnOnce(Range<u32>) -> Page) -> bool {
        let code = u32::from(character);
        let first = code >> PAGE_BITS << PAGE_BITS;
        let page = self
            .pages
            .entry(first)
            .or_insert_with(|| read(first..first + (1 << PAGE_BITS)));
        is_marked(page, code - first)
    }
}

fn is_marked(page: &Page, place: u32) -> bool {
    page[(place >> WORD_BITS) as usize] >> (place % u64::BITS) & 1 == 1
}

fn mark(page: &mut Page, place: u32) {
    page[(place >> WORD_BITS) as usize] |= 1 << (place % u64::BITS);
}

pub(crate) struct WantedFont<'a> {
    pub(crate) family: &'a str,
    pub(crate) language: Option<&'a str>,
}

#[derive(Clone, Copy, PartialEq)]
struct Group<'a> {
    script: Option<Script>,
    language: Option<&'a str>,
}

struct Lacking<'a> {
    characters: Range<usize>,
    group: Group<'a>,
}

#[derive(Clone)]
pub(crate) struct Fallbacks {
    by_language: Collection,
    bundled: Coverage,
    families: HashMap<FamilyId, Coverage>,
    names: HashMap<FamilyId, Arc<str>>,
    installed: Option<Arc<[FamilyId]>>,
    searched: HashMap<Box<[char]>, Option<FamilyId>>,
}

impl Fallbacks {
    pub(crate) fn new(fonts: &Fonts) -> Self {
        Self {
            by_language: fonts.context.collection.clone(),
            bundled: Coverage::default(),
            families: HashMap::new(),
            names: HashMap::new(),
            installed: None,
            searched: HashMap::new(),
        }
    }

    pub(crate) fn of_each_character<'a>(
        &mut self,
        fonts: &mut Fonts,
        text: &str,
        graphemes: &Graphemes,
        wanted: impl Fn(usize) -> Option<WantedFont<'a>>,
    ) -> Vec<Option<Arc<str>>> {
        let is_lacking = |this: &mut Self, fonts: &mut Fonts, index: usize, character: char| {
            !this.is_bundled(fonts, character)
                && needs_a_glyph(character)
                && wanted(index)
                    .is_some_and(|font| !this.is_in_wanted(fonts, font.family, character))
        };
        let mut every = text.chars().enumerate();
        let needs_a_choice = |this: &mut Self, fonts: &mut Fonts, index, character| {
            is_sign(character) || is_lacking(this, fonts, index, character)
        };
        if !every.any(|(index, character)| needs_a_choice(self, fonts, index, character)) {
            return Vec::new();
        }
        let characters: Vec<char> = text.chars().collect();
        let mut signs = Vec::new();
        let mut lacking = Vec::new();
        let mut start = 0;
        while start < characters.len() {
            let end = graphemes.next(as_u32(start)) as usize;
            if (start..end).any(|index| is_lacking(self, fonts, index, characters[index])) {
                lacking.push(Lacking {
                    group: Group {
                        script: script_of(&characters[start..end]),
                        language: wanted(start).and_then(|font| font.language),
                    },
                    characters: start..end,
                });
            } else if is_sign(characters[start])
                && let Some(font) = wanted(start)
                && !self.is_in_wanted(fonts, font.family, characters[start])
            {
                signs.push(start..end);
            }
            start = end;
        }
        give_symbols_the_script_beside_them(&mut lacking);
        let mut chosen = self.choose(fonts, &characters, &lacking);
        for sign in signs {
            let family = self.family_for_sign(fonts, &characters[sign.clone()]);
            chosen[sign].fill(family);
        }
        chosen
    }

    fn choose(
        &mut self,
        fonts: &mut Fonts,
        characters: &[char],
        lacking: &[Lacking],
    ) -> Vec<Option<Arc<str>>> {
        let mut chosen = vec![None; characters.len()];
        let mut groups: Vec<Group> = Vec::new();
        for grapheme in lacking {
            if !groups.contains(&grapheme.group) {
                groups.push(grapheme.group);
            }
        }
        for group in groups {
            let members: Vec<Range<usize>> = lacking
                .iter()
                .filter(|grapheme| grapheme.group == group)
                .map(|grapheme| grapheme.characters.clone())
                .collect();
            let candidates = self.candidates(fonts, group, characters);
            let common = self.common_family(fonts, &candidates, characters, &members);
            let ordered: Vec<FamilyId> = common.into_iter().chain(candidates).collect();
            for member in members {
                let family = self.family_for(fonts, &ordered, &characters[member.clone()]);
                let name = family.and_then(|family| self.name(fonts, family));
                chosen[member].fill(name);
            }
        }
        chosen
    }

    fn family_for_sign(&mut self, fonts: &mut Fonts, grapheme: &[char]) -> Option<Arc<str>> {
        let collection = &mut fonts.context.collection;
        let families: Vec<FamilyId> = [BUNDLED_MATH]
            .iter()
            .chain(&BUNDLED_FAMILIES)
            .filter_map(|name| collection.family_id(name))
            .collect();
        let mut families = families.into_iter();
        let family = families.find(|family| self.covers_all(fonts, *family, grapheme))?;
        self.name(fonts, family)
    }

    fn candidates(
        &mut self,
        fonts: &mut Fonts,
        group: Group,
        characters: &[char],
    ) -> Vec<FamilyId> {
        let Some(script) = group.script else {
            return self.symbol_families(fonts);
        };
        let mut families = Vec::new();
        let mut add = |found: Vec<FamilyId>| {
            for family in found {
                if !families.contains(&family) {
                    families.push(family);
                }
            }
        };
        if let Some(language) = group.language {
            add(self.preferred(script, language));
        }
        let is_han = script == Script::Han;
        if is_han {
            if characters.iter().any(|&character| is_kana(character)) {
                add(self.preferred(script, "ja"));
            }
            if characters
                .iter()
                .any(|&character| script_of_character(character) == Script::Hangul)
            {
                add(self.preferred(script, "ko"));
            }
        }
        if let Some(script) = fontique_script(script) {
            let collection = &mut fonts.context.collection;
            add(collection.fallback_families(script).collect());
        }
        if is_han {
            for language in HAN_LANGUAGES {
                add(self.preferred(script, language));
            }
        }
        families
    }

    fn preferred(&mut self, script: Script, language: &str) -> Vec<FamilyId> {
        fontique_script(script).map_or_else(Vec::new, |script| {
            self.by_language
                .fallback_families((script, language))
                .collect()
        })
    }

    fn symbol_families(&mut self, fonts: &mut Fonts) -> Vec<FamilyId> {
        let collection = &mut fonts.context.collection;
        SYMBOL_FAMILIES
            .iter()
            .filter_map(|name| collection.family_id(name))
            .collect()
    }

    fn common_family(
        &mut self,
        fonts: &mut Fonts,
        candidates: &[FamilyId],
        characters: &[char],
        members: &[Range<usize>],
    ) -> Option<FamilyId> {
        let mut best = None;
        let mut fewest = members.len();
        for &family in candidates {
            let absent = members
                .iter()
                .filter(|member| !self.covers_all(fonts, family, &characters[(*member).clone()]))
                .count();
            if absent as f32 <= members.len() as f32 * MOST_LACKING_IN_A_CHOSEN_FONT {
                return Some(family);
            }
            if absent < fewest {
                fewest = absent;
                best = Some(family);
            }
        }
        best
    }

    fn family_for(
        &mut self,
        fonts: &mut Fonts,
        candidates: &[FamilyId],
        grapheme: &[char],
    ) -> Option<FamilyId> {
        let base = &grapheme[..grapheme.len().min(1)];
        [grapheme, base].into_iter().find_map(|wanted| {
            candidates
                .iter()
                .copied()
                .find(|&family| self.covers_all(fonts, family, wanted))
                .or_else(|| self.search(fonts, wanted))
        })
    }

    fn search(&mut self, fonts: &mut Fonts, grapheme: &[char]) -> Option<FamilyId> {
        if let Some(known) = self.searched.get(grapheme) {
            return *known;
        }
        let symbols = self.symbol_families(fonts);
        let installed = self.installed(fonts);
        let found = symbols.iter().chain(&*installed).copied().find(|&family| {
            let mut characters = grapheme.iter().copied().filter(|&it| needs_a_glyph(it));
            let has = |character| u32::from(character)..u32::from(character) + 1;
            characters.all(|character| marked_in(fonts, family, has(character)) != Page::default())
        });
        self.searched.insert(grapheme.into(), found);
        found
    }

    fn installed(&mut self, fonts: &mut Fonts) -> Arc<[FamilyId]> {
        let families = self.installed.get_or_insert_with(|| {
            let collection = &mut fonts.context.collection;
            fonts_by_name(collection).into()
        });
        Arc::clone(families)
    }

    fn name(&mut self, fonts: &mut Fonts, family: FamilyId) -> Option<Arc<str>> {
        if let Some(name) = self.names.get(&family) {
            return Some(Arc::clone(name));
        }
        let name: Arc<str> = fonts.context.collection.family_name(family)?.into();
        self.names.insert(family, Arc::clone(&name));
        Some(name)
    }

    fn is_bundled(&mut self, fonts: &mut Fonts, character: char) -> bool {
        character.is_ascii()
            || self.bundled.covers(character, |codes| {
                BUNDLED_FAMILIES
                    .iter()
                    .filter_map(|name| fonts.context.collection.family_id(name))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(|family| marked_in(fonts, family, codes.clone()))
                    .fold(Page::default(), |all, page| {
                        std::array::from_fn(|word| all[word] | page[word])
                    })
            })
    }

    pub(crate) fn has_emoji(&mut self, fonts: &mut Fonts, character: char) -> bool {
        [BUNDLED_EMOJI, SYSTEM_EMOJI]
            .into_iter()
            .any(|family| self.is_in_wanted(fonts, family, character))
    }

    fn is_in_wanted(&mut self, fonts: &mut Fonts, wanted: &str, character: char) -> bool {
        let collection = &mut fonts.context.collection;
        let families: Vec<FamilyId> = match GenericFamily::parse(wanted) {
            Some(generic) => collection.generic_families(generic).collect(),
            None => collection.family_id(wanted).into_iter().collect(),
        };
        families
            .into_iter()
            .any(|family| self.covers(fonts, family, character))
    }

    fn covers_all(&mut self, fonts: &mut Fonts, family: FamilyId, grapheme: &[char]) -> bool {
        grapheme
            .iter()
            .all(|&character| !needs_a_glyph(character) || self.covers(fonts, family, character))
    }

    fn covers(&mut self, fonts: &mut Fonts, family: FamilyId, character: char) -> bool {
        self.families
            .entry(family)
            .or_default()
            .covers(character, |codes| marked_in(fonts, family, codes))
    }
}

fn marked_in(fonts: &mut Fonts, family: FamilyId, codes: Range<u32>) -> Page {
    let context = &mut fonts.context;
    marked_codes(
        &mut context.collection,
        &mut context.source_cache,
        family,
        codes,
    )
    .unwrap_or_default()
}

fn marked_codes(
    collection: &mut Collection,
    sources: &mut SourceCache,
    family: FamilyId,
    codes: Range<u32>,
) -> Option<Page> {
    let family = collection.family(family)?;
    let font = family.default_font()?;
    let data = font.load(Some(sources))?;
    let characters = font.charmap_index().charmap(data.as_ref())?;
    let mut page = Page::default();
    for (place, code) in (0..).zip(codes) {
        if characters.map(code).is_some_and(|glyph| glyph != 0) {
            mark(&mut page, place);
        }
    }
    Some(page)
}

fn fonts_by_name(collection: &mut Collection) -> Vec<FamilyId> {
    let mut names: Vec<String> = collection.family_names().map(str::to_owned).collect();
    names.sort_by_cached_key(|name| (name == BUNDLED_EMOJI, name.clone()));
    names
        .iter()
        .filter_map(|name| collection.family_id(name))
        .collect()
}

fn is_sign(character: char) -> bool {
    matches!(
        character,
        '\u{2190}'..='\u{22FF}' | '\u{27C0}'..='\u{27FF}' | '\u{2900}'..='\u{2AFF}'
    )
}

fn needs_a_glyph(character: char) -> bool {
    !(character.is_whitespace()
        || character.is_control()
        || character == OBJECT_CHARACTER
        || CodePointSetData::new::<DefaultIgnorableCodePoint>().contains(character))
}

fn give_symbols_the_script_beside_them(lacking: &mut [Lacking]) {
    let first = lacking.iter().find_map(|grapheme| grapheme.group.script);
    let mut nearest = first;
    for grapheme in lacking {
        nearest = grapheme.group.script.or(nearest);
        grapheme.group.script = nearest;
    }
}

fn script_of(grapheme: &[char]) -> Option<Script> {
    grapheme
        .iter()
        .map(|&character| script_of_character(character))
        .find(|&script| !matches!(script, Script::Common | Script::Inherited | Script::Unknown))
        .map(|script| match script {
            Script::Hiragana | Script::Katakana | Script::Bopomofo => Script::Han,
            other => other,
        })
}

fn is_kana(character: char) -> bool {
    matches!(
        script_of_character(character),
        Script::Hiragana | Script::Katakana
    )
}

fn script_of_character(character: char) -> Script {
    CodePointMapData::<Script>::new().get(character)
}

fn fontique_script(script: Script) -> Option<fontique::Script> {
    let name = script.short_name().as_bytes();
    <[u8; 4]>::try_from(name)
        .ok()
        .map(fontique::Script::from_bytes)
}
