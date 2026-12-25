#![forbid(unsafe_code)]

#[path = "../tests/support/chapter.rs"]
mod chapter;

use chapter::Chapter;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, RgbImage};
use scribe_core::{
    Document, DocumentParts, Id, Look, MarkRun, Marks, Node, NodeKind, PageSetup, StyleRef, Text,
};
use scribe_layout::Overlays;
use scribe_pdf::{
    Cancel, Details, ExportError, Exported, Filled, Page, PageSize, PdfError, Photo, Progress,
    export,
};
use scribe_scene::{Bitmap, Frame, Layer, Picture, Rectangle, Turn};
use scribe_text::synthetic_novel;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

const NOVEL_PAGES: usize = 300;
const WORDS_PER_PAGE: usize = 331;
const FIRST_EMOJI: u32 = 0x1F600;
const EMOJI: u32 = 0x50;
const SECTIONS: usize = 97;
const ROWS: usize = 8;
const COLUMNS: usize = 5;
const PICTURES: usize = 40;
const PICTURE_WIDTH: u32 = 4000;
const PICTURE_HEIGHT: u32 = 3000;
const JPEG_QUALITY: u8 = 90;
const PAPER: Rectangle = Rectangle::new(0.0, 0.0, 800.0, 600.0);

struct Times {
    start: Instant,
    last: Instant,
    longest_page: Duration,
    assembling: Option<Instant>,
    saving: Option<Instant>,
}

impl Times {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            start: now,
            last: now,
            longest_page: Duration::ZERO,
            assembling: None,
            saving: None,
        }
    }

    fn note(&mut self, progress: Progress) {
        let now = Instant::now();
        match progress {
            Progress::Pages(_) => {
                self.longest_page = self.longest_page.max(now - self.last);
                self.last = now;
            }
            Progress::Assembling => self.assembling = Some(now),
            Progress::Saving => self.saving = Some(now),
        }
    }

    fn report(&self, exported: &Exported) {
        let end = Instant::now();
        let assembling = self.assembling.unwrap_or(end);
        let saving = self.saving.unwrap_or(end);
        println!(
            "{} pages, {:.2} MB, {:?} in all",
            exported.pages,
            exported.size as f64 / 1e6,
            end - self.start
        );
        println!(
            "pages {:?}, longest {:?}, last step {:?}, writing the file {:?}",
            assembling - self.start,
            self.longest_page,
            saving - assembling,
            end - saving
        );
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let what = arguments
        .next()
        .ok_or("novel, scripts, tables, photos or bitmaps")?;
    let file = arguments.next().ok_or("name the file to write")?;
    let file = Path::new(&file);
    match what.as_str() {
        "novel" => chapter(file, novel())?,
        "scripts" => chapter(file, scripts()?)?,
        "tables" => chapter(file, rulebook())?,
        "photos" => pictures(file, true)?,
        "bitmaps" => pictures(file, false)?,
        _ => return Err("novel, scripts, tables, photos or bitmaps".into()),
    }
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        let peak = status.lines().find(|line| line.starts_with("VmHWM"));
        println!("{}", peak.unwrap_or_default());
    }
    Ok(())
}

fn novel() -> Vec<Node> {
    synthetic_novel(NOVEL_PAGES * WORDS_PER_PAGE, 7)
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let style = StyleRef::heading(u8::from(index % 40 == 0));
            Node::paragraph(Text::plain(text)).styled(style)
        })
        .collect()
}

fn scripts() -> Result<Vec<Node>, Box<dyn Error>> {
    let code = Marks {
        font: Some(Arc::from("JetBrains Mono")),
        ..Marks::default()
    };
    let looks = [
        Marks::default(),
        Marks::of(Look::BOLD),
        Marks::of(Look::ITALIC),
        code,
    ];
    let paragraphs = synthetic_novel(NOVEL_PAGES * WORDS_PER_PAGE, 7);
    let nodes = paragraphs.iter().zip(0_u32..).map(|(text, index)| {
        let emoji = char::from_u32(FIRST_EMOJI + index % EMOJI).unwrap_or(' ');
        let text = format!("{text} \u{05E9}\u{05DC}\u{05D5}\u{05DD} \u{0645}\u{0631}\u{062D}\u{0628}\u{0627} {emoji}");
        let length = u32::try_from(text.chars().count())?;
        let marks = looks[index as usize % looks.len()].clone();
        let text = Text::from_runs(&text, vec![MarkRun { length, marks }]);
        Ok(Node::paragraph(text.ok_or("the runs do not fit the text")?))
    });
    nodes.collect()
}

fn rulebook() -> Vec<Node> {
    let paragraphs = synthetic_novel(20_000, 7);
    let words: Vec<&str> = paragraphs
        .iter()
        .flat_map(|text| text.split_whitespace())
        .collect();
    let mut short = words
        .as_chunks::<3>()
        .0
        .iter()
        .map(|three| three.join(" "))
        .cycle()
        .map(|text| Node::paragraph(Text::plain(&text)));
    let mut long = paragraphs
        .iter()
        .cycle()
        .map(|text| Node::paragraph(Text::plain(text)));
    let mut nodes = Vec::new();
    for _ in 0..SECTIONS {
        nodes.extend(short.next().map(|node| node.styled(StyleRef::Heading(2))));
        nodes.extend(long.next());
        let table = Node::container(NodeKind::Table);
        let table_id = table.id;
        nodes.push(table);
        for _ in 0..ROWS {
            let row = Node::container(NodeKind::Row).inside(table_id);
            let row_id = row.id;
            nodes.push(row);
            for _ in 0..COLUMNS {
                let cell = Node::container(NodeKind::Cell).inside(row_id);
                let text = short.next().map(|node| node.inside(cell.id));
                nodes.push(cell);
                nodes.extend(text);
            }
        }
        nodes.extend(long.next());
        let callout = Node::container(NodeKind::Callout);
        let inside: Vec<Node> = long
            .by_ref()
            .take(2)
            .map(|node| node.inside(callout.id))
            .collect();
        nodes.push(callout);
        nodes.extend(inside);
        nodes.extend(long.next());
    }
    nodes
}

fn chapter(file: &Path, nodes: Vec<Node>) -> Result<(), Box<dyn Error>> {
    let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))?;
    let started = Instant::now();
    let mut chapter = Chapter::new(
        document,
        &PageSetup::default(),
        scribe_layout::NotePlace::default(),
    )
    .ok_or("the chapter has no pages")?;
    println!("laid out on one thread in {:?}", started.elapsed());
    let mut times = Times::new();
    let mut page = 0;
    let exported = export::<ExportError>(
        file,
        &Details::default(),
        &Cancel::default(),
        |progress| times.note(progress),
        |document| {
            chapter.write_page(document, page, Overlays::default(), |_, _| {})?;
            page += 1;
            if page < chapter.pages {
                return Ok(Filled::Partly);
            }
            for bookmark in chapter.bookmarks(0) {
                document.add_bookmark(bookmark);
            }
            Ok(Filled::Completely)
        },
    )?;
    times.report(&exported);
    Ok(())
}

fn pictures(file: &Path, as_photos: bool) -> Result<(), Box<dyn Error>> {
    let mut times = Times::new();
    let mut making = Duration::ZERO;
    let mut page = 0;
    let exported = export::<ExportError>(
        file,
        &Details::default(),
        &Cancel::default(),
        |progress| times.note(progress),
        |document| {
            let started = Instant::now();
            let picture = picture(page);
            let jpeg = jpeg(&picture)?;
            let bitmap = Arc::new(bitmap(&picture));
            making += started.elapsed();
            let mut frame = Frame::new(1.0);
            frame.layer_mut(Layer::Text).pictures.push(Picture {
                bitmap: bitmap.clone(),
                area: PAPER,
                turn: Turn::None,
            });
            let photos = [Photo {
                bitmap,
                jpeg: Arc::new(jpeg),
            }];
            document.add_page(&Page {
                frame: &frame,
                area: PAPER,
                size: PageSize {
                    width: 600.0,
                    height: 450.0,
                },
                photos: if as_photos { &photos } else { &[] },
                links: &[],
            })?;
            page += 1;
            Ok(if page == PICTURES {
                Filled::Completely
            } else {
                Filled::Partly
            })
        },
    )?;
    println!("making the pictures took {making:?} of the time for pages");
    times.report(&exported);
    Ok(())
}

fn picture(number: usize) -> RgbImage {
    let mut state = number as u32 + 1;
    RgbImage::from_fn(PICTURE_WIDTH, PICTURE_HEIGHT, |x, y| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (state >> 28) as u8;
        let shade = |along: u32, length: u32| (along * 230 / length) as u8 + noise;
        image::Rgb([
            shade(x, PICTURE_WIDTH),
            shade(y, PICTURE_HEIGHT),
            shade((x + y) % 1000, 1000),
        ])
    })
}

fn jpeg(picture: &RgbImage) -> Result<Vec<u8>, PdfError> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY)
        .encode(
            picture,
            picture.width(),
            picture.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|error| PdfError::Other(error.to_string()))?;
    Ok(bytes)
}

fn bitmap(picture: &RgbImage) -> Bitmap {
    let pixels = picture.pixels();
    Bitmap {
        width: picture.width(),
        height: picture.height(),
        rgba: pixels
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
            .collect(),
    }
}
