mod about_dialog;
mod block_field_row;
mod block_styles_dialog;
mod box_choices;
mod box_form;
mod box_tab;
mod brand_note;
mod button;
mod carried_pictures;
mod chapter_index;
mod character_choices;
mod character_form;
mod choice_row;
mod chooser;
mod color_chooser;
mod color_mixer;
mod commands;
mod community_warning;
mod contents_tab;
mod details_dialog;
mod dialogs;
mod export_dialog;
mod exporting;
mod extension_blocks;
mod extension_tab;
mod extensions;
mod fields;
mod find_bar;
mod image_tab;
mod installed_extensions;
mod key_file;
mod key_hints;
mod key_list;
mod label_field;
mod languages;
mod links;
mod links_tab;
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
mod project_search;
mod quiet;
mod review_offer;
mod revisions;
mod revisions_dialog;
mod running_extensions;
mod search;
mod settings_panel;
mod shortcut_field;
mod sidebar;
mod size_picker;
mod spelling;
mod splits;
mod start_screen;
mod status;
mod style_form;
mod style_key;
mod style_offer;
mod styles_dialog;
mod tab_rail;
mod tab_stops_field;
mod table_fields;
mod table_form;
mod table_gallery;
mod table_sample;
mod tag_index;
mod tags;
mod tags_tab;
mod text_form;
mod text_tip;
mod toolbar;
mod trail;
mod update_notice;
mod vault_dialog;
mod versions;
mod vim;
mod window_title;
mod word_count;

use crate::commands::bindings_in;
use crate::files::{Computer, OpenProjects, Project};
use crate::start::after_first_frame;
use crate::updates::updates;
pub(crate) use button::button;
pub(crate) use color_chooser::{ColorChooser, ColorEvent};
use gpui::{
    App, AppContext, Bounds, Result, Task, TitlebarOptions, Window, WindowBounds,
    WindowDecorations, WindowHandle, WindowOptions, point, px, size,
};
use gpui_component::{Root, TitleBar};
use main_window::NAME;
pub(crate) use menu_bar::below;
use odist_commands::Place;
use odist_text::Fonts;
use odist_update::has_update_failed;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub use export_dialog::ExportDialog;
pub use main_window::MainWindow;

const WIDTH: f32 = 1120.0;
const HEIGHT: f32 = 800.0;
const SMALLEST_WIDTH: f32 = 640.0;
const SMALLEST_HEIGHT: f32 = 320.0;
const STEP_ASIDE: f32 = 32.0;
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
    key_list::bind_keys(cx);
    palette::bind_keys(cx);
    project_search::bind_keys(cx)?;
    settings_panel::bind_keys(cx);
    versions::bind_keys(cx);
    tags_tab::bind_keys(cx);
    label_field::bind_keys(cx);
    size_picker::bind_keys(cx);
    start_screen::bind_keys(cx);
    Ok(())
}

fn window_icon() -> Option<Arc<image::RgbaImage>> {
    let icon = image::load_from_memory(include_bytes!("../../assets/brand/window.png")).ok()?;
    Some(Arc::new(icon.into_rgba8()))
}

fn in_the_middle(cx: &App) -> WindowBounds {
    let extent = size(px(WIDTH), px(HEIGHT));
    WindowBounds::Windowed(Bounds::centered(None, extent, cx))
}

fn beside(window: &Window, cx: &App) -> WindowBounds {
    match window.window_bounds() {
        WindowBounds::Windowed(bounds) => WindowBounds::Windowed(Bounds {
            origin: bounds.origin + point(px(STEP_ASIDE), px(STEP_ASIDE)),
            size: bounds.size,
        }),
        _ => in_the_middle(cx),
    }
}

fn options(bounds: WindowBounds) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(bounds),
        window_min_size: Some(size(px(SMALLEST_WIDTH), px(SMALLEST_HEIGHT))),
        window_decorations: Some(WindowDecorations::Client),
        titlebar: Some(TitlebarOptions {
            title: Some(NAME.into()),
            appears_transparent: true,
            ..TitleBar::title_bar_options()
        }),
        icon: window_icon(),
        ..TitleBar::window_options()
    }
}

pub fn open(
    computer: Arc<Computer>,
    fonts: Fonts,
    wanted: Option<PathBuf>,
    cx: &mut App,
) -> Task<Result<WindowHandle<Root>>> {
    OpenProjects::begin(cx);
    let families = fonts.clone();
    let opening = open_window(computer, fonts, wanted, in_the_middle(cx), cx);
    cx.spawn(async move |cx| {
        let opened = opening.await?;
        opened.update(cx, |root, window, cx| {
            after_first_frame(window, move |cx| {
                let reading = cx.background_spawn(async { families.read_every_family() });
                reading.detach();
                finish_update(cx);
            });
            let main = root.view().clone().downcast::<MainWindow>();
            let Ok(main) = main else {
                return;
            };
            main.update(cx, |main, cx| {
                main.project().update(cx, |project, cx| project.recover(cx));
                if has_update_failed() {
                    main.tell(UPDATE_FAILED, cx);
                }
            });
        })?;
        Ok(opened)
    })
}

fn open_window(
    computer: Arc<Computer>,
    fonts: Fonts,
    wanted: Option<PathBuf>,
    bounds: WindowBounds,
    cx: &mut App,
) -> Task<Result<WindowHandle<Root>>> {
    cx.open_window(options(bounds), move |window, cx| {
        window.set_window_title(NAME);
        let project = cx.new(|cx| Project::new(computer, fonts, window, cx));
        project.update(cx, |project, cx| match wanted {
            Some(file) if file.is_file() => project.open_file(file, window, cx),
            Some(folder) => project.open_folder(folder, window, cx),
            None => project.open_last_if_wanted(window, cx),
        });
        let main = cx.new(|cx| MainWindow::new(project, window, cx));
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
