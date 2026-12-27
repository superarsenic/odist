use crate::ProjectPath;
use odist_core::{Document, Text, edit};
use odist_interchange::{Assets, Picture, assets_used_by};

#[derive(Clone, Debug)]
pub struct ChapterContents {
    pub document: Document,
    pub assets: Assets,
    pub had_changes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingPicture {
    pub chapter: ProjectPath,
    pub description: String,
    pub page: Option<usize>,
}

impl ChapterContents {
    pub fn new(document: Document, assets: Assets) -> Self {
        Self {
            document,
            assets,
            had_changes: false,
        }
    }

    pub fn accepted(document: Document, assets: Assets) -> Self {
        Self {
            had_changes: edit::has_changes(&document),
            document: edit::accepted(&document),
            assets,
        }
    }

    pub(crate) fn without_missing_pictures(mut self, chapter: &ProjectPath) -> CheckedContents {
        let used = assets_used_by(&self.document);
        let missing = used
            .iter()
            .filter(|asset| !self.assets.contains_key(**asset));
        let missing = missing.map(|asset| MissingPicture {
            chapter: chapter.clone(),
            description: description_of(&self.document, asset),
            page: None,
        });
        let missing = missing.collect();
        self.assets.retain(|asset, _| used.contains(asset.as_str()));
        CheckedContents {
            contents: self,
            missing,
        }
    }
}

pub(crate) struct CheckedContents {
    pub(crate) contents: ChapterContents,
    pub(crate) missing: Vec<MissingPicture>,
}

pub(crate) fn description_of(document: &Document, asset: &str) -> String {
    let pictures = document.blocks().flat_map(|node| {
        let runs = node.text().map_or(&[][..], Text::runs).iter();
        let in_text = runs.filter_map(|run| Picture::of_object(run.marks.object.as_deref()?));
        Picture::of_block(node).into_iter().chain(in_text)
    });
    let mut shown = pictures.filter(|picture| picture.asset == asset);
    shown
        .find(|picture| !picture.description.is_empty())
        .map(|picture| picture.description)
        .unwrap_or_default()
}
