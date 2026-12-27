mod about_dialog;
mod block_field_row;
mod block_styles_dialog;
mod box_choices;
mod box_form;
mod box_tab;
mod button;
mod carried_pictures;
mod character_choices;
mod character_form;
mod choice_row;
mod chooser;
mod color_chooser;
mod color_mixer;
mod commands;
mod details_dialog;
mod dialogs;
mod export_dialog;
mod exporting;
mod extension_blocks;
mod fields;
mod find_bar;
mod image_tab;
mod installed_extensions;
mod key_file;
mod key_hints;
mod label_field;
mod languages;
mod links;
mod main_window;
mod menu_bar;
mod name_field;
mod overview;
mod own_styles;
mod page_form;
mod palette;
mod palette_entries;
mod panel_actions;
mod panel_widths;
mod paragraph_fields;
mod preferences_dialog;
mod quiet;
mod review_offer;
mod revisions;
mod revisions_dialog;
mod search;
mod settings_panel;
mod shortcut_field;
mod sidebar;
mod size_picker;
mod splits;
mod start_screen;
mod status;
mod style_form;
mod style_key;
mod style_offer;
mod styles_dialog;
mod table_fields;
mod table_form;
mod table_gallery;
mod table_sample;
mod text_form;
mod text_tip;
mod toolbar;
mod update_notice;
mod versions;
mod vim;
mod window_title;
mod word_count;

use crate::commands::bindings_in;
use crate::files::{Computer, Project};
use crate::platform::TitleBarKind;
use crate::start::after_first_frame;
use crate::updates::updates;
pub(crate) use button::button;
pub(crate) use color_chooser::{ColorChooser, ColorEvent};
use gpui::{
    App, AppContext, Bounds, Result, Task, TitlebarOptions, WindowBounds, WindowHandle,
    WindowOptions, px, size,
};
use gpui_component::{Root, TitleBar};
use main_window::NAME;
pub(crate) use menu_bar::below;
use odist_commands::Place;
use odist_text::Fonts;
use odist_update::has_update_failed;
use odist_workspace::{ComputerSettings, Switch};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub use export_dialog::ExportDialog;
pub use main_window::MainWindow;

const WIDTH: f32 = 1120.0;
const HEIGHT: f32 = 800.0;
const SMALLEST_WIDTH: f32 = 640.0;
const SMALLEST_HEIGHT: f32 = 320.0;
const TIMES_TO_TIDY: usize = 10;
const BETWEEN_TIDYING: Duration = Duration::from_secs(1);
const UPDATE_FAILED: &str = "The new version could not be started. This is the former one.";

pub fn bind_keys(cx: &mut App) -> Result<()> {
    let bindings = bindings_in(Place::Window, main_window::KEYS, cx)?;
    cx.bind_keys(bindings);
    crate::editor::bind_keys(cx);
    about_dialog::bind_keys(cx);
    chooser::bind_keys(cx);
    color_chooser::bind_keys(cx);
    dialogs::bind_keys(cx);
    fields::bind_keys(cx);
    find_bar::bind_keys(cx)?;
    palette::bind_keys(cx);
    settings_panel::bind_keys(cx);
    versions::bind_keys(cx);
    label_field::bind_keys(cx);
    size_picker::bind_keys(cx);
    start_screen::bind_keys(cx);
    Ok(())
}

fn options(bar: TitleBarKind, cx: &App) -> WindowOptions {
    let extent = size(px(WIDTH), px(HEIGHT));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, extent, cx))),
        window_min_size: Some(size(px(SMALLEST_WIDTH), px(SMALLEST_HEIGHT))),
        window_decorations: Some(bar.decorations()),
        titlebar: Some(TitlebarOptions {
            title: Some(NAME.into()),
            appears_transparent: bar == TitleBarKind::Own,
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

pub fn open(
    computer: Arc<Computer>,
    fonts: Fonts,
    wanted: Option<PathBuf>,
    cx: &mut App,
) -> Task<Result<WindowHandle<Root>>> {
    let folders = &computer.folders;
    let is_system_wanted = ComputerSettings::was_on(
        &folders.data(),
        &computer.work_folder(),
        Switch::SystemTitleBar,
    );
    let bar = TitleBarKind::wanted(is_system_wanted);
    let options = options(bar, cx);
    cx.open_window(options, move |window, cx| {
        window.set_window_title(NAME);
        let families = fonts.clone();
        after_first_frame(window, move |cx| {
            let reading = cx.background_spawn(async { families.read_every_family() });
            reading.detach();
            finish_update(cx);
        });
        let project = cx.new(|cx| Project::new(computer, fonts, window, cx));
        project.update(cx, |project, cx| {
            project.recover(cx);
            match wanted {
                Some(file) if file.is_file() => project.open_file(file, window, cx),
                Some(folder) => project.open_folder(folder, window, cx),
                None => project.open_last_if_wanted(window, cx),
            }
        });
        let main = cx.new(|cx| MainWindow::new(project, bar, window, cx));
        if has_update_failed() {
            main.update(cx, |main, cx| main.tell(UPDATE_FAILED, cx));
        }
        cx.new(|cx| Root::new(main, window, cx))
    })
}

fn finish_update(cx: &App) {
    let Some(updates) = updates(cx) else {
        return;
    };
    let pause = cx.background_executor().clone();
    cx.background_spawn(async move {
        if let Err(error) = updates.confirm_start() {
            eprintln!("The former version cannot be told that this one started: {error}");
        }
        for _ in 0..TIMES_TO_TIDY {
            if updates.tidy().is_ok() {
                return;
            }
            pause.timer(BETWEEN_TIDYING).await;
        }
    })
    .detach();
}
