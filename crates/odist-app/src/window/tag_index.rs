use super::chapter_index::{ChapterIndex, Gathered};
use crate::editor::KnownTags;
use gpui::App;
use odist_core::{Document, TagCount, count_tags, tag_key};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

pub type TagIndex = ChapterIndex<AllTags>;

#[derive(Default)]
pub struct AllTags(Arc<[TagCount]>);

impl Gathered for AllTags {
    type Part = Vec<TagCount>;

    fn read(document: &Document) -> Self::Part {
        count_tags(document)
    }

    fn gather<'a>(&mut self, parts: impl Iterator<Item = (&'a Path, &'a Self::Part)>) -> bool {
        let all = joined(parts.flat_map(|(_, tags)| tags));
        let is_other = *all != *self.0;
        if is_other {
            self.0 = all;
        }
        is_other
    }

    fn publish(&self, cx: &mut App) {
        cx.set_global(KnownTags(Arc::clone(&self.0)));
    }
}

fn joined<'a>(tags: impl Iterator<Item = &'a TagCount>) -> Arc<[TagCount]> {
    let mut all: BTreeMap<String, TagCount> = BTreeMap::new();
    for tag in tags {
        let known = all.entry(tag_key(&tag.name)).or_insert_with(|| TagCount {
            name: tag.name.clone(),
            count: 0,
        });
        known.count += tag.count;
        if tag.name < known.name {
            known.name = tag.name.clone();
        }
    }
    all.into_values().collect()
}

impl TagIndex {
    pub fn all(&self) -> &Arc<[TagCount]> {
        &self.kept().0
    }
}
