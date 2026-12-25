use parley::FontContext;
use parley::fontique::{
    Blob, Collection, CollectionOptions, FallbackKey, FamilyId, GenericFamily, Language, Script,
    SourceCache,
};
use std::sync::Arc;

pub const BUNDLED_SERIF: &str = "Noto Serif";
pub const BUNDLED_FIXED_WIDTH: &str = "JetBrains Mono";
pub(crate) const BUNDLED_HEBREW: &str = "Noto Serif Hebrew";
pub(crate) const BUNDLED_ARABIC: &str = "Noto Naskh Arabic";
pub(crate) const BUNDLED_SYMBOLS: &str = "Noto Sans Symbols 2";
pub(crate) const BUNDLED_MATH: &str = "Noto Sans Math";
pub(crate) const BUNDLED_EMOJI: &str = "Noto Color Emoji";

pub const BUNDLED_SERIF_FILES: [&[u8]; 4] = [
    include_bytes!("../fonts/NotoSerif-Regular.ttf"),
    include_bytes!("../fonts/NotoSerif-Bold.ttf"),
    include_bytes!("../fonts/NotoSerif-Italic.ttf"),
    include_bytes!("../fonts/NotoSerif-BoldItalic.ttf"),
];

const OTHER_FONT_FILES: [&[u8]; 8] = [
    include_bytes!("../fonts/JetBrainsMono.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../fonts/NotoSerifHebrew-Regular.ttf"),
    include_bytes!("../fonts/NotoSerifHebrew-Bold.ttf"),
    include_bytes!("../fonts/NotoNaskhArabic.ttf"),
    include_bytes!("../fonts/NotoSansSymbols2-Regular.ttf"),
    include_bytes!("../fonts/NotoSansMath-Regular.ttf"),
    include_bytes!("../fonts/NotoColorEmoji.ttf"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontSources {
    Bundled,
    BundledAndSystem,
}

#[derive(Clone)]
pub struct Fonts {
    pub(crate) context: FontContext,
}

impl Fonts {
    pub fn new(sources: FontSources) -> Self {
        let mut collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: sources == FontSources::BundledAndSystem,
        });
        for file in BUNDLED_SERIF_FILES.into_iter().chain(OTHER_FONT_FILES) {
            collection.register_fonts(Blob::new(Arc::new(file)), None);
        }
        prefer(&mut collection, GenericFamily::Serif, BUNDLED_SERIF);
        prefer(
            &mut collection,
            GenericFamily::Monospace,
            BUNDLED_FIXED_WIDTH,
        );
        Self {
            context: FontContext {
                collection,
                source_cache: SourceCache::new_shared(),
            },
        }
    }

    #[must_use]
    pub fn with_emoji_font(mut self, file: Vec<u8>) -> Self {
        let families = self.register(file);
        let collection = &mut self.context.collection;
        collection.set_generic_families(GenericFamily::Emoji, families.into_iter());
        self
    }

    #[must_use]
    pub fn with_font(mut self, file: Vec<u8>) -> Self {
        self.register(file);
        self
    }

    #[must_use]
    pub fn with_fallback_font(mut self, file: Vec<u8>, script: [u8; 4], language: &str) -> Self {
        let families = self.register(file);
        let language = Language::parse(language).ok();
        let key = FallbackKey::new(Script::from_bytes(script), language.as_ref());
        let collection = &mut self.context.collection;
        collection.append_fallbacks(key, families.into_iter());
        self
    }

    pub fn read_every_family(mut self) -> usize {
        let collection = &mut self.context.collection;
        let families: Vec<FamilyId> = collection.family_ids().collect();
        families
            .into_iter()
            .filter(|&family| collection.family(family).is_some())
            .count()
    }

    fn register(&mut self, file: Vec<u8>) -> Vec<FamilyId> {
        let collection = &mut self.context.collection;
        let registered = collection.register_fonts(Blob::new(Arc::new(file)), None);
        registered.into_iter().map(|(family, _)| family).collect()
    }

    pub fn families(&mut self) -> Vec<String> {
        let mut names: Vec<String> = self
            .context
            .collection
            .family_names()
            .map(str::to_owned)
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        names
    }

    pub fn has_family(&mut self, name: &str) -> bool {
        self.context.collection.family_id(name).is_some()
    }
}

fn prefer(collection: &mut Collection, generic: GenericFamily, name: &str) {
    if let Some(family) = collection.family_id(name) {
        collection.set_generic_families(generic, std::iter::once(family));
    }
}
