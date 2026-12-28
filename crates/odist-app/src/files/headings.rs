use super::project::Project;
use crate::editor::EditorView;
use gpui::{AppContext, Context, Entity, Task};
use odist_core::{ChapterHeadings, Document, ResolvedStyles};
use odist_layout::DocumentLayout;
use odist_store::read_document;
use odist_text::Typesetter;
use odist_workspace::{Cancel, PagesOfChapter, ProjectPath, UnmeasuredChapter};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct ClosedHeadings {
    known: BTreeMap<ProjectPath, Option<ChapterHeadings>>,
    reading: Option<Task<()>>,
    measured: BTreeMap<ProjectPath, Measured>,
    measuring: Option<Measuring>,
}

struct Measured {
    document: Option<Document>,
    project: Option<Arc<[ChapterHeadings]>>,
    pages: PagesOfChapter,
}

struct Measuring {
    cancel: Cancel,
    _work: Task<()>,
}

impl Drop for Measuring {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Measured {
    fn is_of(&self, document: Option<&Document>, project: &Arc<[ChapterHeadings]>) -> bool {
        self.document.as_ref() == document
            && self.project.as_ref().is_none_or(|known| known == project)
    }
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
        for chapter in self.text_chapters().cloned().collect::<Vec<_>>() {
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
        for view in &views {
            view.update(cx, |view, cx| {
                view.show_project_headings(Arc::clone(&headings), cx);
            });
        }
        self.follow_pages(&views, &headings, cx);
    }

    fn follow_pages(
        &mut self,
        views: &[Entity<EditorView>],
        project: &Arc<[ChapterHeadings]>,
        cx: &mut Context<Self>,
    ) {
        let mut shown = views.iter().map(|view| view.read(cx).page().layout());
        if self.page_setup().pageless || !shown.any(DocumentLayout::numbers_project) {
            self.closed_headings.measuring = None;
            return;
        }
        if self.closed_headings.measuring.is_some() {
            return;
        }
        let setup = self.page_setup().clone();
        let mut pages_before = 0;
        let mut numbers = HashMap::new();
        for chapter in self.text_chapters().cloned().collect::<Vec<_>>() {
            let Some(file) = self.path_of(&chapter) else {
                continue;
            };
            let open = self.chapter_at(&file, cx);
            let document = open.map(|open| {
                let view = open.read(cx).view().read(cx);
                view.page().document().clone()
            });
            let measured = self.closed_headings.measured.get(&chapter);
            let Some(measured) = measured.filter(|known| known.is_of(document.as_ref(), project))
            else {
                return self.measure(chapter, file, document, Arc::clone(project), cx);
            };
            for (heading, page) in &measured.pages.headings {
                let number = || setup.number_of_page(pages_before + page);
                numbers.entry(*heading).or_insert_with(number);
            }
            pages_before += measured.pages.count;
        }
        let numbers = Arc::new(numbers);
        for view in views {
            view.update(cx, |view, cx| {
                view.show_project_numbers(Arc::clone(&numbers), cx);
            });
        }
    }

    fn measure(
        &mut self,
        chapter: ProjectPath,
        file: PathBuf,
        document: Option<Document>,
        project: Arc<[ChapterHeadings]>,
        cx: &mut Context<Self>,
    ) {
        let cancel = Cancel::default();
        let name = chapter.title().into();
        let setup = self.page_setup().clone();
        let styles = Arc::clone(self.shared_styles());
        let fonts = self.fonts().clone();
        let measuring = cx.background_spawn({
            let cancel = cancel.clone();
            async move {
                let read = document.clone().or_else(|| read_document(&file).ok());
                let is_list = |read: &Document| read.blocks().any(|node| node.lists_project());
                let lists_project = read.as_ref().is_some_and(is_list);
                let pages = read.and_then(|document| {
                    let chapter = UnmeasuredChapter {
                        document,
                        name,
                        project: Arc::clone(&project),
                        setup,
                        styles,
                        typesetter: Typesetter::new(fonts),
                    };
                    chapter.measure(&cancel)
                });
                Measured {
                    document,
                    project: lists_project.then_some(project),
                    pages: pages.unwrap_or_default(),
                }
            }
        });
        let work = cx.spawn(async move |project, cx| {
            let measured = measuring.await;
            let _ = project.update(cx, |project, cx| {
                project.closed_headings.measuring = None;
                project.closed_headings.measured.insert(chapter, measured);
                project.follow_headings(cx);
            });
        });
        self.closed_headings.measuring = Some(Measuring {
            cancel,
            _work: work,
        });
    }

    fn read_headings(&mut self, unread: Vec<(ProjectPath, PathBuf)>, cx: &mut Context<Self>) {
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
