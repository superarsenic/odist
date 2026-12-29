use super::project::{Project, ProjectEvent};
use gpui::{App, AppContext, Context, Task, Window};
use odist_core::{Document, Id, Position, ResolvedStyles, Selection};
use odist_store::read_document;
use odist_workspace::{ChapterOutline, ProjectPath, ProjectPlace};
use std::path::PathBuf;
use std::sync::Arc;

pub struct Outlines {
    pub open: Vec<ChapterOutline>,
    pub closed: Task<Vec<ChapterOutline>>,
}

struct Closed {
    chapter: ProjectPath,
    file: PathBuf,
}

impl Closed {
    fn read(self, styles: &ResolvedStyles) -> Option<ChapterOutline> {
        let document = read_document(&self.file).ok()?;
        Some(ChapterOutline::of(self.chapter, &document, styles))
    }
}

pub struct SearchedChapters {
    pub documents: Vec<(ProjectPath, Document)>,
    pub unread: usize,
}

pub struct AwaitedPlace {
    pub file: PathBuf,
    pub selection: Selection,
}

impl Project {
    fn outlined(&self, cx: &App) -> (Vec<ChapterOutline>, Vec<Closed>) {
        let styles = self.resolved_styles();
        let current = self.current_place(cx);
        let (mut open, mut closed) = (Vec::new(), Vec::new());
        for chapter in self.text_chapters() {
            let Some(file) = self.path_of(chapter) else {
                continue;
            };
            let chapter = chapter.clone();
            let Some(shown) = self.chapter_at(&file, cx) else {
                closed.push(Closed { chapter, file });
                continue;
            };
            let view = shown.read(cx).view().read(cx);
            let place = if Some(&chapter) == current.as_ref() {
                0
            } else {
                open.len()
            };
            let outline = ChapterOutline::of(chapter, view.page().document(), styles);
            open.insert(place, outline);
        }
        (open, closed)
    }

    pub fn outlines(&self, cx: &App) -> Outlines {
        let styles = Arc::clone(self.shared_styles());
        let (open, closed) = self.outlined(cx);
        let reading = async move {
            let closed = closed.into_iter();
            closed.filter_map(|chapter| chapter.read(&styles)).collect()
        };
        Outlines {
            open,
            closed: cx.background_spawn(reading),
        }
    }

    pub fn outline_of(&self, document: Id, cx: &App) -> Task<Option<ChapterOutline>> {
        let styles = Arc::clone(self.shared_styles());
        let (open, closed) = self.outlined(cx);
        let is_wanted = move |outline: &ChapterOutline| outline.document == document;
        if let Some(found) = open.into_iter().find(is_wanted) {
            return Task::ready(Some(found));
        }
        cx.background_spawn(async move {
            let closed = closed.into_iter();
            closed
                .filter_map(|chapter| chapter.read(&styles))
                .find(is_wanted)
        })
    }

    pub fn open_place(&self, place: ProjectPlace, window: &mut Window, cx: &mut Context<Self>) {
        let position = place.paragraph.map(|paragraph| Position::new(paragraph, 0));
        self.open_position(place.document, position, window, cx);
    }

    pub fn open_position(
        &self,
        document: Id,
        position: Option<Position>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let finding = self.outline_of(document, cx);
        cx.spawn_in(window, async move |project, cx| {
            let found = finding.await;
            let _ = project.update_in(cx, |project, window, cx| {
                let Some(outline) = found else {
                    let gone = "The chapter is no longer in the project.";
                    cx.emit(ProjectEvent::Message(gone.into()));
                    return;
                };
                let file = project.path_of(&outline.chapter);
                project.await_place(file.zip(position).map(|(file, position)| AwaitedPlace {
                    file,
                    selection: Selection::at(position),
                }));
                project.open_chapter(&outline.chapter, window, cx);
            });
        })
        .detach();
    }

    pub fn documents_to_search(&self, cx: &App) -> Task<SearchedChapters> {
        let mut chapters = Vec::new();
        for chapter in self.text_chapters() {
            let Some(file) = self.path_of(chapter) else {
                continue;
            };
            let open = self.chapter_at(&file, cx).map(|open| {
                let view = open.read(cx).view().read(cx);
                view.page().document().clone()
            });
            chapters.push((chapter.clone(), file, open));
        }
        cx.background_spawn(async move {
            let all = chapters.len();
            let read = chapters.into_iter().filter_map(|(chapter, file, open)| {
                Some((chapter, open.or_else(|| read_document(&file).ok())?))
            });
            let documents: Vec<_> = read.collect();
            SearchedChapters {
                unread: all - documents.len(),
                documents,
            }
        })
    }

    pub fn open_selection(
        &mut self,
        chapter: &ProjectPath,
        selection: Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let file = self.path_of(chapter);
        self.await_place(file.map(|file| AwaitedPlace { file, selection }));
        self.open_chapter(chapter, window, cx);
    }

    pub(super) fn go_to(&self, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chapter) = self.current().cloned() else {
            return;
        };
        let view = chapter.read(cx).view().clone();
        let is_there = view.update(cx, |view, cx| {
            let document = view.page().document();
            let is_there = document.node(selection.anchor.node).is_some();
            let selection = if document.holds_selection(selection) {
                selection
            } else {
                Selection::at(Position::new(selection.anchor.node, 0))
            };
            if is_there {
                view.with_page(window, cx, |page| {
                    page.select(selection);
                });
            }
            is_there
        });
        if !is_there {
            let name = self.current_place(cx);
            let name = name.as_ref().map_or("", |place| place.title());
            let gone = format!("The place is no longer in “{name}”.");
            cx.emit(ProjectEvent::Message(gone.into()));
        }
    }
}
