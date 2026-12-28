use odist_core::{ChapterHeadings, Document, Id, PageSetup, Position, ResolvedStyles};
use odist_layout::{DocumentLayout, Paper, Pool, Sheet, Wake};
use odist_pdf::Cancel;
use odist_text::Typesetter;
use std::cell::RefCell;
use std::sync::Arc;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Jobs(RefCell<Vec<Job>>);

impl Pool for Jobs {
    fn run(&self, job: Job) {
        self.0.borrow_mut().push(job);
    }
}

pub struct UnmeasuredChapter {
    pub document: Document,
    pub name: Arc<str>,
    pub project: Arc<[ChapterHeadings]>,
    pub setup: PageSetup,
    pub styles: Arc<ResolvedStyles>,
    pub typesetter: Typesetter,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagesOfChapter {
    pub count: u32,
    pub headings: Vec<((Id, Id), u32)>,
}

impl UnmeasuredChapter {
    pub fn measure(self, cancel: &Cancel) -> Option<PagesOfChapter> {
        let listed = ChapterHeadings::of(&self.document, self.name, &self.styles);
        let paper = Paper::new(&self.setup).with_gap_between_pages(0.0);
        let mut layout = DocumentLayout::new(
            self.document,
            self.styles,
            Sheet::Pages(paper.clone()),
            paper.height,
            self.typesetter,
        );
        layout.set_note_place(self.setup.note_place);
        layout.show_project_headings(self.project);
        layout.number_headings();
        finish(&mut layout, cancel)?;
        let entries = listed.title.iter().chain(&*listed.entries);
        let headings = entries.filter_map(|entry| {
            let page = layout.page_of(Position::new(entry.heading, 0))?;
            Some(((entry.document, entry.heading), page))
        });
        Some(PagesOfChapter {
            headings: headings.collect(),
            count: layout.page_count()?.pages,
        })
    }
}

fn finish(layout: &mut DocumentLayout, cancel: &Cancel) -> Option<()> {
    let wake: Wake = Arc::new(|| {});
    while !layout.is_finished() {
        let jobs = Jobs::default();
        layout.continue_in_background(&jobs, &wake);
        let jobs = jobs.0.into_inner();
        if jobs.is_empty() {
            return None;
        }
        for job in jobs {
            if cancel.is_cancelled() {
                return None;
            }
            job();
        }
        layout.take_finished();
    }
    Some(())
}
