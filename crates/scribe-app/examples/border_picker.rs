use gpui::{
    App, AppContext, AsyncApp, Bounds, Context, Entity, IntoElement, ParentElement, Render, Result,
    Styled, Subscription, Task, TaskExt, Window, WindowBounds, WindowHandle, WindowOptions, div,
    px, size,
};
use gpui_component::Root;
use scribe_app::borders::{BorderLine, BorderPicker, LineKind};
use scribe_app::commands::Run;
use scribe_app::start::run;
use scribe_app::theme::{PALETTES, Theme};
use scribe_app::trial::{SampleTable, SampleTarget, table_drawing};
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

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
        let drawing = table_drawing(self.table.clone(), cx);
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

fn start(is_dark: bool, picture: Option<PathBuf>, commands: Vec<String>, cx: &mut App) {
    Theme::new(&PALETTES[0], is_dark, false).apply(cx);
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

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let is_dark = arguments.next().is_none_or(|mode| mode != "light");
    let picture = arguments.next().map(PathBuf::from);
    let commands = arguments.collect();
    run(gpui_platform::application(), move |cx| {
        start(is_dark, picture, commands, cx);
    })
}
