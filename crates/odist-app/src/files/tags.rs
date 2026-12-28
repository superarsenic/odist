use super::computer::Computer;
use super::problem::{Problem, in_plain_words, quoted};
use super::project::{Project, ProjectEvent};
use gpui::{AppContext, Context, Task, Window};
use odist_core::{ApplyError, History, Id, Position, Selection, edit};
use odist_store::{StoreError, read_document};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MOST_NAMED: usize = 8;

struct Renaming {
    computer: Arc<Computer>,
    author: Id,
    former: String,
    name: String,
}

impl Renaming {
    fn write(&self, file: &Path) -> Result<bool, StoreError> {
        let start = Selection::at(Position::new(Id::NIL, 0));
        let is_changed = |document| {
            let edit = edit::rename_tag(document, start, &self.former, &self.name);
            !edit.is_empty()
        };
        if !is_changed(&read_document(file)?) {
            return Ok(false);
        }
        let mut store = self.computer.open(file)?.store;
        let document = store.document().clone();
        let first = document.first_block().map_or(Id::NIL, |block| block.id);
        let start = Selection::at(Position::new(first, 0));
        let edit = edit::rename_tag(&document, start, &self.former, &self.name);
        let next = store.next_sequence(self.author)?;
        let mut history = History::resume(document, self.author, self.author, next, store.head());
        let refused = |error: ApplyError| StoreError::Unreachable(error.to_string());
        history.commit(edit).map_err(refused)?;
        let entries = history.take_log();
        store.save(history.document(), &entries, &[])?;
        store.close()?;
        Ok(true)
    }
}

fn message(changed: usize) -> String {
    match changed {
        1 => "The tag was renamed in 1 chapter.".to_owned(),
        several => format!("The tag was renamed in {several} chapters."),
    }
}

fn problem(failed: &[(PathBuf, StoreError)]) -> Problem {
    let mut lines: Vec<String> = failed
        .iter()
        .take(MOST_NAMED)
        .map(|(file, error)| format!("{}: {}", quoted(file), in_plain_words(error)))
        .collect();
    if failed.len() > MOST_NAMED {
        lines.push(format!("{} more chapters", failed.len() - MOST_NAMED));
    }
    Problem::plain("The tag was not renamed everywhere", lines.join("\n"))
}

impl Project {
    pub fn rename_tag(
        &mut self,
        former: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let Some(author) = self.settings().map(|settings| settings.author_id()) else {
            return Task::ready(());
        };
        let mut changed = 0;
        let mut closed = Vec::new();
        let chapters: Vec<_> = self.text_chapters().cloned().collect();
        for chapter in chapters {
            let Some(file) = self.path_of(&chapter) else {
                continue;
            };
            let Some(open) = self.chapter_at(&file, cx) else {
                closed.push(file);
                continue;
            };
            let view = open.read(cx).view().clone();
            view.update(cx, |view, cx| {
                view.accept_composition(window, cx);
                let page = view.page();
                let edit = edit::rename_tag(page.document(), page.selection(), former, name);
                if !edit.is_empty() {
                    changed += 1;
                    view.commit(edit, window, cx);
                }
            });
        }
        let renaming = Renaming {
            computer: self.computer().clone(),
            author,
            former: former.to_owned(),
            name: name.to_owned(),
        };
        let writing = cx.background_spawn(async move {
            let mut written = 0;
            let mut failed = Vec::new();
            for file in closed {
                match renaming.write(&file) {
                    Ok(true) => written += 1,
                    Ok(false) => {}
                    Err(error) => failed.push((file, error)),
                }
            }
            (written, failed)
        });
        cx.spawn(async move |project, cx| {
            let (written, failed) = writing.await;
            let _ = project.update(cx, |_, cx| {
                cx.emit(ProjectEvent::Message(message(changed + written).into()));
                if !failed.is_empty() {
                    cx.emit(ProjectEvent::Problem(problem(&failed)));
                }
            });
        })
    }
}
