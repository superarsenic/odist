use odist_core::{Document, PageSetup, Position, Selection, StyleSheet};
use odist_layout::{
    DocumentLayout, FrameRequest, NotePlace, Overlays, Palette, Paper, PictureState, Pool, Sheet,
};
use odist_pdf::{
    Bookmark, Link, LinkTarget, PRINTED_LINES, PRINTED_PAGE, PRINTED_TEXT, Page, PageSize,
    PdfError, Place,
};
use odist_scene::{Bitmap, Frame, Point, Rectangle};
use odist_text::Typesetter;
use std::collections::HashMap;
use std::sync::Arc;

const PIXELS_PER_UNIT: f32 = 12.5;

struct AtOnce;

impl Pool for AtOnce {
    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        job();
    }
}

struct PlacedLink {
    address: String,
    selection: Selection,
    pages: std::ops::RangeInclusive<u32>,
}

pub struct Chapter {
    layout: DocumentLayout,
    size: PageSize,
    links: Vec<PlacedLink>,
    pub pages: u32,
    pub pictures: HashMap<String, Arc<Bitmap>>,
}

impl Chapter {
    pub fn new(document: Document, setup: &PageSetup, notes: NotePlace) -> Option<Self> {
        let paper = Paper::new(setup).with_gap_between_pages(0.0);
        let geometry = setup.in_points();
        let mut layout = DocumentLayout::new(
            document,
            StyleSheet::default().resolved().clone(),
            Sheet::Pages(paper.clone().clone()),
            paper.height,
            Typesetter::with_bundled_fonts(),
        );
        layout.set_note_place(notes);
        layout.continue_in_background(&AtOnce, &(Arc::new(|| {}) as _));
        layout.take_finished();
        let pages = layout.page_count()?.pages;
        let links = links_in(&mut layout);
        Some(Self {
            layout,
            size: PageSize {
                width: geometry.width,
                height: geometry.height,
            },
            links,
            pages,
            pictures: HashMap::new(),
        })
    }

    pub fn bookmarks(&mut self, pages_before: usize) -> Vec<Bookmark> {
        let document = self.layout.document().clone();
        let headings = document
            .paragraphs()
            .filter(|node| node.style.heading_level() > 0);
        headings
            .filter_map(|node| {
                let position = Position::new(node.id, 0);
                let page = self.layout.page_of(position)?;
                let caret = self.layout.caret_rectangle(position)?;
                let from_top = caret.y - self.layout.page_area(page)?.y;
                let points_per_unit = self.size.width as f32 / self.layout.page_area(page)?.width;
                Some(Bookmark {
                    title: node.text()?.as_str().to_owned(),
                    level: usize::from(node.style.heading_level()),
                    place: Place {
                        page: pages_before + page as usize,
                        points_from_top: from_top * points_per_unit,
                    },
                })
            })
            .collect()
    }

    pub fn frame(&mut self, page: u32, overlays: Overlays<'_>) -> Option<(Frame, Rectangle)> {
        let from_view = self.layout.page_area(page)?;
        let top = self.layout.top() + f64::from(from_view.y);
        self.layout.scroll_to(top);
        let area = self.layout.page_area(page)?;
        let palette = Palette {
            page: PRINTED_PAGE,
            text: PRINTED_TEXT,
            caret: PRINTED_TEXT,
            selection: PRINTED_LINES,
            matches: PRINTED_LINES,
            unknown_words: PRINTED_LINES,
            line_numbers: PRINTED_LINES,
        };
        let request = FrameRequest {
            origin: Point::default(),
            scale: PIXELS_PER_UNIT,
            palette: &palette,
            overlays,
        };
        let picture_of = |asset: &str| match self.pictures.get(asset) {
            Some(bitmap) => PictureState::Ready(bitmap.clone()),
            None => PictureState::Missing,
        };
        let frame = self.layout.frame_with_pictures(&request, &picture_of);
        Some((frame, area))
    }

    pub fn write_page(
        &mut self,
        document: &mut odist_pdf::Document,
        page: u32,
        overlays: Overlays<'_>,
        dress: impl FnOnce(&mut Frame, Rectangle),
    ) -> Result<(), PdfError> {
        let missing = PdfError::NoSuchPage {
            page: page as usize + 1,
            pages: self.pages as usize,
        };
        let (mut frame, area) = self.frame(page, overlays).ok_or(missing)?;
        dress(&mut frame, area);
        let on_page = self.links.iter().filter(|link| link.pages.contains(&page));
        let links: Vec<Link> = on_page
            .map(|link| Link {
                areas: self.layout.selection_rectangles(link.selection),
                target: LinkTarget::Address(link.address.clone()),
            })
            .collect();
        document.add_page(&Page {
            frame: &frame,
            area,
            size: self.size,
            photos: &[],
            links: &links,
        })
    }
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
