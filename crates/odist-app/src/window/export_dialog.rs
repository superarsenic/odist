use super::button::{button, tick_mark};
use super::dialogs::{Dismiss, error_text, heading, styled_frame};
use super::fields::{DISABLED_OPACITY, section};
use crate::editor::PagePreview;
use crate::files::{ExportEnd, Problem, Project, ProjectEvent};
use crate::platform::{Chosen, dialogs, room_in};
use crate::theme::{Theme, small_font_size};
use crate::theme::{in_units, on_screen};
use crate::theme::{px, row_height, space};
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, Role,
    ScrollHandle, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription, Task,
    Toggled, Window, div, point, prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use gpui_component::FocusTrapElement;
use gpui_component::scroll::ScrollableElement;
use odist_core::StyleSheet;
use odist_interchange::{MarkdownChoices, assets_used_by, portable_name};
use odist_text::BUNDLED_FIXED_WIDTH;
use odist_workspace::{
    ChapterContents, ExportPlan, ExportTarget, Format, ProjectPath, as_exported, image_folder_for,
    listed_alone, preview_of, text_of,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const CHANGES_ACCEPTED: &str = "Tracked changes are exported as accepted.";
const WIDTH: f32 = 920.0;
const HEIGHT: f32 = 700.0;
const AROUND: f32 = 32.0;
const LIST_WIDTH: f32 = 260.0;
const ROW: f32 = 32.0;
const SCROLLED_LINE: f32 = 40.0;
const SCROLLED_SHARE: f32 = 0.9;
const TO_THE_END: f32 = 1.0e9;
const FAILED: &str = "The export failed";

pub struct ExportClosed;

struct Replacing {
    place: PathBuf,
    files: Vec<PathBuf>,
}

type Reading = Task<(ProjectPath, Result<ChapterContents, String>)>;

pub struct ExportDialog {
    project: Entity<Project>,
    plan: ExportPlan,
    contents: Option<(ProjectPath, ChapterContents)>,
    looked_at: BTreeSet<ProjectPath>,
    pages: Entity<PagePreview>,
    on_pages: Option<ProjectPath>,
    text: SharedString,
    unreadable: Option<SharedString>,
    problem: Option<SharedString>,
    replacing: Option<Replacing>,
    is_busy: bool,
    showing: Option<Task<()>>,
    writing_text: Option<Task<()>>,
    learning: Option<Task<()>>,
    container: FocusHandle,
    formats: FocusHandle,
    chapters: FocusHandle,
    preview: FocusHandle,
    option: FocusHandle,
    tags: FocusHandle,
    obsidian: FocusHandle,
    only_this: FocusHandle,
    all: FocusHandle,
    keep: FocusHandle,
    replace: FocusHandle,
    cancel: FocusHandle,
    export: FocusHandle,
    list_scroll: ScrollHandle,
    text_scroll: ScrollHandle,
    _pages_change: Subscription,
}

impl EventEmitter<ExportClosed> for ExportDialog {}

const fn label(format: Format) -> &'static str {
    match format {
        Format::Pdf => "PDF",
        Format::Word => "Word",
        Format::OpenDocument => "LibreOffice",
        Format::Markdown => "Markdown",
        Format::Text => "Plain text",
        Format::Json => "JSON",
    }
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    let end = if text.ends_with('.') { "" } else { "." };
    format!("{}{}{end}", first.unwrap_or_default(), letters.as_str())
}

const INCLUDE_TAGS: &str = "Include the tags";
const WRITE_FOR_OBSIDIAN: &str = "Write for Obsidian";

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn with_ending(place: PathBuf, format: Format) -> PathBuf {
    if Format::of_file(&place).is_some() {
        return place;
    }
    let mut name = place.into_os_string();
    name.push(".");
    name.push(format.extension());
    name.into()
}

impl ExportDialog {
    pub fn new(project: Entity<Project>, plan: ExportPlan, cx: &mut Context<Self>) -> Self {
        let fonts = project.read(cx).fonts().clone();
        let pages = cx.new(|_| PagePreview::new(fonts));
        let pages_change = cx.observe(&pages, |_, _, cx| cx.notify());
        let mut dialog = Self {
            project,
            plan,
            contents: None,
            looked_at: BTreeSet::new(),
            pages,
            on_pages: None,
            text: SharedString::default(),
            unreadable: None,
            problem: None,
            replacing: None,
            is_busy: false,
            showing: None,
            writing_text: None,
            learning: None,
            container: cx.focus_handle(),
            formats: cx.focus_handle().tab_stop(true),
            chapters: cx.focus_handle().tab_stop(true),
            preview: cx.focus_handle().tab_stop(true),
            option: cx.focus_handle().tab_stop(true),
            tags: cx.focus_handle().tab_stop(true),
            obsidian: cx.focus_handle().tab_stop(true),
            only_this: cx.focus_handle(),
            all: cx.focus_handle(),
            keep: cx.focus_handle(),
            replace: cx.focus_handle(),
            cancel: cx.focus_handle(),
            export: cx.focus_handle(),
            list_scroll: ScrollHandle::new(),
            text_scroll: ScrollHandle::new(),
            _pages_change: pages_change,
        };
        dialog.show_chosen(cx);
        if let Some(row) = dialog.shown_row() {
            dialog.list_scroll.scroll_to_item(row);
        }
        dialog
    }

    pub fn plan(&self) -> &ExportPlan {
        &self.plan
    }

    pub fn pages(&self) -> &Entity<PagePreview> {
        &self.pages
    }

    fn rows(&self) -> Vec<(ProjectPath, bool)> {
        let chapters = self.plan.chapters();
        chapters
            .map(|(chapter, is_included)| (chapter.clone(), is_included))
            .collect()
    }

    fn shown_row(&self) -> Option<usize> {
        let shown = self.plan.shown()?;
        self.plan
            .chapters()
            .position(|(chapter, _)| chapter == shown)
    }

    fn read_one(&self, chapter: ProjectPath, cx: &App) -> Option<Reading> {
        let chapters = [chapter];
        let reader = self
            .project
            .read(cx)
            .reader_of(&chapters, self.plan.with_tags, cx)?;
        let [chapter] = chapters;
        Some(cx.spawn(async move |cx| {
            let mut reader = reader.await;
            let reading = cx.background_spawn(async move {
                let contents = reader.read(&chapter);
                (chapter, contents)
            });
            reading.await
        }))
    }

    fn note_pictures(&mut self, chapter: &ProjectPath, contents: &ChapterContents) {
        let has_pictures = !assets_used_by(&contents.document).is_empty();
        self.plan.set_has_pictures(chapter, has_pictures);
        self.looked_at.insert(chapter.clone());
    }

    fn show_chosen(&mut self, cx: &mut Context<Self>) {
        let Some(chapter) = self.plan.shown().cloned() else {
            return;
        };
        if self.has_contents_of(&chapter) {
            self.show_contents(cx);
            return;
        }
        let Some(reading) = self.read_one(chapter, cx) else {
            return;
        };
        self.showing = Some(cx.spawn(async move |dialog, cx| {
            let (chapter, contents) = reading.await;
            let _ = dialog.update(cx, |dialog, cx| {
                match contents {
                    Ok(contents) => {
                        dialog.note_pictures(&chapter, &contents);
                        dialog.contents = Some((chapter, contents));
                        dialog.show_contents(cx);
                    }
                    Err(error) => {
                        dialog.contents = None;
                        dialog.unreadable = Some(error.into());
                    }
                }
                cx.notify();
            });
        }));
    }

    fn has_contents_of(&self, chapter: &ProjectPath) -> bool {
        self.contents
            .as_ref()
            .is_some_and(|(known, _)| known == chapter)
    }

    fn show_contents(&mut self, cx: &mut Context<Self>) {
        let Some((chapter, contents)) = self.contents.clone() else {
            return;
        };
        self.unreadable = None;
        if self.plan.format.holds_a_whole_book() {
            self.writing_text = None;
            if self.on_pages.as_ref() != Some(&chapter) {
                let project = self.project.read(cx);
                let (setup, styles) = (
                    project.page_setup().clone(),
                    project.shared_styles().clone(),
                );
                self.pages
                    .update(cx, |pages, cx| pages.show(contents, &setup, &styles, cx));
                self.on_pages = Some(chapter);
            }
            return;
        }
        let format = self.plan.format;
        let images = self
            .plan
            .with_images
            .then(|| image_folder_for(chapter.title()));
        let sheet = StyleSheet::new(self.project.read(cx).styles().clone());
        let choices = MarkdownChoices {
            with_tags: self.plan.with_tags && self.project.read(cx).has_tags(),
            for_obsidian: self.plan.for_obsidian,
        };
        let file = PathBuf::from(portable_name(&format!("{}.md", chapter.title())));
        let writing = cx.background_spawn(async move {
            let ChapterContents {
                document, assets, ..
            } = contents;
            let document = as_exported(format, document, choices.with_tags);
            let listed = listed_alone(&document, &sheet, &file);
            let images = images.as_deref();
            text_of(format, &document, &sheet, &assets, images, &listed, choices).map(preview_of)
        });
        self.writing_text = Some(cx.spawn(async move |dialog, cx| {
            let text = writing.await.unwrap_or_default();
            let _ = dialog.update(cx, |dialog, cx| {
                dialog.text = text.into();
                dialog.text_scroll.set_offset(gpui::Point::default());
                cx.notify();
            });
        }));
    }

    fn unknown_only_chapter(&self) -> Option<ProjectPath> {
        let only = self.plan.only_chapter()?;
        (!self.looked_at.contains(only)).then(|| only.clone())
    }

    fn learn_about_only_chapter(&mut self, cx: &mut Context<Self>) {
        let unknown = self.unknown_only_chapter();
        let reading = unknown.and_then(|chapter| self.read_one(chapter, cx));
        self.learning = reading.map(|reading| {
            cx.spawn(async move |dialog, cx| {
                let (chapter, contents) = reading.await;
                let _ = dialog.update(cx, |dialog, cx| {
                    if let Ok(contents) = contents {
                        dialog.note_pictures(&chapter, &contents);
                        cx.notify();
                    }
                });
            })
        });
    }

    fn plan_changed(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        self.replacing = None;
        self.learn_about_only_chapter(cx);
        cx.notify();
    }

    fn choose_format(&mut self, format: Format, cx: &mut Context<Self>) {
        if self.plan.format != format {
            self.plan.format = format;
            self.plan_changed(cx);
            self.show_contents(cx);
        }
    }

    fn show_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let chapter = self.rows().into_iter().nth(row);
        if let Some((chapter, _)) = chapter
            && self.plan.shown() != Some(&chapter)
        {
            self.plan.show(&chapter);
            self.list_scroll.scroll_to_item(row);
            self.show_chosen(cx);
            cx.notify();
        }
    }

    fn toggle_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some((chapter, is_included)) = self.rows().into_iter().nth(row) {
            self.plan.include(&chapter, !is_included);
            self.plan_changed(cx);
        }
    }

    fn step_format(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let last = Format::ALL.len() - 1;
        let formats = Format::ALL.iter();
        let chosen = formats.clone().position(|one| *one == self.plan.format);
        let chosen = chosen.unwrap_or_default();
        let next = match event.keystroke.key.as_str() {
            "down" => (chosen + 1).min(last),
            "up" => chosen.saturating_sub(1),
            "home" => 0,
            "end" => last,
            "enter" => {
                cx.stop_propagation();
                self.choose_target(window, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.choose_format(Format::ALL[next], cx);
    }

    fn step_chapter(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.rows().len().saturating_sub(1);
        let shown = self.shown_row().unwrap_or_default();
        match event.keystroke.key.as_str() {
            "down" => self.show_row((shown + 1).min(last), cx),
            "up" => self.show_row(shown.saturating_sub(1), cx),
            "home" => self.show_row(0, cx),
            "end" => self.show_row(last, cx),
            "space" => self.toggle_row(shown, cx),
            "enter" => self.choose_target(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn scroll_preview(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let screen = in_units(self.text_scroll.bounds().size.height) * SCROLLED_SHARE;
        let distance = match event.keystroke.key.as_str() {
            "down" => SCROLLED_LINE,
            "up" => -SCROLLED_LINE,
            "pagedown" | "space" => screen,
            "pageup" => -screen,
            "home" => -TO_THE_END,
            "end" => TO_THE_END,
            _ => return,
        };
        cx.stop_propagation();
        if self.plan.format.holds_a_whole_book() {
            self.pages
                .update(cx, |pages, cx| pages.scroll_by(on_screen(distance), cx));
            return;
        }
        let furthest = in_units(self.text_scroll.max_offset().y);
        let top = (distance - in_units(self.text_scroll.offset().y)).clamp(0.0, furthest);
        self.text_scroll.set_offset(point(px(0.0), px(-top)));
        cx.notify();
    }

    fn can_export(&self) -> bool {
        !self.is_busy && self.plan.included_count() > 0
    }

    fn ask_where(&self, cx: &mut App) -> Task<Chosen> {
        if self.plan.makes_several_files() {
            let prompt = format!(
                "Choose where to put the folder “{}”",
                self.plan.folder_name()
            );
            return dialogs(cx).choose_folder(&prompt, cx);
        }
        let folder = self.plan.suggested_folder();
        dialogs(cx).choose_new_path(&folder, &self.plan.file_name(), cx)
    }

    fn choose_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_export() {
            return;
        }
        self.problem = None;
        self.replacing = None;
        self.is_busy = true;
        cx.notify();
        let unknown = self.unknown_only_chapter();
        let reading = unknown.and_then(|chapter| self.read_one(chapter, cx));
        cx.spawn_in(window, async move |dialog, cx| {
            if let Some(reading) = reading
                && let (chapter, Ok(contents)) = reading.await
            {
                let _ = dialog.update(cx, |dialog, _| dialog.note_pictures(&chapter, &contents));
            }
            let Ok(choosing) = dialog.update(cx, |dialog, cx| dialog.ask_where(cx)) else {
                return;
            };
            let chosen = choosing.await;
            let _ = dialog.update_in(cx, |dialog, window, cx| {
                dialog.is_busy = false;
                match chosen {
                    Ok(Some(place)) => dialog.offer_place(place, window, cx),
                    Ok(None) => {}
                    Err(error) => dialog.problem = Some(sentence(&error).into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn offer_place(&mut self, place: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (place, files) = if self.plan.makes_several_files() {
            let files = self.plan.files_to_replace(&place);
            (place, files)
        } else {
            let complete = with_ending(place.clone(), self.plan.format);
            let was_seen_by_the_system = complete == place;
            let is_there = !was_seen_by_the_system && complete.exists();
            let files = is_there.then(|| complete.clone()).into_iter().collect();
            (complete, files)
        };
        if files.is_empty() {
            self.export_to(&place, &[], cx);
        } else {
            self.replacing = Some(Replacing { place, files });
            window.focus(&self.keep, cx);
        }
    }

    fn keep_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.replacing = None;
        window.focus(&self.chapters, cx);
        cx.notify();
    }

    fn replace_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Replacing { place, files }) = self.replacing.take() {
            window.focus(&self.chapters, cx);
            self.export_to(&place, &files, cx);
        }
    }

    fn export_to(&mut self, place: &Path, confirmed: &[PathBuf], cx: &mut Context<Self>) {
        let name = if self.plan.makes_several_files() {
            self.plan.folder_name()
        } else {
            name_of(place)
        };
        let target = match self.plan.target(place, confirmed) {
            Ok(target) => target,
            Err(error) => {
                self.problem = Some(sentence(&error.to_string()).into());
                cx.notify();
                return;
            }
        };
        let project = self.project.clone();
        let with_tags = self.plan.with_tags;
        match target {
            ExportTarget::Pdf { file, plan } => {
                let begun = project.update(cx, |project, cx| {
                    project.export_pdf(file, plan, with_tags, cx)
                });
                self.end(begun, cx);
            }
            ExportTarget::Office { file, kind, plan } => {
                let begun = project.update(cx, |project, cx| {
                    project.export_office(file, kind, plan, with_tags, cx)
                });
                self.end(begun, cx);
            }
            ExportTarget::Files(files) => {
                let writing =
                    project.update(cx, |project, cx| project.export_files(files, name, cx));
                self.is_busy = true;
                cx.spawn(async move |dialog, cx| {
                    let ended = writing.await;
                    let unheard = ended.clone();
                    let is_heard = dialog
                        .update(cx, |dialog, cx| dialog.end(ended, cx))
                        .is_ok();
                    if let Err(error) = unheard
                        && !is_heard
                    {
                        project.update(cx, |_, cx| {
                            let problem = Problem::plain(FAILED, sentence(&error));
                            cx.emit(ProjectEvent::Problem(problem));
                        });
                    }
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn end(&mut self, ended: ExportEnd, cx: &mut Context<Self>) {
        self.is_busy = false;
        match ended {
            Ok(()) => cx.emit(ExportClosed),
            Err(error) => self.problem = Some(sentence(&error).into()),
        }
        cx.notify();
    }

    fn summary(&self) -> String {
        match self.plan.included_count() {
            0 => "Choose at least one chapter".to_owned(),
            _ if self.plan.makes_several_files() => {
                format!("In a new folder “{}”", self.plan.folder_name())
            }
            1 => "1 chapter".to_owned(),
            count => format!("{count} chapters in one file"),
        }
    }

    fn row(name: String, is_shown: bool, is_focused: bool, cx: &App) -> Stateful<Div> {
        let theme = Theme::of(cx);
        div()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .flex_none()
            .h(px(row_height(ROW)))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(space(8.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_shown && is_focused {
                theme.accent
            } else {
                theme.border.opacity(0.0)
            })
            .when(is_shown, |row| {
                row.bg(theme.accent_soft)
                    .text_color(theme.accent)
                    .aria_active_descendant()
            })
            .when(!is_shown, |row| row.hover(|style| style.bg(theme.hover)))
    }

    fn format_list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let is_focused = self.formats.is_focused(window);
        let mut rows = Vec::new();
        for format in Format::ALL {
            let is_chosen = format == self.plan.format;
            let name = label(format);
            let row = Self::row(format!("export-format-{name}"), is_chosen, is_focused, cx)
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(Toggled::from(is_chosen))
                .child(name)
                .on_click(cx.listener(move |dialog, _, window, cx| {
                    window.focus(&dialog.formats, cx);
                    dialog.choose_format(format, cx);
                }));
            rows.push(row);
        }
        div()
            .id("export-formats")
            .role(Role::RadioGroup)
            .aria_label("Format")
            .track_focus(&self.formats)
            .on_key_down(cx.listener(Self::step_format))
            .flex_none()
            .flex()
            .flex_col()
            .children(rows)
            .a11y_disabled(false)
            .into_any_element()
    }

    fn chapter_row(
        &self,
        index: usize,
        chapter: &ProjectPath,
        is_included: bool,
        is_focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let title = chapter.title().to_owned();
        let is_shown = self.plan.shown() == Some(chapter);
        let include = format!("export-include-{title}");
        let mark = div()
            .id("include")
            .debug_selector(move || include)
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .child(tick_mark(is_included, cx))
            .on_click(cx.listener(move |dialog, _, window, cx| {
                cx.stop_propagation();
                window.focus(&dialog.chapters, cx);
                dialog.toggle_row(index, cx);
            }));
        let folder = chapter.folder().map(|folder| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .text_size(small_font_size())
                .text_color(theme.muted)
                .child(folder.to_owned())
        });
        Self::row(format!("export-chapter-{title}"), is_shown, is_focused, cx)
            .id(("export-chapter", index))
            .role(Role::CheckBox)
            .aria_label(title.clone())
            .aria_toggled(Toggled::from(is_included))
            .child(mark)
            .child(div().min_w_0().truncate().child(title))
            .children(folder)
            .on_click(cx.listener(move |dialog, _, window, cx| {
                window.focus(&dialog.chapters, cx);
                dialog.show_row(index, cx);
            }))
            .into_any_element()
    }

    fn chapter_list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let is_focused = self.chapters.is_focused(window);
        let mut rows = Vec::new();
        for (index, (chapter, is_included)) in self.rows().iter().enumerate() {
            rows.push(self.chapter_row(index, chapter, *is_included, is_focused, cx));
        }
        let list = div()
            .id("export-chapters")
            .role(Role::Group)
            .aria_label("Chapters")
            .track_focus(&self.chapters)
            .on_key_down(cx.listener(Self::step_chapter))
            .size_full()
            .track_scroll(&self.list_scroll)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(rows)
            .a11y_disabled(false);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .vertical_scrollbar(&self.list_scroll)
            .into_any_element()
    }

    fn left_side(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let has_shown = self.shown_row().is_some();
        let has_all = self.plan.included_count() == self.plan.chapters().count();
        let only_this = button("only-this", "Only this", &self.only_this, cx);
        let only_this = usable(small(only_this), &self.only_this, has_shown)
            .when(has_shown, |button| {
                button.on_click(cx.listener(|dialog, _, _, cx| {
                    dialog.plan.include_only_shown();
                    dialog.plan_changed(cx);
                }))
            })
            .a11y_disabled(!has_shown);
        let all = usable(
            small(button("all", "All", &self.all, cx)),
            &self.all,
            !has_all,
        )
        .when(!has_all, |button| {
            button.on_click(cx.listener(|dialog, _, _, cx| {
                dialog.plan.include_all();
                dialog.plan_changed(cx);
            }))
        })
        .a11y_disabled(has_all);
        div()
            .flex_none()
            .w(px(LIST_WIDTH))
            .h_full()
            .p(space(14.0))
            .flex()
            .flex_col()
            .gap(space(8.0))
            .border_r_1()
            .border_color(Theme::of(cx).border)
            .child(heading("Export"))
            .child(self.format_list(window, cx))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_end()
                    .gap(px(4.0))
                    .child(div().flex_1().child(section("CHAPTERS", cx)))
                    .child(only_this)
                    .child(all),
            )
            .child(self.chapter_list(window, cx))
            .into_any_element()
    }

    fn preview(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let content = if let Some(problem) = self.unreadable.clone() {
            div()
                .debug_selector(|| "export-preview-problem".into())
                .size_full()
                .p(space(30.0))
                .flex()
                .items_center()
                .justify_center()
                .text_center()
                .text_color(theme.muted)
                .child(problem)
                .into_any_element()
        } else if self.plan.format.holds_a_whole_book() {
            self.pages.clone().into_any_element()
        } else {
            let selector = format!("export-text-{}", self.text);
            div()
                .size_full()
                .p(space(14.0))
                .font_family(BUNDLED_FIXED_WIDTH)
                .child(
                    div()
                        .debug_selector(move || selector)
                        .child(self.text.clone()),
                )
                .into_any_element()
        };
        let shown = div()
            .id("export-preview")
            .debug_selector(|| "export-preview".into())
            .role(Role::Group)
            .aria_label("Preview")
            .track_focus(&self.preview)
            .on_key_down(cx.listener(Self::scroll_preview))
            .size_full()
            .track_scroll(&self.text_scroll)
            .overflow_y_scroll()
            .child(content)
            .a11y_disabled(false);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .rounded(theme.radius)
            .border_1()
            .border_color(if self.preview.is_focused(window) {
                theme.accent
            } else {
                theme.border
            })
            .bg(theme.control)
            .child(shown)
            .when(!self.plan.format.holds_a_whole_book(), |preview| {
                preview.vertical_scrollbar(&self.text_scroll)
            })
            .into_any_element()
    }

    fn turn_option(&mut self, cx: &mut Context<Self>) {
        let plan = &mut self.plan;
        if plan.format == Format::Pdf {
            plan.with_outline = !plan.with_outline;
        } else {
            plan.with_images = !plan.with_images;
        }
        self.plan_changed(cx);
        self.show_contents(cx);
    }

    fn turn_tags(&mut self, cx: &mut Context<Self>) {
        self.plan.with_tags = !self.plan.with_tags;
        self.contents = None;
        self.on_pages = None;
        self.plan_changed(cx);
        self.show_chosen(cx);
        cx.notify();
    }

    fn turn_obsidian(&mut self, cx: &mut Context<Self>) {
        self.plan.for_obsidian = !self.plan.for_obsidian;
        self.plan_changed(cx);
        self.show_contents(cx);
    }

    fn tick(
        &self,
        name: &'static str,
        is_on: bool,
        focus: &FocusHandle,
        turn: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        div()
            .id(name)
            .debug_selector(move || name.into())
            .role(Role::CheckBox)
            .aria_label(name)
            .aria_toggled(Toggled::from(is_on))
            .track_focus(focus)
            .flex_none()
            .p(px(4.0))
            .flex()
            .items_center()
            .gap(space(8.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .focus(|style| style.border_color(theme.accent))
            .hover(|style| style.bg(theme.hover))
            .child(tick_mark(is_on, cx))
            .child(name)
            .on_click(cx.listener(move |dialog, _, _, cx| turn(dialog, cx)))
            .a11y_disabled(false)
            .into_any_element()
    }

    fn options(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut options = match self.plan.format {
            Format::Pdf => vec![
                self.tick(
                    "Outline for jumping to chapters and headings",
                    self.plan.with_outline,
                    &self.option,
                    Self::turn_option,
                    cx,
                ),
                paper_note(cx),
            ],
            Format::Word | Format::OpenDocument => vec![paper_note(cx)],
            Format::Markdown => vec![
                self.tick(
                    "Include the images",
                    self.plan.with_images,
                    &self.option,
                    Self::turn_option,
                    cx,
                ),
                self.tick(
                    WRITE_FOR_OBSIDIAN,
                    self.plan.for_obsidian,
                    &self.obsidian,
                    Self::turn_obsidian,
                    cx,
                ),
            ],
            Format::Text | Format::Json => Vec::new(),
        };
        if self.project.read(cx).has_tags() {
            let is_on = self.plan.with_tags;
            options.push(self.tick(INCLUDE_TAGS, is_on, &self.tags, Self::turn_tags, cx));
        }
        options
    }

    fn question(&self, replacing: &Replacing) -> String {
        let folder = self.plan.folder_name();
        match replacing.files.as_slice() {
            [file] if self.plan.makes_several_files() => {
                format!(
                    "“{folder}” already contains {}. Replace it?",
                    file.display()
                )
            }
            [file] => format!("“{}” exists already. Replace it?", name_of(file)),
            files => format!(
                "“{folder}” already contains {} of these files. Replace them?",
                files.len()
            ),
        }
    }

    fn bottom(&self, cx: &mut Context<Self>) -> AnyElement {
        let line = div().flex_none().flex().items_center().gap(space(8.0));
        if let Some(replacing) = &self.replacing {
            let keep = button("keep", "Don’t replace", &self.keep, cx)
                .on_click(cx.listener(|dialog, _, window, cx| dialog.keep_files(window, cx)))
                .a11y_disabled(false);
            let replace = button("replace", "Replace", &self.replace, cx)
                .on_click(cx.listener(|dialog, _, window, cx| dialog.replace_files(window, cx)))
                .a11y_disabled(false);
            let question = self.question(replacing);
            return line
                .child(
                    div()
                        .id("export-question")
                        .debug_selector(|| "export-question".into())
                        .role(Role::Alert)
                        .aria_label(question.clone())
                        .flex_1()
                        .min_w_0()
                        .child(question),
                )
                .child(keep)
                .child(replace)
                .into_any_element();
        }
        let can_export = self.can_export();
        let cancel = button("cancel", "Cancel", &self.cancel, cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ExportClosed)))
            .a11y_disabled(false);
        let export = button("export", "Export…", &self.export, cx);
        let export = usable(export, &self.export, can_export)
            .when(can_export, |button| {
                button.on_click(cx.listener(|dialog, _, window, cx| {
                    dialog.choose_target(window, cx);
                }))
            })
            .a11y_disabled(!can_export);
        let summary = self.summary();
        let selector = summary.clone();
        line.child(
            div()
                .debug_selector(move || selector)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(Theme::of(cx).muted)
                .child(summary),
        )
        .child(cancel)
        .child(export)
        .into_any_element()
    }

    fn right_side(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.plan.shown();
        let title = shown.map_or_else(|| "Preview".to_owned(), |shown| shown.title().to_owned());
        let selector = format!("export-title-{title}");
        let has_pages = self.plan.format.holds_a_whole_book() && self.unreadable.is_none();
        let contents = self.contents.as_ref();
        let has_changes = contents
            .is_some_and(|(_, contents)| contents.had_changes && !self.plan.format.keeps_changes());
        let count =
            self.pages
                .read(cx)
                .page_count()
                .filter(|_| has_pages)
                .map(|count| match count {
                    1 => "1 page".to_owned(),
                    count => format!("{count} pages"),
                });
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(space(14.0))
            .flex()
            .flex_col()
            .gap(space(10.0))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(space(10.0))
                    .child(
                        div()
                            .debug_selector(move || selector)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(heading(title)),
                    )
                    .children(count.map(|count| {
                        let selector = format!("export-{count}");
                        div()
                            .debug_selector(move || selector)
                            .text_color(Theme::of(cx).muted)
                            .child(count)
                    })),
            )
            .child(self.preview(window, cx))
            .children(has_changes.then(|| {
                div()
                    .debug_selector(|| "export-changes".into())
                    .text_color(Theme::of(cx).muted)
                    .child(CHANGES_ACCEPTED)
            }))
            .children(self.options(cx))
            .children(self.problem.clone().map(error_text))
            .child(self.bottom(cx))
            .into_any_element()
    }
}

fn paper_note(cx: &App) -> AnyElement {
    div()
        .flex_none()
        .text_size(small_font_size())
        .text_color(Theme::of(cx).muted)
        .child("Paper, margins and page numbers are set in Page settings.")
        .into_any_element()
}

fn small(button: Stateful<Div>) -> Stateful<Div> {
    button.h(px(24.0)).px(px(8.0)).text_size(small_font_size())
}

fn usable(button: Stateful<Div>, focus: &FocusHandle, is_enabled: bool) -> Stateful<Div> {
    if is_enabled {
        return button;
    }
    button
        .track_focus(&focus.clone().tab_stop(false))
        .opacity(DISABLED_OPACITY)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

impl Focusable for ExportDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.chapters.clone()
    }
}

impl Render for ExportDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = room_in(window);
        let width = (in_units(room.width) - AROUND).min(WIDTH);
        let height = (in_units(room.height) - AROUND).min(HEIGHT);
        styled_frame(width, cx)
            .role(Role::Dialog)
            .aria_label("Export")
            .debug_selector(|| "export-dialog".into())
            .h(px(height))
            .flex()
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(ExportClosed)))
            .child(self.left_side(window, cx))
            .child(self.right_side(window, cx))
            .focus_trap("export-dialog", &self.container)
    }
}
