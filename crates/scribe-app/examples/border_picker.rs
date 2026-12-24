use gpui::{
    App, AppContext, AsyncApp, Bounds, Context, Entity, Hsla, IntoElement, ParentElement, Pixels,
    Render, Result, Styled, Subscription, Task, TaskExt, Window, WindowBounds, WindowHandle,
    WindowOptions, canvas, div, point, px, rgb, size,
};
use gpui_component::Root;
use sample_table::{Place, SampleTable, SampleTarget};
use scribe_app::assets::Assets;
use scribe_app::borders::{BorderLine, BorderPicker, LineKind, bind_keys};
use scribe_app::commands::Run;
use scribe_app::theme::{PALETTES, Theme};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

#[path = "shared/sample_table.rs"]
mod sample_table;

const TABLE_WIDTH: f32 = 330.0;
const TABLE_HEIGHT: f32 = 200.0;
const POINT: f32 = 4.0 / 3.0;
const DASHES: f32 = 3.0;
const STEP_TIME: Duration = Duration::from_millis(100);
const SETTLING_TIME: Duration = Duration::from_millis(700);

struct Page {
    table: Entity<SampleTable>,
    picker: Entity<BorderPicker>,
    _redraw: Subscription,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let table = self.table.clone();
        let ink = theme.text;
        let drawing = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| paint(table.read(cx), bounds, ink, window),
        )
        .w(px(TABLE_WIDTH))
        .h(px(TABLE_HEIGHT));
        div()
            .size_full()
            .flex()
            .bg(theme.background)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(drawing),
            )
            .child(
                div()
                    .w(px(320.0))
                    .h_full()
                    .p(px(16.0))
                    .bg(theme.surface)
                    .border_l_1()
                    .border_color(theme.border)
                    .child(self.picker.clone()),
            )
    }
}

fn paint(table: &SampleTable, bounds: Bounds<Pixels>, ink: Hsla, window: &mut Window) {
    let cell = size(
        TABLE_WIDTH / table.columns as f32,
        TABLE_HEIGHT / table.rows as f32,
    );
    for (place, _) in table.places() {
        let line = table.line(place);
        let (row, column, is_horizontal) = match place {
            Place::Above { row, column } => (row, column, true),
            Place::Before { row, column } => (row, column, false),
        };
        let start = point(column as f32 * cell.width, row as f32 * cell.height);
        let length = if is_horizontal {
            cell.width
        } else {
            cell.height
        };
        for (along, across, extent, thickness) in pieces(line, length) {
            let (offset, area) = if is_horizontal {
                (point(along, across), size(extent, thickness))
            } else {
                (point(across, along), size(thickness, extent))
            };
            let corner = bounds.origin + point(px(start.x + offset.x), px(start.y + offset.y));
            let color = line.color.map_or(ink, |color| rgb(color.0).into());
            window.paint_quad(gpui::fill(
                Bounds::new(corner, size(px(area.width), px(area.height))),
                color,
            ));
        }
    }
}

fn pieces(line: BorderLine, length: f32) -> Vec<(f32, f32, f32, f32)> {
    let width = (line.width as f32 * POINT).max(1.0);
    let half = width / 2.0;
    let dashes = |dash: f32| {
        let count = (length / (2.0 * dash)).floor() as usize;
        (0..count)
            .map(|index| (index as f32 * 2.0 * dash, -half, dash, width))
            .collect()
    };
    match line.kind {
        LineKind::NoLine => Vec::new(),
        LineKind::Solid => vec![(-half, -half, length + width, width)],
        LineKind::Dashed => dashes(width * DASHES),
        LineKind::Dotted => dashes(width),
        LineKind::Double => vec![
            (0.0, -half, length, width / 3.0),
            (0.0, half - width / 3.0, length, width / 3.0),
        ],
    }
}

fn start(is_dark: bool, picture: Option<PathBuf>, commands: Vec<String>, cx: &mut App) {
    gpui_component::init(cx);
    Theme::new(&PALETTES[0], is_dark).apply(cx);
    bind_keys(cx);
    let extent = size(px(760.0), px(360.0));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, extent, cx))),
        focus: picture.is_none(),
        ..Default::default()
    };
    let window = cx.open_window(options, |window, cx| {
        window.set_window_title("Table borders");
        let line = BorderLine {
            kind: LineKind::Solid,
            width: 0.5,
            color: None,
        };
        let table = cx.new(|_| SampleTable::new(3, 3, line));
        let target = Rc::new(SampleTarget(table.clone()));
        let picker = cx.new(|cx| BorderPicker::new(target, window, cx));
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        let page = cx.new(|cx| Page {
            _redraw: cx.observe(&table, |_, _, cx| cx.notify()),
            table,
            picker,
        });
        cx.new(|cx| Root::new(page, window, cx))
    });
    let Some(path) = picture else {
        window.detach_and_log_err(cx);
        return;
    };
    cx.spawn(async move |cx| {
        if let Err(error) = photograph(window, commands, path, cx).await {
            eprintln!("{error}");
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

async fn photograph(
    window: Task<Result<WindowHandle<Root>>>,
    commands: Vec<String>,
    path: PathBuf,
    cx: &mut AsyncApp,
) -> Result<()> {
    let window = window.await?;
    for command in commands {
        cx.background_executor().timer(STEP_TIME).await;
        let run = Run {
            command: command.into(),
        };
        window.update(cx, |_, window, cx| {
            window.dispatch_action(Box::new(run), cx);
        })?;
    }
    cx.background_executor().timer(SETTLING_TIME).await;
    cx.update_window(window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
        window.render_to_image()?.save(&path)?;
        Ok(())
    })?
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let is_dark = arguments.next().is_none_or(|mode| mode != "light");
    let picture = arguments.next().map(PathBuf::from);
    let commands = arguments.collect();
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx| start(is_dark, picture, commands, cx));
}
