use super::notice::Refusal;
use super::page::Page;
use super::view::EditorView;
use gpui::Context;
use odist_core::edit::{self, ContentsSetting};
use odist_core::{ChapterHeadings, Id};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContentsCommand {
    Insert,
    Project,
    ChapterTitles,
    PageNumbers,
    MoreLevels,
    FewerLevels,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentsValues {
    pub levels: u8,
    pub of_project: bool,
    pub chapter_titles: bool,
    pub page_numbers: bool,
}

impl Page {
    pub fn contents_values(&self) -> Option<ContentsValues> {
        let id = edit::contents_at(self.document(), self.selection())?;
        let node = self.document().node(id)?;
        Some(ContentsValues {
            levels: node.contents_levels(),
            of_project: node.lists_project(),
            chapter_titles: node.lists_chapter_titles(),
            page_numbers: node.shows_page_numbers(),
        })
    }

    pub fn set_contents(&mut self, setting: ContentsSetting) -> Result<(), Refusal> {
        self.commit(edit::set_contents(
            self.document(),
            self.selection(),
            setting,
        ))
    }

    pub(super) fn run_on_contents(&mut self, command: ContentsCommand) -> Result<(), Refusal> {
        if command == ContentsCommand::Insert {
            let styles = self.styles();
            let edit = edit::insert_contents(self.document(), self.selection(), &|style| {
                styles.is_followed_by_body(style)
            });
            return self.commit(edit);
        }
        let Some(values) = self.contents_values() else {
            return Ok(());
        };
        self.set_contents(match command {
            ContentsCommand::Project => ContentsSetting::OfProject(!values.of_project),
            ContentsCommand::ChapterTitles => {
                ContentsSetting::ChapterTitles(!values.chapter_titles)
            }
            ContentsCommand::PageNumbers => ContentsSetting::PageNumbers(!values.page_numbers),
            ContentsCommand::MoreLevels => ContentsSetting::Levels(values.levels + 1),
            ContentsCommand::FewerLevels => ContentsSetting::Levels(values.levels - 1),
            ContentsCommand::Insert | ContentsCommand::Open => return Ok(()),
        })
    }
}

impl EditorView {
    pub fn show_project_numbers(
        &mut self,
        numbers: Arc<HashMap<(Id, Id), String>>,
        cx: &mut Context<Self>,
    ) {
        if self.page_mut().layout_mut().show_project_numbers(numbers) {
            cx.notify();
        }
    }

    pub fn show_project_headings(
        &mut self,
        headings: Arc<[ChapterHeadings]>,
        cx: &mut Context<Self>,
    ) {
        if self.page_mut().layout_mut().show_project_headings(headings) {
            cx.notify();
        }
    }
}
