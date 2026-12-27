use super::project::Project;
use crate::editor::EditorView;
use gpui::{AppContext, Context, Entity, Task};
use odist_core::{ChapterHeadings, Document, ResolvedStyles};
use odist_store::read_document;
use odist_workspace::ProjectPath;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct ClosedHeadings {
    known: BTreeMap<ProjectPath, Option<ChapterHeadings>>,
    reading: Option<Task<()>>,
}

impl ClosedHeadings {
    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }
}

fn headings_of(
    chapter: &ProjectPath,
    document: &Document,
    styles: &ResolvedStyles,
) -> ChapterHeadings {
    ChapterHeadings::of(document, chapter.title().into(), styles)
}

impl Project {
    pub(super) fn follow_headings(&mut self, cx: &mut Context<Self>) {
        let open = self.open.iter();
        let views: Vec<Entity<EditorView>> = open
            .flat_map(|open| open.chapter.read(cx).views().cloned().collect::<Vec<_>>())
            .filter(|view| view.read(cx).page().layout().lists_project())
            .collect();
        if views.is_empty() {
            return;
        }
        let mut headings = Vec::new();
        let mut unread = Vec::new();
        for chapter in self.chapters().to_vec() {
            let Some(file) = self.path_of(&chapter) else {
                continue;
            };
            if let Some(shown) = self.chapter_at(&file, cx) {
                self.closed_headings.known.remove(&chapter);
                let view = shown.read(cx).view().read(cx);
                let document = view.page().document();
                headings.push(headings_of(&chapter, document, self.resolved_styles()));
            } else if let Some(known) = self.closed_headings.known.get(&chapter) {
                headings.extend(known.clone());
            } else {
                unread.push((chapter, file));
            }
        }
        if !unread.is_empty() {
            return self.read_headings(unread, cx);
        }
        let headings: Arc<[ChapterHeadings]> = headings.into();
        for view in views {
            view.update(cx, |view, cx| {
                view.show_project_headings(Arc::clone(&headings), cx);
            });
        }
    }

    fn read_headings(
        &mut self,
        unread: Vec<(ProjectPath, std::path::PathBuf)>,
        cx: &mut Context<Self>,
    ) {
        if self.closed_headings.reading.is_some() {
            return;
        }
        let styles = Arc::clone(self.shared_styles());
        let reading = cx.background_spawn(async move {
            let read = unread.into_iter().map(|(chapter, file)| {
                let document = read_document(&file).ok();
                let headings = document.map(|read| headings_of(&chapter, &read, &styles));
                (chapter, headings)
            });
            read.collect::<Vec<_>>()
        });
        self.closed_headings.reading = Some(cx.spawn(async move |project, cx| {
            let read = reading.await;
            let _ = project.update(cx, |project, cx| {
                project.closed_headings.reading = None;
                project.closed_headings.known.extend(read);
                project.follow_headings(cx);
            });
        }));
    }
}
