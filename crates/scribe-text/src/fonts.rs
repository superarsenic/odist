use parley::FontContext;
use parley::fontique::{Blob, Collection, CollectionOptions, GenericFamily, SourceCache};
use std::sync::Arc;

pub const BUNDLED_SERIF: &str = "Noto Serif";
pub const BUNDLED_FIXED_WIDTH: &str = "JetBrains Mono";
pub(crate) const BUNDLED_HEBREW: &str = "Noto Serif Hebrew";
pub(crate) const BUNDLED_ARABIC: &str = "Noto Naskh Arabic";

const FONT_FILES: [&[u8]; 9] = [
    include_bytes!("../fonts/NotoSerif-Regular.ttf"),
    include_bytes!("../fonts/NotoSerif-Bold.ttf"),
    include_bytes!("../fonts/NotoSerif-Italic.ttf"),
    include_bytes!("../fonts/NotoSerif-BoldItalic.ttf"),
    include_bytes!("../fonts/JetBrainsMono.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../fonts/NotoSerifHebrew-Regular.ttf"),
    include_bytes!("../fonts/NotoSerifHebrew-Bold.ttf"),
    include_bytes!("../fonts/NotoNaskhArabic.ttf"),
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
        for file in FONT_FILES {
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
        let collection = &mut self.context.collection;
        let registered = collection.register_fonts(Blob::new(Arc::new(file)), None);
        let families = registered.into_iter().map(|(family, _)| family);
        collection.set_generic_families(GenericFamily::Emoji, families);
        self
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
