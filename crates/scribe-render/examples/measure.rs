use gpui::{
    AnyWindowHandle, App, AppContext, AsyncApp, Bounds, Context, IntoElement, Render, Styled,
    Window, WindowBounds, WindowOptions, canvas, point, px, size,
};
use scribe_core::Look;
use scribe_render::{FramePainter, PaintSummary};
use scribe_scene::{Color, Fill, Frame, Layer, Point, Rectangle};
use scribe_text::{
    LayoutStyle, LineSpacing, LineSpacingMode, Paint, ParagraphLayout, TextAlignment, Typesetter,
};
use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};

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
const PAINT_LIMIT: f64 = 8.0;
const ZOOM_STEP: f32 = 0.005;
const SCROLLED_PIXELS: f32 = 0.3;
const TYPED_PARAGRAPH: usize = 1;

const WORDS: &str = "the river ran straight through a city of salt and “bridge” keepers, \
    efficient office staff ought to fly quietly at night — 1,234 lanterns went out one after \
    another. Nobody remembers why; only that it came? Съешь же ещё этих мягких французских \
    булок, выпей чаю! Příliš žluťoučký kůň úpěl; Zażółć gęślą jaźń. 😀 🐉 🎲 Quartz jumps vexed \
    by Dwarves (page 56) & Kings: 78% of 90 GOLD";

const TEXT_SIZE: f32 = 15.0;
const LINE_HEIGHT: f32 = 24.0;
const INK: Paint = Paint {
    text: Color::rgb(35, 35, 40),
    highlight: None,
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
    fitted_scale: f32,
    typesetter: Typesetter,
    texts: Vec<String>,
    paragraphs: Vec<ParagraphLayout>,
}

impl Document {
    fn new(fitted_scale: f32) -> Self {
        let mut words = Words {
            list: WORDS.split_whitespace().collect(),
            state: 1,
        };
        let mut typesetter = Typesetter::with_bundled_fonts();
        let texts: Vec<_> = (0..PARAGRAPHS).map(|_| words.paragraph()).collect();
        let paragraphs = texts
            .iter()
            .enumerate()
            .map(|(index, text)| lay_out(&mut typesetter, index, text))
            .collect();
        Self {
            fitted_scale,
            typesetter,
            texts,
            paragraphs,
        }
    }

    fn type_letter(&mut self, step: usize) {
        let text = &mut self.texts[TYPED_PARAGRAPH];
        let letters = ["e", "a", "n", " ", "o", "t"];
        text.insert_str(0, letters[step % letters.len()]);
        self.paragraphs[TYPED_PARAGRAPH] = lay_out(&mut self.typesetter, TYPED_PARAGRAPH, text);
    }

    fn page(&self, scrolled: f32) -> Rc<Frame> {
        Rc::new(self.frame(self.fitted_scale, scrolled))
    }

    fn zoomed(&self, zoom: f32) -> Rc<Frame> {
        Rc::new(self.frame(self.fitted_scale * zoom, 0.0))
    }

    fn frame(&self, scale: f32, scrolled: f32) -> Frame {
        let mut frame = Frame::new(scale);
        frame.layer_mut(Layer::Sheets).fills.push(Fill {
            area: Rectangle::new(0.0, 0.0, WIDTH, HEIGHT),
            color: Color::WHITE,
        });
        let bottom = HEIGHT * self.fitted_scale / scale;
        let mut top = MARGIN - scrolled;
        for paragraph in &self.paragraphs {
            if top < bottom && top + paragraph.height() > 0.0 {
                show(paragraph, top, bottom, &mut frame);
            }
            top += paragraph.height();
        }
        frame
    }
}

fn show(paragraph: &ParagraphLayout, top: f32, bottom: f32, frame: &mut Frame) {
    for (index, line) in paragraph.lines().iter().enumerate() {
        let y = top + line.top;
        if y < bottom && y + line.height > 0.0 {
            let runs = paragraph.glyph_runs(index, Point { x: MARGIN, y }, |_| INK);
            frame.layer_mut(Layer::Text).glyphs.extend(runs);
        }
    }
}

fn lay_out(typesetter: &mut Typesetter, index: usize, text: &str) -> ParagraphLayout {
    let look = match index % 4 {
        1 => Look::BOLD,
        2 => Look::ITALIC,
        _ => Look::default(),
    };
    let style = LayoutStyle {
        size: TEXT_SIZE,
        line_spacing: LineSpacing {
            mode: LineSpacingMode::Exactly,
            value: LINE_HEIGHT,
        },
        look,
        alignment: TextAlignment::Justify,
        ..LayoutStyle::default()
    };
    typesetter.lay_out(text, &style, &[], Some(WIDTH - 2.0 * MARGIN))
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
        report(name, &samples, cache);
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
        println!();
        println!("scrolling on the screen   {rate:.0} frames per second");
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
                "idle                      {painted} paints in {IDLE_TIME:?}, \
                 {changed} because the window changed (limit: no others)"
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

fn print_heading() {
    println!();
    println!("CPU time in ms                painter         whole draw      glyphs   new   limit");
    println!("                              median    95%   median    95%          images");
}

fn report(name: &str, samples: &[Sample], cache: Cache) {
    let (paint_median, paint_slow) = milliseconds(samples.iter().map(|sample| sample.painting));
    let (draw_median, draw_slow) = milliseconds(samples.iter().map(|sample| sample.drawing));
    let made: usize = samples
        .iter()
        .map(|sample| sample.summary.new_glyph_images)
        .sum();
    let glyphs = samples.iter().map(|sample| sample.summary.glyphs).min();
    let limit = match cache {
        Cache::Cold => "none".to_owned(),
        _ if paint_slow < PAINT_LIMIT => format!("{PAINT_LIMIT} ms, kept"),
        _ => format!("{PAINT_LIMIT} ms, MISSED"),
    };
    println!(
        "{name:<28} {paint_median:7.2} {paint_slow:6.2} {draw_median:8.2} {draw_slow:6.2} \
         {:9} {:6}   {limit}",
        glyphs.unwrap_or_default(),
        made / samples.len(),
    );
}

fn describe_computer(window: &Window, cx: &App) {
    println!("system          {}", std::env::consts::OS);
    if !cx.compositor_name().is_empty() {
        println!("window system   {}", cx.compositor_name());
    }
    let cores = std::thread::available_parallelism().map_or(0, usize::from);
    println!("processor       {cores} threads");
    match window.gpu_specs() {
        Some(gpu) => {
            println!("graphics card   {}", gpu.device_name);
            println!("driver          {} {}", gpu.driver_name, gpu.driver_info);
            println!("drawn by        {}", drawn_by(gpu.is_software_emulated));
        }
        None => println!("graphics card   unknown"),
    }
    println!("display scale   {}", window.scale_factor());
    match window.refresh_interval(cx) {
        Some(interval) => println!("refresh rate    {:.0} Hz", 1.0 / interval.as_secs_f64()),
        None => println!("refresh rate    unknown"),
    }
    let extent = device_extent(window);
    println!("window          {} x {} pixels", extent.0, extent.1);
}

fn drawn_by(software: bool) -> &'static str {
    if software {
        "the processor, so drawing says nothing about a real computer"
    } else {
        "the graphics card"
    }
}

fn device_extent(window: &Window) -> (f32, f32) {
    let extent = window.viewport_size();
    let scale = window.scale_factor();
    let pixels = |length: gpui::Pixels| (f32::from(length) * scale).round();
    (pixels(extent.width), pixels(extent.height))
}

fn fitted_scale(window: &Window) -> f32 {
    let (width, height) = device_extent(window);
    (width / WIDTH).min(height / HEIGHT)
}

async fn measure(cx: &mut AsyncApp, bench: Bench, mut document: Document) -> Outcome<()> {
    let page = document.page(0.0);
    let first = bench.draw(cx, |shown| shown.frame = page.clone()).await?;
    Cache::Cold.check("very first paint", first.summary)?;
    print_heading();
    report("very first paint", &[first], Cache::Cold);
    let pixel_share = SCROLLED_PIXELS / document.fitted_scale;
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
            Cache::MostlyWarm,
            |shown, step| {
                shown.frame = document.page(step as f32 * pixel_share);
            },
        )
        .await?;
    bench
        .series(
            cx,
            "scroll by a line",
            WARM_FRAMES,
            Cache::MostlyWarm,
            |shown, step| {
                shown.frame = document.page(step as f32 * LINE_HEIGHT);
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
                shown.frame = document.page(0.0);
            },
        )
        .await?;
    bench
        .series(cx, "zoom step", COLD_FRAMES, Cache::Cold, |shown, step| {
            let zoom = 1.0 - (step + 1) as f32 * ZOOM_STEP;
            shown.frame = document.zoomed(zoom);
        })
        .await?;
    let page = document.page(0.0);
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
    cx.update_window(handle, |_, window, _| {
        let scale = window.scale_factor();
        window.resize(size(px(WIDTH / scale), px(HEIGHT / scale)));
    })
    .map_err(|error| error.to_string())?;
    cx.background_executor().timer(SETTLING_TIME).await;
    let (page, paints, scale) = window
        .update(cx, |page, window, cx| {
            describe_computer(window, cx);
            (cx.entity(), page.paints.clone(), fitted_scale(window))
        })
        .map_err(|error| error.to_string())?;
    let bench = Bench {
        window: handle,
        page,
        paints,
    };
    measure(cx, bench, Document::new(scale)).await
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
