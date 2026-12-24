use gpui::{
    AnyWindowHandle, App, AppContext, AsyncApp, Bounds, Context, IntoElement, Render, Styled,
    Window, WindowBounds, WindowOptions, canvas, point, px, size,
};
use parley::{Alignment, FontStyle, FontWeight};
use scribe_render::{FramePainter, PaintSummary};
use scribe_scene::{Color, Fill, Frame, Layer, Point, Rectangle, Turn};
use shared::{Look, Paragraph, Writer};
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[path = "shared/writer.rs"]
mod shared;

const WIDTH: f32 = 2560.0;
const HEIGHT: f32 = 1440.0;
const MARGIN: f32 = 60.0;
const FEWEST_GLYPHS: usize = 12_000;
const PARAGRAPHS: usize = 120;
const WORDS_IN_PARAGRAPH: usize = 170;
const WARM_FRAMES: usize = 200;
const COLD_FRAMES: usize = 30;
const PAUSE: Duration = Duration::from_millis(8);
const SETTLING_TIME: Duration = Duration::from_millis(500);
const IDLE_TIME: Duration = Duration::from_secs(3);
const IDLE_ATTEMPTS: usize = 4;
const LIVE_TIME: Duration = Duration::from_secs(3);
const TYPED_PARAGRAPH: usize = 1;

const WORDS: &str = "the river ran straight through a city of salt and “bridge” keepers, \
    efficient office staff ought to fly quietly at night — 1,234 lanterns went out one after \
    another. Nobody remembers why; only that it came? Съешь же ещё этих мягких французских \
    булок, выпей чаю! Příliš žluťoučký kůň úpěl; Zażółć gęślą jaźń. 😀 🐉 🎲 Quartz jumps vexed \
    by Dwarves (page 56) & Kings: 78% of 90 GOLD";

const BODY: Look<'static> = Look {
    family: "Georgia, serif",
    size: 15.0,
    line_height: 1.6,
    weight: FontWeight::NORMAL,
    style: FontStyle::Normal,
    alignment: Alignment::Justify,
    turn: Turn::None,
    color: Color::rgb(35, 35, 40),
};

struct Words {
    list: Vec<&'static str>,
    state: u32,
}

impl Words {
    fn next(&mut self) -> &'static str {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.list[(self.state >> 16) as usize % self.list.len()]
    }

    fn paragraph(&mut self) -> String {
        let words: Vec<_> = (0..WORDS_IN_PARAGRAPH).map(|_| self.next()).collect();
        words.join(" ")
    }
}

struct Document {
    writer: Writer,
    texts: Vec<String>,
    paragraphs: Vec<Paragraph>,
}

impl Document {
    fn new() -> Self {
        let mut words = Words {
            list: WORDS.split_whitespace().collect(),
            state: 1,
        };
        let mut writer = Writer::new();
        let texts: Vec<_> = (0..PARAGRAPHS).map(|_| words.paragraph()).collect();
        let paragraphs = texts
            .iter()
            .enumerate()
            .map(|(index, text)| lay_out(&mut writer, index, text))
            .collect();
        Self {
            writer,
            texts,
            paragraphs,
        }
    }

    fn type_letter(&mut self, step: usize) {
        let text = &mut self.texts[TYPED_PARAGRAPH];
        let letters = ["e", "a", "n", " ", "o", "t"];
        text.insert_str(0, letters[step % letters.len()]);
        self.paragraphs[TYPED_PARAGRAPH] = lay_out(&mut self.writer, TYPED_PARAGRAPH, text);
    }

    fn frame(&self, scale: f32, scrolled: f32) -> Frame {
        let mut frame = Frame::new(scale);
        frame.layer_mut(Layer::Sheets).fills.push(Fill {
            area: Rectangle::new(0.0, 0.0, WIDTH, HEIGHT),
            color: Color::WHITE,
        });
        let mut top = MARGIN - scrolled;
        for paragraph in &self.paragraphs {
            if top < HEIGHT / scale && top + paragraph.height > 0.0 {
                paragraph.show(&mut frame, Point { x: MARGIN, y: top });
            }
            top += paragraph.height;
        }
        frame
    }
}

fn lay_out(writer: &mut Writer, index: usize, text: &str) -> Paragraph {
    let look = match index % 4 {
        1 => Look {
            weight: FontWeight::BOLD,
            ..BODY
        },
        2 => Look {
            style: FontStyle::Italic,
            ..BODY
        },
        _ => BODY,
    };
    writer.lay_out(text, &look, WIDTH - 2.0 * MARGIN)
}

#[derive(Clone, Copy)]
struct Sample {
    painting: Duration,
    drawing: Duration,
    summary: PaintSummary,
}

#[derive(Default)]
struct Paints {
    count: usize,
    last: Option<(Duration, PaintSummary)>,
    error: Option<String>,
    status: Option<WindowStatus>,
    status_changes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WindowStatus {
    active: bool,
    hovered: bool,
    size: gpui::Size<gpui::Pixels>,
}

impl WindowStatus {
    fn of(window: &Window) -> Self {
        Self {
            active: window.is_window_active(),
            hovered: window.is_window_hovered(),
            size: window.viewport_size(),
        }
    }
}

struct Page {
    frame: Rc<Frame>,
    painter: Rc<RefCell<FramePainter>>,
    paints: Rc<RefCell<Paints>>,
    offset: f32,
    scrolls_by_itself: bool,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.scrolls_by_itself {
            self.offset -= 1.0;
            window.request_animation_frame();
        }
        let frame = self.frame.clone();
        let painter = self.painter.clone();
        let paints = self.paints.clone();
        let offset = px(self.offset);
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let origin = bounds.origin + point(px(0.0), offset);
                let start = Instant::now();
                let result = painter.borrow_mut().paint(&frame, origin, window);
                let duration = start.elapsed();
                let mut paints = paints.borrow_mut();
                paints.count += 1;
                let status = WindowStatus::of(window);
                if paints.status.replace(status) != Some(status) {
                    paints.status_changes += 1;
                }
                match result {
                    Ok(summary) => paints.last = Some((duration, summary)),
                    Err(error) => paints.error = Some(error.to_string()),
                }
            },
        )
        .size_full()
    }
}

struct Bench {
    window: AnyWindowHandle,
    page: gpui::Entity<Page>,
    paints: Rc<RefCell<Paints>>,
}

type Outcome<T> = Result<T, String>;

impl Bench {
    async fn draw(&self, cx: &mut AsyncApp, change: impl FnOnce(&mut Page)) -> Outcome<Sample> {
        cx.background_executor().timer(PAUSE).await;
        self.page.update(cx, |page, cx| {
            change(page);
            cx.notify();
        });
        self.paints.borrow_mut().last = None;
        let before = self.paints.borrow().count;
        let drawing = cx
            .update_window(self.window, |_, window, cx| timed_draw(window, cx))
            .map_err(|error| error.to_string())?;
        let paints = self.paints.borrow();
        if let Some(error) = &paints.error {
            return Err(error.clone());
        }
        if paints.count != before + 1 {
            return Err(format!("painted {} times", paints.count - before));
        }
        let (painting, summary) = paints.last.ok_or("nothing was painted")?;
        if summary.glyphs < FEWEST_GLYPHS || summary.missing_glyphs > 0 {
            return Err(format!("not a full page: {summary:?}"));
        }
        Ok(Sample {
            painting,
            drawing,
            summary,
        })
    }

    fn shown_frame(&self, cx: &mut AsyncApp) -> Rc<Frame> {
        self.page.update(cx, |page, _| page.frame.clone())
    }

    async fn series(
        &self,
        cx: &mut AsyncApp,
        name: &str,
        count: usize,
        cache: Cache,
        mut change: impl FnMut(&mut Page, usize),
    ) -> Outcome<()> {
        let mut samples = Vec::with_capacity(count);
        for step in 0..count {
            let before = self.shown_frame(cx);
            let sample = self.draw(cx, |page| change(page, step)).await?;
            if cache == Cache::MostlyWarm && step > 0 && self.shown_frame(cx) == before {
                return Err(format!("{name}: the page did not change"));
            }
            cache.check(name, sample.summary)?;
            samples.push(sample);
        }
        report(name, &samples);
        Ok(())
    }

    async fn live_scrolling(&self, cx: &mut AsyncApp) -> Outcome<()> {
        let before = self.paints.borrow().count;
        let start = Instant::now();
        self.let_scroll(cx, true);
        cx.background_executor().timer(LIVE_TIME).await;
        self.let_scroll(cx, false);
        let painted = self.paints.borrow().count - before;
        let rate = painted as f32 / start.elapsed().as_secs_f32();
        let status = self.paints.borrow().status;
        println!(
            "{:<28} {rate:.0} frames per second, {status:?}",
            "scrolling on the screen"
        );
        if painted < 30 {
            return Err(format!("only {painted} frames reached the window"));
        }
        Ok(())
    }

    fn let_scroll(&self, cx: &mut AsyncApp, scrolls: bool) {
        self.page.update(cx, |page, cx| {
            page.offset = 0.0;
            page.scrolls_by_itself = scrolls;
            cx.notify();
        });
    }

    async fn idle(&self, cx: &mut AsyncApp) -> Outcome<()> {
        for _ in 0..IDLE_ATTEMPTS {
            cx.background_executor().timer(SETTLING_TIME).await;
            let (paints, changes) = self.counts();
            cx.background_executor().timer(IDLE_TIME).await;
            let painted = self.counts().0 - paints;
            let changed = self.counts().1 - changes;
            println!(
                "{:<28} {painted} paints in {IDLE_TIME:?}, {changed} for a changed window state",
                "idle"
            );
            if painted > changed {
                return Err("painted while idle".into());
            }
            if painted == 0 {
                return Ok(());
            }
        }
        Err("the window was never left alone".into())
    }

    fn counts(&self) -> (usize, usize) {
        let paints = self.paints.borrow();
        (paints.count, paints.status_changes)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Cache {
    Warm,
    MostlyWarm,
    Cold,
}

impl Cache {
    fn check(self, name: &str, summary: PaintSummary) -> Outcome<()> {
        let made = summary.new_glyph_images;
        let as_expected = match self {
            Self::Warm => made == 0,
            Self::MostlyWarm => made < 300,
            Self::Cold => made > 300,
        };
        if as_expected {
            Ok(())
        } else {
            Err(format!("{name}: {made} new glyph images"))
        }
    }
}

fn timed_draw(window: &mut Window, cx: &mut App) -> Duration {
    let start = Instant::now();
    window.draw(cx).clear(cx);
    start.elapsed()
}

fn milliseconds(durations: impl Iterator<Item = Duration>) -> (f64, f64) {
    let mut sorted: Vec<_> = durations.collect();
    sorted.sort_unstable();
    let at = |share: usize| sorted[(sorted.len() * share / 100).min(sorted.len() - 1)];
    let to_milliseconds = |duration: Duration| duration.as_secs_f64() * 1000.0;
    (to_milliseconds(at(50)), to_milliseconds(at(95)))
}

fn report(name: &str, samples: &[Sample]) {
    let (paint_median, paint_slow) = milliseconds(samples.iter().map(|sample| sample.painting));
    let (draw_median, draw_slow) = milliseconds(samples.iter().map(|sample| sample.drawing));
    let made: usize = samples
        .iter()
        .map(|sample| sample.summary.new_glyph_images)
        .sum();
    let glyphs = samples.iter().map(|sample| sample.summary.glyphs).min();
    println!(
        "{name:<28} painter {paint_median:6.2} / {paint_slow:6.2} ms, \
         whole draw {draw_median:6.2} / {draw_slow:6.2} ms, \
         glyphs {}, new images per frame {}",
        glyphs.unwrap_or_default(),
        made / samples.len(),
    );
}

async fn measure(cx: &mut AsyncApp, bench: Bench, mut document: Document) -> Outcome<()> {
    let page = Rc::new(document.frame(1.0, 0.0));
    let first = bench.draw(cx, |shown| shown.frame = page.clone()).await?;
    Cache::Cold.check("very first paint", first.summary)?;
    report("very first paint", &[first]);
    let cold = |shown: &mut Page, _| shown.painter = Rc::default();
    bench
        .series(cx, "empty cache", COLD_FRAMES, Cache::Cold, cold)
        .await?;
    bench
        .series(cx, "unchanged", WARM_FRAMES, Cache::Warm, |_, _| {})
        .await?;
    bench
        .series(
            cx,
            "scroll by 0.3 pixels",
            WARM_FRAMES,
            Cache::Warm,
            |shown, step| {
                shown.frame = Rc::new(document.frame(1.0, step as f32 * 0.3));
            },
        )
        .await?;
    let line = BODY.size * BODY.line_height;
    bench
        .series(
            cx,
            "scroll by a line",
            WARM_FRAMES,
            Cache::MostlyWarm,
            |shown, step| {
                shown.frame = Rc::new(document.frame(1.0, step as f32 * line));
            },
        )
        .await?;
    bench
        .series(
            cx,
            "type a letter",
            WARM_FRAMES,
            Cache::MostlyWarm,
            |shown, step| {
                document.type_letter(step);
                shown.frame = Rc::new(document.frame(1.0, 0.0));
            },
        )
        .await?;
    bench
        .series(cx, "zoom step", COLD_FRAMES, Cache::Cold, |shown, step| {
            let scale = 1.0 - (step + 1) as f32 * 0.005;
            shown.frame = Rc::new(document.frame(scale, 0.0));
        })
        .await?;
    let page = Rc::new(document.frame(1.0, 0.0));
    bench.draw(cx, |shown| shown.frame = page).await?;
    bench.live_scrolling(cx).await?;
    bench.idle(cx).await
}

async fn run(
    cx: &mut AsyncApp,
    window: gpui::Task<gpui::Result<gpui::WindowHandle<Page>>>,
) -> Outcome<()> {
    let window = window.await.map_err(|error| error.to_string())?;
    let handle: AnyWindowHandle = window.into();
    let wanted = size(px(WIDTH), px(HEIGHT));
    cx.update_window(handle, |_, window, _| window.resize(wanted))
        .map_err(|error| error.to_string())?;
    cx.background_executor().timer(SETTLING_TIME).await;
    let (page, paints) = window
        .update(cx, |page, window, cx| {
            println!(
                "window {:?} at display scale {}",
                window.viewport_size(),
                window.scale_factor()
            );
            (cx.entity(), page.paints.clone())
        })
        .map_err(|error| error.to_string())?;
    let bench = Bench {
        window: handle,
        page,
        paints,
    };
    measure(cx, bench, Document::new()).await
}

fn main() -> ExitCode {
    let failed = Rc::new(RefCell::new(true));
    let result = failed.clone();
    gpui_platform::application().run(move |cx| {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(WIDTH), px(HEIGHT)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            inactive_frame_interval: None,
            ..Default::default()
        };
        let window = cx.open_window(options, |_, cx| {
            cx.new(|_| Page {
                frame: Rc::new(Frame::new(1.0)),
                painter: Rc::default(),
                paints: Rc::default(),
                offset: 0.0,
                scrolls_by_itself: false,
            })
        });
        cx.spawn(async move |cx| {
            match run(cx, window).await {
                Ok(()) => *result.borrow_mut() = false,
                Err(error) => eprintln!("the measurement failed: {error}"),
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    if *failed.borrow() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
