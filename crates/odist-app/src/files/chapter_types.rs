use super::project::Project;
use odist_store::{ChapterType, chapter_type};
use odist_workspace::ProjectPath;
use std::collections::BTreeMap;
use std::path::Path;

pub(super) type OtherTypes = BTreeMap<ProjectPath, String>;

pub(super) fn other_types(folder: &Path, chapters: &[ProjectPath]) -> OtherTypes {
    let types = chapters.iter().filter_map(|chapter| {
        match chapter_type(&chapter.inside(folder)).unwrap_or_default() {
            ChapterType::Text => None,
            ChapterType::Other(name) => Some((chapter.clone(), name)),
        }
    });
    types.collect()
}

impl Project {
    pub fn other_type_of(&self, chapter: &ProjectPath) -> Option<&str> {
        self.other_types.get(chapter).map(String::as_str)
    }

    pub fn text_chapters(&self) -> impl Iterator<Item = &ProjectPath> {
        let chapters = self.chapters().iter();
        chapters.filter(|chapter| self.other_type_of(chapter).is_none())
    }
}
