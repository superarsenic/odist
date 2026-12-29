use crate::contents::description_of;
use crate::pictures::ChapterPictures;
use crate::{ChapterContents, MissingPicture, PdfPlan, ProjectPath, ProjectPlace};
use odist_core::edit::{Outline, heading_title};
use odist_core::{
    ChapterHeadings, CharOffset, Document, Headings, Id, Marks, NodeKind, Operation, PageSetup,
    PagesOfHeadings, Position, ResolvedStyles, RunningNames, Selection, Transaction,
};
use odist_interchange::{Assets, PageNumbers, assets_used_by, is_external};
use odist_layout::{DocumentLayout, FrameRequest, Overlays, Palette, Paper, Pool, Sheet, Wake};
use odist_pdf::{
    Bookmark, Cancel, Date, Details, ExportError, Exported, Filled, Link, LinkTarget,
    PRINTED_LINES, PRINTED_PAGE, PRINTED_TEXT, Page, PageSize, PdfError, Place, Progress, export,
};
use odist_scene::Point;
use odist_text::Typesetter;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;

const TITLE: &str = "title";
const AUTHOR: &str = "author";
const NAMELESS_HEADING: &str = "Empty heading";
const PIXELS_PER_UNIT: f32 = 12.5;
pub const PRINTED_PALETTE: Palette = Palette {
    page: PRINTED_PAGE,
    text: PRINTED_TEXT,
    caret: PRINTED_TEXT,
    selection: PRINTED_LINES,
    matches: PRINTED_LINES,
    unknown_words: PRINTED_LINES,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenPdf {
    pub exported: Exported,
    pub missing_pictures: Vec<MissingPicture>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Target {
    chapter: usize,
    paragraph: Option<Id>,
}

struct Chapter {
    path: ProjectPath,
    document: Document,
    assets: Option<Assets>,
}

enum Stage {
    Reading,
    FindingPlaces { last: usize },
    Writing,
}

pub struct PdfExport<R> {
    look: PdfLook,
    read: R,
    stage: Stage,
    waiting: VecDeque<ProjectPath>,
    chapters: Vec<Chapter>,
    next: usize,
    open: Option<OpenChapter>,
    details: Details,
    wanted: HashSet<Target>,
    places: HashMap<Target, Place>,
    headings: Arc<[ChapterHeadings]>,
    pages_before: u32,
    project: Arc<str>,
    has_several_chapters: bool,
    with_outline: bool,
    missing_pictures: Vec<MissingPicture>,
}

struct OpenChapter {
    index: usize,
    path: ProjectPath,
    layout: DocumentLayout,
    jobs: VecDeque<Job>,
    pages: Option<u32>,
    next_page: u32,
    links: Vec<PlacedLink>,
    pictures: ChapterPictures,
}

struct PlacedLink {
    target: LinkTarget,
    selection: Selection,
    pages: RangeInclusive<u32>,
}

struct LinkedText {
    address: Arc<str>,
    selection: Selection,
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
) -> Result<WrittenPdf, PdfExportError>
where
    R: FnMut(&ProjectPath) -> Result<ChapterContents, String>,
{
    let details = pdf.details.clone();
    let exported = export(file, &details, cancel, progress, |document| {
        pdf.fill(document)
    })?;
    Ok(WrittenPdf {
        exported,
        missing_pictures: pdf.missing_pictures,
    })
}

impl<R> PdfExport<R>
where
    R: FnMut(&ProjectPath) -> Result<ChapterContents, String>,
{
    pub fn new(plan: PdfPlan, look: PdfLook, read: R) -> Self {
        Self {
            details: Details {
                title: plan.title,
                authors: Vec::new(),
                language: look.language.clone(),
                created: look.created,
            },
            stage: Stage::Reading,
            has_several_chapters: plan.chapters.len() > 1,
            with_outline: plan.with_outline,
            waiting: plan.chapters.into(),
            chapters: Vec::new(),
            next: 0,
            open: None,
            wanted: HashSet::new(),
            places: HashMap::new(),
            headings: Arc::default(),
            pages_before: 0,
            project: plan.project.into(),
            missing_pictures: Vec::new(),
            look,
            read,
        }
    }

    pub fn pages_of_listed_headings(
        mut self,
        cancel: &Cancel,
    ) -> Result<Option<PageNumbers>, PdfExportError> {
        while let Some(path) = self.waiting.pop_front() {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            self.take_chapter(path)?;
        }
        self.find_targets();
        while let Stage::FindingPlaces { last } = self.stage {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            if let Some(open) = self.laid_out_chapter()? {
                self.leave(open);
                if self.next > last {
                    self.start_writing();
                }
            }
        }
        let mut pages = PageNumbers::new();
        for index in 0..self.chapters.len() {
            let listed = self.pages_of_headings(index).in_chapter;
            pages.extend(listed.iter().map(|(place, page)| (*place, page.clone())));
        }
        Ok(Some(pages))
    }

    pub fn missing_pictures(&self) -> &[MissingPicture] {
        &self.missing_pictures
    }

    pub fn fill(&mut self, pdf: &mut odist_pdf::Document) -> Result<Filled, PdfExportError> {
        match self.stage {
            Stage::Reading => match self.waiting.pop_front() {
                Some(path) => self.take_chapter(path)?,
                None => {
                    pdf.set_details(&self.details);
                    self.find_targets();
                }
            },
            Stage::FindingPlaces { last } => {
                if let Some(open) = self.laid_out_chapter()? {
                    self.leave(open);
                    if self.next > last {
                        self.start_writing();
                    }
                }
            }
            Stage::Writing => {
                if self.open.is_none() && self.next == self.chapters.len() {
                    return Ok(Filled::Completely);
                }
                if let Some(mut open) = self.laid_out_chapter()? {
                    if self.write_page(&mut open, pdf)? {
                        self.open = Some(open);
                    } else {
                        self.add_bookmarks(&mut open, pdf);
                        self.leave(open);
                    }
                }
            }
        }
        Ok(Filled::Partly)
    }

    fn take_chapter(&mut self, path: ProjectPath) -> Result<(), PdfExportError> {
        let ChapterContents {
            document, assets, ..
        } = self.contents_of(&path)?;
        self.take_details_of(&document);
        let has_no_pictures = assets_used_by(&document).is_empty();
        let assets = match (has_no_pictures, self.has_several_chapters) {
            (true, _) => Some(Assets::new()),
            (false, true) => None,
            (false, false) => Some(assets),
        };
        self.chapters.push(Chapter {
            path,
            document,
            assets,
        });
        Ok(())
    }

    fn contents_of(&mut self, path: &ProjectPath) -> Result<ChapterContents, PdfExportError> {
        (self.read)(path).map_err(|problem| PdfExportError::Chapter {
            chapter: path.clone(),
            problem,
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

    fn find_targets(&mut self) {
        for index in 0..self.chapters.len() {
            if let Some(plain) = self.without_dead_links(index)
                && let Some(chapter) = self.chapters.get_mut(index)
            {
                chapter.document = plain;
            }
        }
        let mut last = None;
        for index in 0..self.chapters.len() {
            let Some(chapter) = self.chapters.get(index) else {
                continue;
            };
            for link in links_in(&chapter.document) {
                let Some(target) = self.target_of(&link.address, index) else {
                    continue;
                };
                self.wanted.insert(target);
                if target.chapter > index {
                    last = last.max(Some(target.chapter));
                }
            }
        }
        self.headings = self.headings_of_chapters();
        for index in 0..self.chapters.len() {
            for target in self.listed_by(index) {
                self.wanted.insert(target);
                if target.chapter >= index {
                    last = last.max(Some(target.chapter));
                }
            }
        }
        match last {
            Some(last) => self.stage = Stage::FindingPlaces { last },
            None => self.start_writing(),
        }
    }

    fn headings_of_chapters(&self) -> Arc<[ChapterHeadings]> {
        let chapters = self.chapters.iter();
        let headings = chapters.map(|chapter| {
            let name = chapter.path.title().into();
            ChapterHeadings::of(&chapter.document, name, &self.look.styles)
        });
        headings.collect()
    }

    fn listed_by(&self, index: usize) -> Vec<Target> {
        let Some(chapter) = self.chapters.get(index) else {
            return Vec::new();
        };
        let blocks = chapter.document.blocks();
        let mut blocks = blocks
            .filter(|node| node.kind == NodeKind::Contents)
            .peekable();
        if blocks.peek().is_none() {
            return Vec::new();
        }
        let headings = Headings::of(&chapter.document, &self.look.styles, &self.headings);
        let entries = blocks.flat_map(|contents| headings.shown(contents).collect::<Vec<_>>());
        entries
            .filter_map(|entry| self.target_in((entry.document, entry.heading), index))
            .collect()
    }

    fn target_in(&self, (document, heading): (Id, Id), from: usize) -> Option<Target> {
        let place = ProjectPlace {
            document,
            paragraph: Some(heading),
        };
        self.target_of(&place.to_string(), from)
    }

    fn pages_of_headings(&self, index: usize) -> PagesOfHeadings {
        let numbers = self.listed_by(index).into_iter().filter_map(|target| {
            let page = u32::try_from(self.places.get(&target)?.page).ok()?;
            let document = self.chapters.get(target.chapter)?.document.id();
            let number = self.look.setup.number_of_page(page);
            Some(((document, target.paragraph?), number))
        });
        let numbers = Arc::new(numbers.collect());
        PagesOfHeadings {
            in_chapter: Arc::clone(&numbers),
            in_project: numbers,
            widest: self.look.setup.wide_page_number().into(),
        }
    }

    fn without_dead_links(&self, index: usize) -> Option<Document> {
        let document = &self.chapters.get(index)?.document;
        let is_dead = |marks: &Marks| {
            let address = marks.link.as_deref();
            address.is_some_and(|address| {
                !is_external(address) && self.target_of(address, index).is_none()
            })
        };
        let mut changes = Vec::new();
        for node in document.paragraphs() {
            let runs = node.text().map_or(&[][..], |text| text.runs());
            if !runs.iter().any(|run| is_dead(&run.marks)) {
                continue;
            }
            let mut plain = runs.to_vec();
            for run in plain.iter_mut().filter(|run| is_dead(&run.marks)) {
                run.marks.link = None;
            }
            changes.push(Operation::FormatText {
                node: node.id,
                offset: CharOffset(0),
                from: runs.into(),
                to: plain.into(),
            });
        }
        if changes.is_empty() {
            return None;
        }
        document.apply(&Transaction::new(changes)).ok()
    }

    fn target_of(&self, address: &str, from: usize) -> Option<Target> {
        let place = ProjectPlace::of_link(address)?;
        let is_meant = |index: &usize| {
            let chapter = self.chapters.get(*index);
            chapter.is_some_and(|chapter| {
                let document = &chapter.document;
                let has = |paragraph| document.node(paragraph).is_some();
                document.id() == place.document && place.paragraph.is_none_or(has)
            })
        };
        let chapter = std::iter::once(from)
            .chain(0..self.chapters.len())
            .find(is_meant)?;
        Some(Target {
            chapter,
            paragraph: place.paragraph,
        })
    }

    fn start_writing(&mut self) {
        self.stage = Stage::Writing;
        self.next = 0;
        self.pages_before = 0;
    }

    fn leave(&mut self, open: OpenChapter) {
        self.pages_before += open.pages.unwrap_or(0);
        self.next = open.index + 1;
    }

    fn laid_out_chapter(&mut self) -> Result<Option<OpenChapter>, PdfExportError> {
        let Some(mut open) = self.open.take() else {
            self.open = self.opened()?;
            return Ok(None);
        };
        if open.pages.is_some() {
            return Ok(Some(open));
        }
        if open.lay_out()? {
            self.find_places(&mut open);
            open.links = self.links_of(&mut open);
        }
        self.open = Some(open);
        Ok(None)
    }

    fn opened(&mut self) -> Result<Option<OpenChapter>, PdfExportError> {
        let index = self.next;
        let pages = Arc::new(self.pages_of_headings(index));
        let Some(chapter) = self.chapters.get_mut(index) else {
            return Ok(None);
        };
        let path = chapter.path.clone();
        let document = chapter.document.clone();
        let is_written = matches!(self.stage, Stage::Writing);
        let known = chapter.assets.take_if(|_| is_written);
        let assets = match known {
            Some(assets) => assets,
            None if is_written => self.contents_of(&path)?.assets,
            None => Assets::new(),
        };
        let paper = Paper::new(&self.look.setup)
            .with_gap_between_pages(0.0)
            .after_pages(self.pages_before);
        let mut layout = DocumentLayout::new(
            document,
            self.look.styles.clone(),
            Sheet::Pages(paper.clone()),
            paper.height,
            self.look.typesetter.clone(),
        );
        layout.set_note_place(self.look.setup.note_place);
        layout.set_running_names(RunningNames {
            project: Arc::clone(&self.project),
            chapter: path.title().into(),
        });
        layout.show_project_headings(Arc::clone(&self.headings));
        layout.show_pages_of_headings(Some(pages));
        Ok(Some(OpenChapter {
            index,
            path,
            layout,
            jobs: VecDeque::new(),
            pages: None,
            next_page: 0,
            links: Vec::new(),
            pictures: ChapterPictures::new(assets),
        }))
    }

    fn place_in(&self, open: &mut OpenChapter, paragraph: Option<Id>) -> Option<Place> {
        let pages_before = self.pages_before as usize;
        let Some(paragraph) = paragraph else {
            return Some(Place {
                page: pages_before,
                points_from_top: 0.0,
            });
        };
        let position = Position::new(paragraph, 0);
        let page = open.layout.page_of(position)?;
        let area = open.layout.page_area(page)?;
        let points_wide = self.look.setup.in_points().width as f32;
        let caret = open.layout.caret_rectangle(position);
        let from_top = caret.map_or(0.0, |caret| (caret.y - area.y) * points_wide / area.width);
        Some(Place {
            page: pages_before + page as usize,
            points_from_top: from_top,
        })
    }

    fn find_places(&mut self, open: &mut OpenChapter) {
        let wanted = self.wanted.iter().copied();
        let wanted: Vec<Target> = wanted
            .filter(|target| target.chapter == open.index)
            .collect();
        for target in wanted {
            if let Some(place) = self.place_in(open, target.paragraph) {
                self.places.insert(target, place);
            }
        }
    }

    fn links_of(&self, open: &mut OpenChapter) -> Vec<PlacedLink> {
        let mut links = Vec::new();
        for LinkedText { address, selection } in links_in(open.layout.document()) {
            let target = if is_external(&address) {
                Some(LinkTarget::Address(address.to_string()))
            } else {
                let target = self.target_of(&address, open.index);
                let place = target.and_then(|target| self.places.get(&target));
                place.copied().map(LinkTarget::Place)
            };
            let first = open.layout.page_of(selection.anchor);
            let last = open.layout.page_of(selection.caret);
            if let (Some(target), Some(first)) = (target, first) {
                links.push(PlacedLink {
                    target,
                    selection,
                    pages: first..=last.unwrap_or(first),
                });
            }
        }
        links
    }

    fn write_page(
        &mut self,
        open: &mut OpenChapter,
        pdf: &mut odist_pdf::Document,
    ) -> Result<bool, PdfExportError> {
        let page = open.next_page;
        let pages = open.pages.unwrap_or(0);
        if page >= pages {
            return Ok(false);
        }
        open.next_page += 1;
        let missing = || PdfError::NoSuchPage {
            page: page as usize + 1,
            pages: pages as usize,
        };
        let layout = &mut open.layout;
        let from_view = layout.page_area(page).ok_or_else(missing)?;
        layout.scroll_to(layout.top() + f64::from(from_view.y));
        let area = layout.page_area(page).ok_or_else(missing)?;
        let request = FrameRequest {
            origin: Point::default(),
            scale: PIXELS_PER_UNIT,
            palette: &PRINTED_PALETTE,
            overlays: Overlays::default(),
        };
        let frame = layout.frame_with_pictures(&request, &|asset| open.pictures.state_of(asset));
        let on_page = open.links.iter().filter(|link| link.pages.contains(&page));
        let mut links: Vec<Link> = on_page
            .map(|placed| Link {
                areas: layout.selection_rectangles(placed.selection),
                target: placed.target.clone(),
            })
            .collect();
        for (heading, area) in layout.listed_lines_on(page) {
            let target = self.target_in(heading, open.index);
            let place = target.and_then(|target| self.places.get(&target));
            links.extend(place.map(|place| Link {
                areas: vec![area],
                target: LinkTarget::Place(*place),
            }));
        }
        let geometry = self.look.setup.in_points();
        pdf.add_page(&Page {
            frame: &frame,
            area,
            size: PageSize {
                width: geometry.width,
                height: geometry.height,
            },
            photos: &open.pictures.photos_on_page(),
            links: &links,
        })?;
        drop(frame);
        for asset in open.pictures.finish_page() {
            self.missing_pictures.push(MissingPicture {
                chapter: open.path.clone(),
                description: description_of(open.layout.document(), &asset),
                page: Some((self.pages_before + page) as usize + 1),
            });
        }
        Ok(true)
    }

    fn add_bookmarks(&self, open: &mut OpenChapter, pdf: &mut odist_pdf::Document) {
        if !self.with_outline {
            return;
        }
        let start = Place {
            page: self.pages_before as usize,
            points_from_top: 0.0,
        };
        if self.has_several_chapters {
            pdf.add_bookmark(Bookmark {
                title: open.path.title().to_owned(),
                level: 0,
                place: start,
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
            let title = heading_title(heading);
            pdf.add_bookmark(Bookmark {
                title: if title.is_empty() {
                    NAMELESS_HEADING.to_owned()
                } else {
                    title
                },
                level: usize::from(section.level) + usize::from(self.has_several_chapters),
                place: self.place_in(open, Some(section.heading)).unwrap_or(start),
            });
        }
    }
}

impl OpenChapter {
    fn lay_out(&mut self) -> Result<bool, PdfExportError> {
        if let Some(job) = self.jobs.pop_front() {
            job();
            return Ok(false);
        }
        self.layout.take_finished();
        let unfinished = || PdfExportError::Layout {
            chapter: self.path.clone(),
        };
        if self.layout.is_finished() {
            let count = self.layout.page_count().ok_or_else(unfinished)?;
            self.pages = Some(count.pages);
            return Ok(true);
        }
        let queue = Queue::default();
        let wake: Wake = Arc::new(|| {});
        self.layout.continue_in_background(&queue, &wake);
        self.jobs = queue.0.into_inner();
        if self.jobs.is_empty() {
            return Err(unfinished());
        }
        Ok(false)
    }
}

fn links_in(document: &Document) -> Vec<LinkedText> {
    let mut links: Vec<LinkedText> = Vec::new();
    for node in document.paragraphs() {
        let mut start = 0;
        for run in node.text().map_or(&[][..], |text| text.runs()) {
            let end = start + run.length;
            if let Some(address) = &run.marks.link {
                let anchor = Position::new(node.id, start);
                let caret = Position::new(node.id, end);
                let before = links.last_mut();
                match before.filter(|link| {
                    link.selection.caret == anchor && link.address.as_ref() == &**address
                }) {
                    Some(link) => link.selection.caret = caret,
                    None => links.push(LinkedText {
                        address: address.to_string().into(),
                        selection: Selection { anchor, caret },
                    }),
                }
            }
            start = end;
        }
    }
    links
}
