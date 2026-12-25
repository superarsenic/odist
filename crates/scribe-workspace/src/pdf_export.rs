use crate::{PdfPlan, ProjectPath};
use scribe_core::edit::{Outline, heading_title};
use scribe_core::{Document, PageSetup, Position, ResolvedStyles, Selection};
use scribe_layout::{DocumentLayout, FrameRequest, Overlays, Palette, Paper, Pool, Sheet, Wake};
use scribe_pdf::{
    Bookmark, Cancel, Date, Details, ExportError, Exported, Filled, Link, LinkTarget,
    PRINTED_LINES, PRINTED_PAGE, PRINTED_TEXT, Page, PageSize, PdfError, Place, Progress, export,
};
use scribe_scene::Point;
use scribe_text::Typesetter;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;

const TITLE: &str = "title";
const AUTHOR: &str = "author";
const NAMELESS_HEADING: &str = "Empty heading";
const PIXELS_PER_UNIT: f32 = 12.5;
const PRINTED: Palette = Palette {
    page: PRINTED_PAGE,
    text: PRINTED_TEXT,
    caret: PRINTED_TEXT,
    selection: PRINTED_LINES,
    matches: PRINTED_LINES,
    line_numbers: PRINTED_LINES,
};

type Job = Box<dyn FnOnce() + Send>;

#[derive(Debug, Error)]
pub enum PdfExportError {
    #[error(transparent)]
    Export(#[from] ExportError),
    #[error("“{}” cannot be read: {problem}", chapter.title())]
    Chapter {
        chapter: ProjectPath,
        problem: String,
    },
    #[error("“{}” could not be laid out", chapter.title())]
    Layout { chapter: ProjectPath },
}

impl From<PdfError> for PdfExportError {
    fn from(error: PdfError) -> Self {
        Self::Export(error.into())
    }
}

#[derive(Clone)]
pub struct PdfLook {
    pub setup: PageSetup,
    pub styles: Arc<ResolvedStyles>,
    pub typesetter: Typesetter,
    pub language: Option<String>,
    pub created: Option<Date>,
}

pub struct PdfExport<R> {
    look: PdfLook,
    read: R,
    waiting: VecDeque<ProjectPath>,
    open: Option<OpenChapter>,
    details: Details,
    pages_before: u32,
    has_several_chapters: bool,
    with_outline: bool,
}

struct OpenChapter {
    path: ProjectPath,
    layout: DocumentLayout,
    jobs: VecDeque<Job>,
    laid_out: Option<LaidOut>,
}

struct LaidOut {
    pages: u32,
    next_page: u32,
    links: Vec<PlacedLink>,
}

struct PlacedLink {
    address: String,
    selection: Selection,
    pages: RangeInclusive<u32>,
}

#[derive(Default)]
struct Queue(RefCell<VecDeque<Job>>);

impl Pool for Queue {
    fn run(&self, job: Job) {
        self.0.borrow_mut().push_back(job);
    }
}

pub fn export_pdf<R>(
    file: &Path,
    mut pdf: PdfExport<R>,
    cancel: &Cancel,
    progress: impl FnMut(Progress),
) -> Result<Exported, PdfExportError>
where
    R: FnMut(&ProjectPath) -> Result<Document, String>,
{
    let details = pdf.details.clone();
    export(file, &details, cancel, progress, |document| {
        pdf.fill(document)
    })
}

impl<R> PdfExport<R>
where
    R: FnMut(&ProjectPath) -> Result<Document, String>,
{
    pub fn new(plan: PdfPlan, look: PdfLook, read: R) -> Self {
        Self {
            details: Details {
                title: plan.title,
                authors: Vec::new(),
                language: look.language.clone(),
                created: look.created,
            },
            has_several_chapters: plan.chapters.len() > 1,
            with_outline: plan.with_outline,
            waiting: plan.chapters.into(),
            open: None,
            pages_before: 0,
            look,
            read,
        }
    }

    pub fn fill(&mut self, pdf: &mut scribe_pdf::Document) -> Result<Filled, PdfExportError> {
        let Some(mut open) = self.open.take() else {
            let Some(next) = self.waiting.pop_front() else {
                return Ok(Filled::Completely);
            };
            self.open = Some(self.opened(next, pdf)?);
            return Ok(Filled::Partly);
        };
        let Some(laid_out) = &mut open.laid_out else {
            open.lay_out()?;
            self.open = Some(open);
            return Ok(Filled::Partly);
        };
        if laid_out.next_page < laid_out.pages {
            write_page(&mut open.layout, laid_out, &self.look.setup, pdf)?;
            self.open = Some(open);
        } else {
            let pages = laid_out.pages;
            if self.with_outline {
                self.add_bookmarks(&mut open, pdf);
            }
            self.pages_before += pages;
        }
        Ok(Filled::Partly)
    }

    fn opened(
        &mut self,
        path: ProjectPath,
        pdf: &mut scribe_pdf::Document,
    ) -> Result<OpenChapter, PdfExportError> {
        let document = (self.read)(&path).map_err(|problem| PdfExportError::Chapter {
            chapter: path.clone(),
            problem,
        })?;
        self.take_details_of(&document);
        pdf.set_details(&self.details);
        let paper = Paper::new(&self.look.setup)
            .with_gap_between_pages(0.0)
            .after_pages(self.pages_before);
        let layout = DocumentLayout::new(
            document,
            self.look.styles.clone(),
            Sheet::Pages(paper),
            paper.height,
            self.look.typesetter.clone(),
        );
        Ok(OpenChapter {
            path,
            layout,
            jobs: VecDeque::new(),
            laid_out: None,
        })
    }

    fn take_details_of(&mut self, document: &Document) {
        let detail = |name| {
            let text = document.details().get(name)?.as_str()?.trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        if let Some(title) = detail(TITLE).filter(|_| !self.has_several_chapters) {
            self.details.title = title;
        }
        if let Some(author) = detail(AUTHOR)
            && !self.details.authors.contains(&author)
        {
            self.details.authors.push(author);
        }
    }

    fn add_bookmarks(&self, open: &mut OpenChapter, pdf: &mut scribe_pdf::Document) {
        let pages_before = self.pages_before as usize;
        if self.has_several_chapters {
            pdf.add_bookmark(Bookmark {
                title: open.path.title().to_owned(),
                level: 0,
                place: Place {
                    page: pages_before,
                    points_from_top: 0.0,
                },
            });
        }
        let document = open.layout.document().clone();
        let styles = &self.look.styles;
        let outline = Outline::of(&document, &|style| {
            styles.built_in_base(style).heading_level()
        });
        for section in outline.sections() {
            let Some(heading) = document.node(section.heading) else {
                continue;
            };
            let position = Position::new(section.heading, 0);
            let place = place_of(
                &mut open.layout,
                position,
                self.look.setup.in_points().width,
            );
            let title = heading_title(heading);
            pdf.add_bookmark(Bookmark {
                title: if title.is_empty() {
                    NAMELESS_HEADING.to_owned()
                } else {
                    title
                },
                level: usize::from(section.level) + usize::from(self.has_several_chapters),
                place: Place {
                    page: pages_before + place.page,
                    ..place
                },
            });
        }
    }
}

impl OpenChapter {
    fn lay_out(&mut self) -> Result<(), PdfExportError> {
        if let Some(job) = self.jobs.pop_front() {
            job();
            return Ok(());
        }
        self.layout.take_finished();
        if self.layout.is_finished() {
            let pages = self.layout.page_count().map(|count| count.pages);
            self.laid_out = Some(LaidOut {
                pages: pages.ok_or_else(|| self.unfinished())?,
                next_page: 0,
                links: links_in(&mut self.layout),
            });
            return Ok(());
        }
        let queue = Queue::default();
        let wake: Wake = Arc::new(|| {});
        self.layout.continue_in_background(&queue, &wake);
        self.jobs = queue.0.into_inner();
        if self.jobs.is_empty() {
            return Err(self.unfinished());
        }
        Ok(())
    }

    fn unfinished(&self) -> PdfExportError {
        PdfExportError::Layout {
            chapter: self.path.clone(),
        }
    }
}

fn place_of(layout: &mut DocumentLayout, position: Position, points_wide: f64) -> Place {
    let page = layout.page_of(position).unwrap_or(0);
    let from_top = layout
        .caret_rectangle(position)
        .zip(layout.page_area(page))
        .map(|(caret, area)| (caret.y - area.y) * points_wide as f32 / area.width);
    Place {
        page: page as usize,
        points_from_top: from_top.unwrap_or(0.0),
    }
}

fn write_page(
    layout: &mut DocumentLayout,
    laid_out: &mut LaidOut,
    setup: &PageSetup,
    pdf: &mut scribe_pdf::Document,
) -> Result<(), PdfExportError> {
    let page = laid_out.next_page;
    laid_out.next_page += 1;
    let missing = || PdfError::NoSuchPage {
        page: page as usize + 1,
        pages: laid_out.pages as usize,
    };
    let from_view = layout.page_area(page).ok_or_else(missing)?;
    layout.scroll_to(layout.top() + f64::from(from_view.y));
    let area = layout.page_area(page).ok_or_else(missing)?;
    let frame = layout.frame(&FrameRequest {
        origin: Point::default(),
        scale: PIXELS_PER_UNIT,
        palette: &PRINTED,
        overlays: Overlays::default(),
    });
    let on_page = laid_out
        .links
        .iter()
        .filter(|link| link.pages.contains(&page));
    let links: Vec<Link> = on_page
        .map(|link| Link {
            areas: layout.selection_rectangles(link.selection),
            target: LinkTarget::Address(link.address.clone()),
        })
        .collect();
    let geometry = setup.in_points();
    pdf.add_page(&Page {
        frame: &frame,
        area,
        size: PageSize {
            width: geometry.width,
            height: geometry.height,
        },
        photos: &[],
        links: &links,
    })?;
    Ok(())
}

fn links_in(layout: &mut DocumentLayout) -> Vec<PlacedLink> {
    let document = layout.document().clone();
    let mut links = Vec::new();
    for node in document.paragraphs() {
        let mut start = 0;
        for run in node.text().map_or(&[][..], |text| text.runs()) {
            let end = start + run.length;
            if let Some(address) = &run.marks.link {
                let anchor = Position::new(node.id, start);
                let caret = Position::new(node.id, end);
                let first = layout.page_of(anchor).unwrap_or(0);
                let last = layout.page_of(caret).unwrap_or(first);
                links.push(PlacedLink {
                    address: address.to_string(),
                    selection: Selection { anchor, caret },
                    pages: first..=last,
                });
            }
            start = end;
        }
    }
    links
}
