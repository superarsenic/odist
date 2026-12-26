use crate::details::Details;
use crate::drawing::{Store, draw};
use crate::error::PdfError;
use crate::fonts::DrawnFont;
use crate::opening::{Opening, open_with};
use crate::outline::{Bookmark, outline_of};
use crate::page::{LinkTarget, Page};
use crate::panics::unless_it_panics;
use crate::surfaces::draw_on_page;
use krilla::SerializeSettings;
use krilla::annotation::LinkAnnotation;
use krilla::error::KrillaError;
use krilla::page::PageSettings;
use krilla::surface::Surface;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compression {
    #[default]
    Packed,
    Readable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub bytes: Vec<u8>,
    pub drawn_fonts: Vec<DrawnFont>,
}

pub struct Document {
    pdf: krilla::Document,
    store: Store,
    bookmarks: Vec<Bookmark>,
    pages: usize,
    furthest_link: Option<usize>,
    is_damaged: bool,
    has_title: bool,
}

impl Document {
    pub fn new(details: &Details) -> Self {
        Self::with_compression(details, Compression::Packed)
    }

    pub fn with_compression(details: &Details, compression: Compression) -> Self {
        let mut pdf = krilla::Document::new_with(SerializeSettings {
            compress_content_streams: compression == Compression::Packed,
            enable_tagging: false,
            ..SerializeSettings::default()
        });
        pdf.set_metadata(details.metadata());
        Self {
            pdf,
            store: Store::default(),
            bookmarks: Vec::new(),
            pages: 0,
            furthest_link: None,
            is_damaged: false,
            has_title: details.has_title(),
        }
    }

    pub fn page_count(&self) -> usize {
        self.pages
    }

    pub fn set_details(&mut self, details: &Details) {
        self.pdf.set_metadata(details.metadata());
        self.has_title = details.has_title();
    }

    pub fn add_bookmark(&mut self, bookmark: Bookmark) {
        self.bookmarks.push(bookmark);
    }

    pub fn add_page(&mut self, page: &Page<'_>) -> Result<(), PdfError> {
        let settings = page.settings()?;
        if self.is_damaged {
            return Err(PdfError::Damaged);
        }
        self.is_damaged = unless_it_panics(|| self.draw_page(page, settings)).is_none();
        if self.is_damaged {
            return Err(PdfError::Damaged);
        }
        self.pages += 1;
        Ok(())
    }

    fn draw_page(&mut self, page: &Page<'_>, settings: PageSettings) {
        let (store, furthest_link) = (&mut self.store, &mut self.furthest_link);
        let draw = |surface: &mut Surface<'_>| draw(surface, page, store);
        let add_links = |drawn: &mut krilla::page::Page<'_>| add_links(drawn, page, furthest_link);
        draw_on_page(&mut self.pdf, settings, draw, add_links);
    }

    pub fn finish(mut self) -> Result<Finished, PdfError> {
        if self.is_damaged {
            return Err(PdfError::Damaged);
        }
        if self.pages == 0 {
            return Err(PdfError::NoPages);
        }
        if let Some(page) = self.furthest_link.filter(|&page| page >= self.pages) {
            return Err(PdfError::NoSuchPage {
                page: page + 1,
                pages: self.pages,
            });
        }
        self.pdf
            .set_outline(outline_of(&self.bookmarks, self.pages));
        let opening = Opening {
            shows_outline: !self.bookmarks.is_empty(),
            shows_title: self.has_title,
        };
        let typefaces = &self.store.typefaces;
        let drawn_fonts = typefaces.drawn();
        let pdf = self.pdf;
        let written = unless_it_panics(|| pdf.finish()).ok_or(PdfError::Damaged)?;
        let mut bytes = written.map_err(|error| match error {
            KrillaError::Font(font, reason) => PdfError::Font {
                name: typefaces.name_of(&font),
                reason,
            },
            other => PdfError::Other(other.to_string()),
        })?;
        open_with(opening, &mut bytes);
        Ok(Finished { bytes, drawn_fonts })
    }
}

fn add_links(
    drawn: &mut krilla::page::Page<'_>,
    page: &Page<'_>,
    furthest_link: &mut Option<usize>,
) {
    let sheet = page.sheet();
    for link in page.links {
        for area in &link.areas {
            let Some((area, target)) = sheet.rectangle(*area).zip(link.target.target()) else {
                continue;
            };
            if let LinkTarget::Place(place) = link.target {
                *furthest_link = (*furthest_link).max(Some(place.page));
            }
            drawn.add_annotation(LinkAnnotation::new(area, target).into());
        }
    }
}
