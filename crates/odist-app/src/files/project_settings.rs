use super::mailbox::Sender;
use odist_core::edit::is_extension_value;
use odist_core::style::Styles;
use odist_core::{PageSetup, ResolvedStyles, StyleSheet};
use odist_spell::OwnWords;
use odist_store::{
    PROJECT_FILE_NAME, ProjectFile, ProjectPace, ProjectStore, Settings, SettingsKind, StoreError,
};
use odist_workspace::ChapterOrder;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const STYLES: &str = "styles";
const PAGE_SETUP: &str = "pageSetup";
const LANGUAGE: &str = "language";
const DICTIONARY: &str = "dictionary";
const CHAPTER_ORDER: &str = "chapterOrder";

#[derive(Clone)]
pub struct ProjectLook {
    written: Arc<Styles>,
    pub styles: Arc<ResolvedStyles>,
    pub setup: PageSetup,
    pub language: Option<String>,
    pub own_words: OwnWords,
}

impl Default for ProjectLook {
    fn default() -> Self {
        Self::of(Styles::default(), PageSetup::default())
    }
}

impl ProjectLook {
    fn of(written: Styles, setup: PageSetup) -> Self {
        Self {
            styles: Arc::clone(StyleSheet::new(written.clone()).resolved()),
            written: Arc::new(written),
            setup,
            language: None,
            own_words: OwnWords::default(),
        }
    }

    pub fn change_styles(&mut self, change: impl FnOnce(&mut Styles)) -> Option<Styles> {
        let mut changed = Styles::clone(&self.written);
        change(&mut changed);
        (changed != *self.written).then(|| {
            let former = std::mem::take(self);
            *self = Self {
                language: former.language,
                own_words: former.own_words,
                ..Self::of(changed, former.setup)
            };
            Styles::clone(&former.written)
        })
    }

    pub fn shared_written(&self) -> Arc<Styles> {
        Arc::clone(&self.written)
    }

    pub fn written(&self) -> &Styles {
        &self.written
    }

    pub fn follow(&mut self, settings: &Settings) -> bool {
        let written = styles_in(settings);
        let setup = settings
            .get(PAGE_SETUP)
            .map(PageSetup::from_json)
            .unwrap_or_default();
        let language = language_in(settings);
        let own_words = own_words_in(settings);
        let has_other_styles = written != *self.written;
        let is_changed = has_other_styles
            || setup != self.setup
            || language != self.language
            || own_words != self.own_words;
        if has_other_styles {
            *self = Self::of(written, setup.clone());
        }
        self.setup = setup;
        self.language = language;
        self.own_words = own_words;
        is_changed
    }
}

fn styles_in(settings: &Settings) -> Styles {
    match settings.get(STYLES) {
        Some(styles) => Styles::from_json(styles),
        None => Styles::from_settings(settings),
    }
}

fn language_in(settings: &Settings) -> Option<String> {
    let tag = settings.get(LANGUAGE)?.as_str()?;
    (!tag.is_empty()).then(|| tag.to_owned())
}

fn own_words_in(settings: &Settings) -> OwnWords {
    let words = settings.get(DICTIONARY).and_then(Value::as_array);
    let words = words.into_iter().flatten();
    words.filter_map(Value::as_str).collect()
}

#[derive(Clone)]
pub struct SettingsPlace {
    pub folder: PathBuf,
    pub work_folder: PathBuf,
    pub bell: Sender<()>,
}

impl SettingsPlace {
    fn path(&self) -> PathBuf {
        self.folder.join(PROJECT_FILE_NAME)
    }

    fn keep(&self, file: ProjectFile) -> Result<ProjectStore, StoreError> {
        let bell = self.bell.clone();
        ProjectStore::new(file, ProjectPace::default(), move || bell.send(()))
    }

    pub fn open(&self) -> Result<Option<ProjectStore>, StoreError> {
        match ProjectFile::open(&self.path(), &self.work_folder, SettingsKind::Project) {
            Ok(file) => self.keep(file).map(Some),
            Err(StoreError::Missing) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn create(&self) -> Result<ProjectStore, StoreError> {
        let path = self.path();
        let (work_folder, kind) = (&self.work_folder, SettingsKind::Project);
        let file = match ProjectFile::create(&path, work_folder, &Settings::new(), kind) {
            Err(StoreError::AlreadyExists) => ProjectFile::open(&path, work_folder, kind),
            created => created,
        };
        self.keep(file?)
    }
}

pub fn keep_setup(store: &ProjectStore, setup: &PageSetup) {
    if *setup == PageSetup::default() {
        store.remove(PAGE_SETUP);
    } else {
        store.set(PAGE_SETUP, setup.to_json());
    }
}

pub fn keep_language(store: &ProjectStore, tag: &str) {
    store.set(LANGUAGE, tag.into());
}

pub fn keep_words(store: &ProjectStore, words: &OwnWords) {
    if words.is_empty() {
        store.remove(DICTIONARY);
    } else {
        store.set(DICTIONARY, words.iter().collect::<Vec<_>>().into());
    }
}

pub fn chapter_order(settings: &Settings) -> ChapterOrder {
    let order = settings.get(CHAPTER_ORDER);
    order.map(ChapterOrder::from_json).unwrap_or_default()
}

pub fn keep_chapter_order(store: &ProjectStore, order: &ChapterOrder) {
    if order.is_empty() {
        store.remove(CHAPTER_ORDER);
    } else {
        store.set(CHAPTER_ORDER, order.to_json());
    }
}

pub fn extension_values(settings: &Settings) -> Settings {
    let mut values = settings.clone();
    values.retain(|name, _| is_extension_value(name));
    values
}

pub fn keep_styles(store: &ProjectStore, former: &Styles, styles: &Styles) {
    let is_in_one_piece = store.setting(STYLES).is_some();
    let former = if is_in_one_piece {
        Styles::default().to_settings()
    } else {
        former.to_settings()
    };
    let wanted = styles.to_settings();
    for key in former.keys().filter(|key| !wanted.contains_key(*key)) {
        store.remove(key);
    }
    for (key, value) in wanted {
        if former.get(&key) != Some(&value) {
            store.set(&key, value);
        }
    }
    if is_in_one_piece {
        store.remove(STYLES);
    }
}

pub fn close(store: ProjectStore, folder: &Path) {
    if let Err(error) = store.close() {
        eprintln!(
            "The settings of {} are not in their file yet: {error}",
            folder.display()
        );
    }
}
