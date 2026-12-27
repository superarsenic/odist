use super::button::{button, tick_mark};
use super::dialogs::error_text;
use super::fields::{DISABLED_OPACITY, section};
use crate::files::{Project, name_of};
use crate::platform::dialogs;
use crate::theme::{Theme, small_font_size};
use crate::theme::{px, space};
use gpui::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window, div,
    prelude::FluentBuilder,
};
use gpui_base::A11yDisabledExt;
use odist_workspace::{InstalledExtension, InstalledExtensions};
use std::path::PathBuf;

struct Row {
    extension: InstalledExtension,
    switch: FocusHandle,
    remove: FocusHandle,
}

pub struct InstalledList {
    project: Entity<Project>,
    folder: InstalledExtensions,
    rows: Vec<Row>,
    refused: Vec<SharedString>,
    install: FocusHandle,
}

impl InstalledList {
    pub fn new(project: Entity<Project>, cx: &mut Context<Self>) -> Self {
        let folder = InstalledExtensions::in_folder(&project.read(cx).data_folder());
        let mut list = Self {
            project,
            folder,
            rows: Vec::new(),
            refused: Vec::new(),
            install: cx.focus_handle(),
        };
        list.read_again(cx);
        list
    }

    fn read_again(&mut self, cx: &mut Context<Self>) {
        let rows = self.folder.list().into_iter().map(|extension| Row {
            extension,
            switch: cx.focus_handle(),
            remove: cx.focus_handle(),
        });
        self.rows = rows.collect();
        self.project
            .update(cx, |project, cx| project.read_extensions(cx));
        cx.notify();
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refused.clear();
        let choosing = dialogs(cx).choose_files("Install", cx);
        cx.spawn_in(window, async move |list, cx| {
            let chosen = choosing.await;
            let _ = list.update(cx, |list, cx| match chosen {
                Ok(files) => list.install(&files, cx),
                Err(error) => {
                    list.refused.push(error.to_string().into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn install(&mut self, files: &[PathBuf], cx: &mut Context<Self>) {
        for file in files {
            match self.folder.install(file) {
                Ok(package) => {
                    if let Some(settings) = self.project.read(cx).settings() {
                        settings.turn_extension(&package.id, true);
                    }
                }
                Err(problem) => {
                    let text = format!("“{}” was not installed. {problem}", name_of(file));
                    self.refused.push(text.into());
                }
            }
        }
        self.read_again(cx);
    }

    fn remove(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.refused.clear();
        match self.folder.remove(id) {
            Ok(()) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.forget_extension(id);
                }
            }
            Err(error) => {
                let text = format!("The extension could not be removed: {error}");
                self.refused.push(text.into());
            }
        }
        self.read_again(cx);
        window.focus(&self.install, cx);
    }

    fn switch(&self, id: &str, cx: &mut Context<Self>) {
        if let Some(settings) = self.project.read(cx).settings() {
            settings.turn_extension(id, !settings.is_extension_on(id));
        }
        self.project
            .update(cx, |project, cx| project.read_extensions(cx));
        cx.notify();
    }

    fn row(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let id = row.extension.id.clone();
        let name = SharedString::from(row.extension.name().to_owned());
        let settings = self.project.read(cx).settings();
        let is_usable = row.extension.package.is_ok();
        let is_on = is_usable && settings.is_some_and(|settings| settings.is_extension_on(&id));
        let detail = match &row.extension.package {
            Ok(package) => format!("{} · {}", package.version, package.author),
            Err(problem) => problem.to_string(),
        };
        let selector = format!("extension-{id}");
        let removal = format!("remove-{id}");
        let to_switch = id.clone();
        let switch = div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::CheckBox)
            .aria_label(name.clone())
            .aria_description(detail.clone())
            .aria_toggled(Toggled::from(is_on))
            .track_focus(&row.switch.clone().tab_stop(is_usable))
            .flex_1()
            .min_w_0()
            .p(space(8.0))
            .flex()
            .items_center()
            .gap(space(10.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .focus(|style| style.border_color(theme.accent))
            .child(tick_mark(is_on, cx))
            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
            .child(
                div()
                    .truncate()
                    .text_size(small_font_size())
                    .text_color(theme.muted)
                    .child(detail),
            )
            .when(is_usable, |switch| {
                switch
                    .hover(|style| style.bg(theme.hover))
                    .on_click(cx.listener(move |list, _, _, cx| list.switch(&to_switch, cx)))
            })
            .when(!is_usable, |switch| switch.opacity(DISABLED_OPACITY))
            .a11y_disabled(!is_usable);
        let remove = button(
            SharedString::from(removal.clone()),
            "Remove",
            &row.remove,
            cx,
        )
        .debug_selector(move || removal)
        .aria_label(format!("Remove {name}"))
        .on_click(cx.listener(move |list, _, window, cx| list.remove(&id, window, cx)));
        div()
            .flex()
            .items_center()
            .gap(space(8.0))
            .child(switch)
            .child(remove)
            .into_any_element()
    }
}

impl Render for InstalledList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        for row in &self.rows {
            rows.push(self.row(row, cx));
        }
        let install = button("install", "Install from a file…", &self.install, cx)
            .on_click(cx.listener(|list, _, window, cx| list.choose(window, cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .when(!rows.is_empty(), |page| {
                page.child(section("INSTALLED", cx))
            })
            .children(rows)
            .child(div().p(space(8.0)).flex().child(install))
            .children(self.refused.iter().cloned().map(|text| {
                div()
                    .debug_selector(|| "extension-refused".into())
                    .child(error_text(text))
            }))
    }
}
