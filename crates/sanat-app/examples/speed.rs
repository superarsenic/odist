use chapters::Chapter;
use gpui::{
    AppContext, Bounds, Entity, Keystroke, ScaledPixels, TestAppContext, VisualTestContext,
    WindowHandle, px, size,
};
use gpui_component::Root;
use sanat_app::files::{Computer, Project};
use sanat_app::platform::{Folders, TitleBarKind};
use sanat_app::start::prepare;
use sanat_app::window::MainWindow;
use sanat_core::{Document, Id, NodeKind, Position};
use sanat_store::DocumentStore;
use sanat_text::{FontSources, Fonts};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "../../sanat-layout/examples/support/chapters.rs"]
mod chapters;

const NOVEL_WORDS: usize = 200_000;
const RULEBOOK_WORDS: usize = 50_000;
const WIDTH: f32 = 2560.0;
const HEIGHT: f32 = 1440.0;
const KEYS: usize = 200;
const OPENINGS: usize = 9;
const PATIENCE: Duration = Duration::from_secs(20);
const KEY_LIMIT_MS: f64 = 4.0;
const OPENING_LIMIT_MS: f64 = 200.0;

type Outcome = Result<(), Box<dyn Error>>;

struct TestFolders(PathBuf);

impl Folders for TestFolders {
    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    fn documents(&self) -> PathBuf {
        self.0.clone()
    }

    fn former_copies(&self) -> PathBuf {
        self.0.join("former copies")
    }

    fn is_shared(&self, _: &Path) -> bool {
        false
    }
}

struct TestFolder(PathBuf);

impl Drop for TestFolder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

struct Desk {
    project: Entity<Project>,
    cx: VisualTestContext,
}

impl Desk {
    fn new(folder: &Path, cx: &mut TestAppContext) -> Result<Self, Box<dyn Error>> {
        let computer = Arc::new(Computer::new(TestFolders(folder.to_owned())));
        let mut made = None;
        let window: WindowHandle<Root> =
            cx.open_window(size(px(WIDTH), px(HEIGHT)), |window, cx| {
                let fonts = Fonts::new(FontSources::Bundled);
                let project = cx.new(|cx| Project::new(computer, fonts, window, cx));
                made = Some(project.clone());
                let main = cx.new(|cx| MainWindow::new(project, TitleBarKind::Own, window, cx));
                Root::new(main, window, cx)
            });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, _| window.activate_window());
        let mut desk = Self {
            project: made.ok_or("no project")?,
            cx,
        };
        desk.wait_until("the settings are read", |desk| {
            desk.cx
                .read(|cx| desk.project.read(cx).settings().is_some())
        })?;
        Ok(desk)
    }

    fn wait_until(&mut self, what: &str, is_reached: impl Fn(&Self) -> bool) -> Outcome {
        let start = Instant::now();
        loop {
            self.cx.run_until_parked();
            if is_reached(self) {
                return Ok(());
            }
            if start.elapsed() > PATIENCE {
                return Err(format!("it never happened: {what}").into());
            }
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    fn open_book(&mut self, folder: &Path) -> Outcome {
        let book = folder.join("book");
        self.cx.update(|window, cx| {
            self.project
                .update(cx, |project, cx| project.open_folder(book, window, cx));
        });
        let start = Instant::now();
        while self.is_empty() {
            if start.elapsed() > PATIENCE {
                return Err("the chapter did not open".into());
            }
            if !self.cx.executor().tick() {
                std::thread::sleep(Duration::from_micros(100));
            }
        }
        Ok(())
    }

    fn document(&self) -> Option<Document> {
        self.cx.read(|cx| {
            let chapter = self.project.read(cx).current()?;
            let view = chapter.read(cx).view().read(cx);
            Some(view.page().document().clone())
        })
    }

    fn put_caret(&mut self, position: Position) {
        self.cx.update(|window, cx| {
            let chapter = self.project.read(cx).current().cloned();
            if let Some(chapter) = chapter {
                let view = chapter.read(cx).view().clone();
                view.update(cx, |view, cx| {
                    view.with_page(window, cx, |page| page.put_caret(position, false));
                });
            }
        });
        self.cx.run_until_parked();
    }

    fn painted(&mut self) -> Vec<Bounds<ScaledPixels>> {
        self.cx.update(|window, _| {
            let quads = window.painted_quads();
            quads.into_iter().map(|quad| quad.bounds).collect()
        })
    }

    fn press(&mut self, key: &'static str) -> Result<Duration, Box<dyn Error>> {
        let keystroke = Keystroke::parse(key)?;
        let start = Instant::now();
        self.cx
            .update(|window, cx| window.dispatch_keystroke(keystroke, cx));
        Ok(start.elapsed())
    }

    fn close(&mut self) -> Outcome {
        self.cx.update(|window, cx| {
            self.project
                .update(cx, |project, cx| project.finish(window, cx))
        });
        self.wait_until("everything is closed", |desk| {
            desk.cx
                .read(|cx| desk.project.read(cx).settings().is_none() && desk.is_empty())
        })
    }

    fn is_empty(&self) -> bool {
        self.document().is_none()
    }
}

fn judge(name: &str, mut times: Vec<Duration>, limit: f64) -> bool {
    times.sort();
    let in_ms = |time: Duration| time.as_secs_f64() * 1000.0;
    let typical = in_ms(times[times.len() / 2]);
    let slow = in_ms(times[times.len() * 95 / 100]);
    let worst = in_ms(times[times.len() - 1]);
    println!(
        "{name}: median {typical:.2} ms, 95th percentile {slow:.2} ms, slowest {worst:.2} ms, goal {limit} ms"
    );
    slow < limit
}

fn time_opening(
    book: &Book,
    folder: &Path,
    cx: &mut TestAppContext,
) -> Result<bool, Box<dyn Error>> {
    let mut times = Vec::new();
    let mut laid_out = Vec::new();
    for _ in 0..OPENINGS {
        let mut desk = Desk::new(folder, cx)?;
        let before_typing = desk.painted();
        let was_closed = desk.is_empty();
        let start = Instant::now();
        desk.open_book(folder)?;
        desk.press("x")?;
        times.push(start.elapsed());
        let painted = desk.painted();
        desk.cx.run_until_parked();
        laid_out.push(start.elapsed());
        let text = desk.document().ok_or("no chapter")?;
        let first = text.block_at(0).and_then(|block| block.text());
        let is_typed = first.is_some_and(|text| text.as_str().starts_with('x'));
        if !was_closed || !is_typed || painted == before_typing {
            return Err("the opened chapter could not be edited".into());
        }
        desk.press("backspace")?;
        desk.close()?;
    }
    laid_out.sort();
    let all = laid_out[laid_out.len() / 2].as_millis();
    println!(
        "The whole {} is laid out and counted in the background after {all} ms",
        book.name
    );
    Ok(judge(
        &format!(
            "Opening the {} until a typed letter is in the frame",
            book.name
        ),
        times,
        OPENING_LIMIT_MS,
    ))
}

fn time_keys(book: &Book, folder: &Path, cx: &mut TestAppContext) -> Result<bool, Box<dyn Error>> {
    let mut desk = Desk::new(folder, cx)?;
    desk.open_book(folder)?;
    desk.cx.run_until_parked();
    let mut is_fast = true;
    for (place, block) in book.places() {
        desk.put_caret(Position::new(block, 1));
        let before = length_of(&desk, block);
        let mut times = Vec::new();
        for _ in 0..KEYS {
            let painted = desk.painted();
            times.push(desk.press("m")?);
            if desk.painted() == painted {
                return Err("a typed letter is not in the frame".into());
            }
            desk.cx.run_until_parked();
        }
        if length_of(&desk, block) != before + KEYS {
            return Err("some letters were not written".into());
        }
        is_fast &= judge(
            &format!("Key press to finished frame, {place} of the {}", book.name),
            times,
            KEY_LIMIT_MS,
        );
    }
    desk.close()?;
    Ok(is_fast)
}

fn length_of(desk: &Desk, block: Id) -> usize {
    let document = desk.document();
    let node = document.as_ref().and_then(|document| document.node(block));
    let text = node.and_then(|node| node.text());
    text.map_or(0, |text| text.as_str().chars().count())
}

struct Book {
    name: &'static str,
    chapter: Chapter,
}

impl Book {
    fn places(&self) -> Vec<(&'static str, Id)> {
        let chapter = &self.chapter;
        let everywhere = [
            ("start", chapter.first),
            ("middle", chapter.middle),
            ("end", chapter.last),
        ];
        let noted = chapter.noted.map(|id| ("a paragraph with a footnote", id));
        let cell = chapter.middle_cell.map(|id| ("a cell in the middle", id));
        everywhere.into_iter().chain(noted).chain(cell).collect()
    }

    fn table_count(&self) -> usize {
        let document = &self.chapter.document;
        let roots = document.roots().iter();
        let nodes = roots.filter_map(|root| document.node(*root));
        nodes.filter(|node| node.kind == NodeKind::Table).count()
    }

    fn measure(&self, cx: &mut TestAppContext) -> Result<bool, Box<dyn Error>> {
        let folder =
            TestFolder(std::env::temp_dir().join(format!("sanat-speed-{}", Id::generate())));
        std::fs::create_dir_all(folder.0.join("book"))?;
        let document = &self.chapter.document;
        println!(
            "{}: {} words in {} paragraphs, {} tables",
            self.name,
            self.chapter.words,
            document.block_count(),
            self.table_count()
        );
        DocumentStore::create(&folder.0.join("book/Chapter.sana"), document, &[])?.close()?;
        let opens_fast = time_opening(self, &folder.0, cx)?;
        let types_fast = time_keys(self, &folder.0, cx)?;
        Ok(opens_fast && types_fast)
    }
}

fn measure() -> Result<bool, Box<dyn Error>> {
    let books = [
        Book {
            name: "novel",
            chapter: chapters::novel(NOVEL_WORDS)?,
        },
        Book {
            name: "rulebook",
            chapter: chapters::rulebook(RULEBOOK_WORDS)?,
        },
    ];
    let mut cx = TestAppContext::single();
    cx.executor().allow_parking();
    cx.update(prepare)?;
    let mut is_fast = true;
    for book in &books {
        is_fast &= book.measure(&mut cx)?;
    }
    Ok(is_fast)
}

fn main() -> ExitCode {
    match measure() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("A goal was missed");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("The measurement failed: {error}");
            ExitCode::FAILURE
        }
    }
}
