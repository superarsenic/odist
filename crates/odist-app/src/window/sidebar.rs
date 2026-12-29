use super::commands::WindowCommand;
use super::links_tab::LinksList;
use super::main_window::MainWindow;
use super::menu_bar::MenuPlace;
use super::minimap::Minimap;
use super::palette_entries::Choice;
use super::tab_rail::{RailTab, rail, rail_tab};
use super::toolbar::{described, frame, icon, title_of};
use crate::files::{SaveState, title};
use crate::platform::room_in;
use crate::theme::{Theme, small_font_size};
use crate::theme::{px, row_height, space};
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, DragMoveEvent, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, UniformListScrollHandle, Window, div, point,
    prelude::FluentBuilder, uniform_list,
};
use gpui_component::scroll::ScrollableElement;
use gpui_component::tooltip::Tooltip;
use odist_core::Id;
use odist_core::edit::{Side, heading_title};
use odist_workspace::{
    ChapterRow, ComputerSettings, Place, ProjectPath, chapter_rows, folders_around,
    neighbour_around,
};
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::PathBuf;

const CHAPTER_ROW: f32 = 30.0;
const HEADING_ROW: f32 = 26.0;
const EDGE: f32 = 14.0;
const INDENT: f32 = 14.0;
const ICON: f32 = 15.0;
const CURRENT_MARK: f32 = 2.0;
const UNSAVED_MARK: f32 = 7.0;
const NEW_CHAPTER: &str = "workspace.newChapter";
const PREFERENCES: &str = "app.preferences";
const PREFERENCES_LABEL: &str = "Preferences";
const SWITCH_PROJECT: &str = "workspace.switchProject";
const DELETE_CHAPTER: &str = "workspace.deleteChapter";
const ROW_GROUP: &str = "chapter-row";
const DELETE_ICON: f32 = 14.0;
const DELETE_BUTTON: f32 = 22.0;
const DROP_LINE: f32 = 2.0;
const ROOM_AT_FIRST: f32 = 1100.0;
const EMPTY_HEADING: &str = "Empty heading";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideTab {
    Chapters,
    Minimap,
    Links,
}

impl SideTab {
    const ALL: [Self; 3] = [Self::Chapters, Self::Minimap, Self::Links];

    const fn label(self) -> &'static str {
        match self {
            Self::Chapters => "Chapters",
            Self::Minimap => "Minimap",
            Self::Links => "Links",
        }
    }

    const fn icon(self) -> &'static str {
        match self {
            Self::Chapters => "file",
            Self::Minimap => "minimap",
            Self::Links => "link",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Front {
    #[default]
    Chapters,
    Other(SideTab),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    chapters: bool,
    outline: bool,
    front: Front,
}

impl Shown {
    const fn tab(self) -> Option<SideTab> {
        match self.front {
            Front::Other(tab) => Some(tab),
            Front::Chapters if self.chapters || self.outline => Some(SideTab::Chapters),
            Front::Chapters => None,
        }
    }

    const fn lists_chapters(self) -> bool {
        self.chapters && matches!(self.front, Front::Chapters)
    }

    const fn lists_headings(self) -> bool {
        self.outline && matches!(self.front, Front::Chapters)
    }

    const fn with_tab(self, tab: SideTab) -> Self {
        match tab {
            SideTab::Chapters => Self {
                chapters: self.chapters || !self.outline,
                front: Front::Chapters,
                ..self
            },
            SideTab::Minimap | SideTab::Links => Self {
                front: Front::Other(tab),
                ..self
            },
        }
    }
}

pub struct Sidebar {
    shown: Shown,
    rail: [FocusHandle; 3],
    pub(super) map: Minimap,
    pub(super) links: LinksList,
    open_folders: BTreeSet<String>,
    chosen_row: Option<String>,
    chosen_heading: Option<Id>,
    menu_target: Option<(ProjectPath, Point<Pixels>)>,
    heading_menu: Option<Point<Pixels>>,
    is_outline_used: bool,
    drop_place: Option<DropPlace>,
    chapters: FocusHandle,
    outline: FocusHandle,
    chapters_scroll: UniformListScrollHandle,
    outline_scroll: UniformListScrollHandle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DropPlace {
    next_to: String,
    place: Place,
    line: usize,
    depth: usize,
}

struct DraggedChapter {
    path: String,
    name: SharedString,
}

struct ChapterInHand(SharedString);

impl Render for ChapterInHand {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        div()
            .debug_selector(|| "chapter-in-hand".into())
            .px(px(EDGE))
            .h(px(row_height(CHAPTER_ROW)))
            .flex()
            .items_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.accent)
            .bg(theme.bar_fill())
            .text_color(theme.text)
            .child(self.0.clone())
    }
}

fn is_inside(path: &str, item: &str) -> bool {
    let rest = path.strip_prefix(item);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn drop_place(rows: &[ChapterRow], moved: &str, at: f32) -> Option<DropPlace> {
    let index = (at.max(0.0) as usize).min(rows.len().checked_sub(1)?);
    let path = rows[index].path();
    let next_to = neighbour_around(path, moved)?;
    let first = rows.iter().position(|row| row.path() == next_to)?;
    let inside = rows[first..].iter();
    let count = inside.take_while(|row| is_inside(row.path(), next_to));
    let end = first + count.count();
    let is_before = index == first && at - (index as f32) < 0.5;
    let (place, line) = if is_before {
        (Place::Before, first)
    } else {
        (Place::After, end)
    };
    Some(DropPlace {
        next_to: next_to.to_owned(),
        place,
        line,
        depth: rows[first].depth(),
    })
}

struct Heading {
    place: Id,
    title: SharedString,
    depth: u8,
}

pub(super) struct RowLook {
    pub(super) is_current: bool,
    pub(super) is_marked: bool,
    pub(super) height: f32,
    pub(super) depth: f32,
}

pub(super) fn stepped(key: &str, chosen: Option<usize>, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match (key, chosen) {
        ("down", Some(row)) => (row + 1).min(last),
        ("up", Some(row)) => row.saturating_sub(1),
        ("home" | "down" | "up", _) => 0,
        ("end", _) => last,
        _ => return None,
    })
}

fn below_row(list: &UniformListScrollHandle, index: usize, height: f32) -> Point<Pixels> {
    let scroll = list.0.borrow().base_handle.clone();
    let area = scroll.bounds();
    let rows = u16::try_from(index + 1).map_or(0.0, f32::from);
    point(
        area.left() + px(EDGE),
        area.top() + scroll.offset().y + px(height * rows),
    )
}

pub(super) fn is_plain(event: &KeyDownEvent) -> bool {
    !event.keystroke.modifiers.modified()
}

pub(super) fn row(
    id: (&'static str, usize),
    name: SharedString,
    look: &RowLook,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = Theme::of(cx);
    div()
        .id(id)
        .role(Role::ListBoxOption)
        .aria_label(name)
        .aria_selected(look.is_current)
        .when(
            look.is_marked,
            StatefulInteractiveElement::aria_active_descendant,
        )
        .h(px(look.height))
        .w_full()
        .pl(px(EDGE + INDENT * look.depth))
        .pr(px(EDGE))
        .flex()
        .items_center()
        .gap(space(6.0))
        .border_1()
        .border_color(if look.is_marked {
            theme.accent
        } else {
            theme.border.opacity(0.0)
        })
        .map(|row| {
            if look.is_current {
                row.bg(theme.accent_soft).font_weight(FontWeight::MEDIUM)
            } else {
                row.hover(|style| style.bg(theme.hover))
            }
        })
}

pub(super) fn caption(text: &'static str, cx: &App) -> impl IntoElement {
    div()
        .flex_1()
        .text_size(small_font_size())
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(Theme::of(cx).muted)
        .child(text)
}

impl Sidebar {
    pub fn new(cx: &App) -> Self {
        Self {
            shown: Shown::default(),
            rail: SideTab::ALL.map(|_| cx.focus_handle().tab_stop(true)),
            map: Minimap::new(cx),
            links: LinksList::new(cx),
            open_folders: BTreeSet::new(),
            chosen_row: None,
            chosen_heading: None,
            menu_target: None,
            heading_menu: None,
            is_outline_used: false,
            drop_place: None,
            chapters: cx.focus_handle().tab_stop(true),
            outline: cx.focus_handle().tab_stop(true),
            chapters_scroll: UniformListScrollHandle::new(),
            outline_scroll: UniformListScrollHandle::new(),
        }
    }

    pub const fn shown(&self) -> Shown {
        self.shown
    }

    pub const fn shows_chapters(&self) -> bool {
        self.shown.lists_chapters()
    }

    pub const fn shows_outline(&self) -> bool {
        self.shown.lists_headings()
    }

    pub fn shows(&self, tab: SideTab) -> bool {
        self.shown.tab() == Some(tab)
    }

    pub const fn is_shown(&self) -> bool {
        self.shown.tab().is_some()
    }

    fn has_hidden_focus(&self, window: &Window) -> bool {
        let is_left = |handle: &FocusHandle, is_shown: bool| !is_shown && handle.is_focused(window);
        is_left(&self.chapters, self.shows_chapters())
            || is_left(&self.outline, self.shows_outline())
            || is_left(self.map.focus(), self.shows(SideTab::Minimap))
            || is_left(self.links.focus(), self.shows(SideTab::Links))
            || self.rail.iter().any(|tab| is_left(tab, self.is_shown()))
    }

    pub const fn has_target(&self) -> bool {
        self.menu_target.is_some()
    }

    pub const fn outline(&self) -> &FocusHandle {
        &self.outline
    }

    pub(super) fn means_a_heading(&self) -> bool {
        self.is_outline_used || self.heading_menu.is_some()
    }

    pub fn use_outline(&mut self, is_used: bool) {
        self.is_outline_used = is_used;
    }

    pub fn forget_target(&mut self) {
        self.menu_target = None;
        self.heading_menu = None;
    }

    fn rows<'a>(&self, chapters: &'a [ProjectPath]) -> Vec<ChapterRow<'a>> {
        chapter_rows(chapters, |folder| self.open_folders.contains(folder))
    }

    fn turn_folder(&mut self, folder: &str) {
        if !self.open_folders.remove(folder) {
            self.open_folders.insert(folder.to_owned());
        }
    }
}

impl MainWindow {
    pub(super) fn show_side_at_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.project().read(cx).settings();
        let kept = settings.and_then(ComputerSettings::keeps_sidebar_open);
        let has_room = room_in(window).width >= px(ROOM_AT_FIRST);
        if kept.unwrap_or(has_room) {
            let shown = self.side.shown.with_tab(SideTab::Chapters);
            self.set_side(shown, window, cx);
        }
    }

    pub(super) fn show_side(&mut self, shown: Shown, window: &mut Window, cx: &mut Context<Self>) {
        self.set_side(shown, window, cx);
        let settings = self.project().read(cx).settings();
        if let Some(settings) = settings.filter(|_| !self.is_quiet()) {
            settings.keep_sidebar_open(self.side.is_shown());
        }
    }

    pub(super) fn set_side(&mut self, shown: Shown, window: &mut Window, cx: &mut Context<Self>) {
        let listed_chapters = self.side.shows_chapters();
        self.side.shown = shown;
        if self.side.shows_chapters() && !listed_chapters {
            self.project()
                .clone()
                .update(cx, |project, cx| project.list_again(cx));
            self.reveal_chapter(cx);
        }
        if self.side.has_hidden_focus(window) {
            self.settle_focus(window, cx);
        }
        self.links_follow(cx);
        self.cover_view(window, cx);
        cx.notify();
    }

    pub(super) fn switch_chapters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = Shown {
            chapters: !self.side.shows_chapters(),
            front: Front::Chapters,
            ..self.side.shown
        };
        self.show_side(shown, window, cx);
    }

    pub(super) fn switch_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = Shown {
            outline: !self.side.shows_outline(),
            front: Front::Chapters,
            ..self.side.shown
        };
        self.show_side(shown, window, cx);
    }

    pub(super) fn show_side_tab(
        &mut self,
        tab: SideTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_side(self.side.shown.with_tab(tab), window, cx);
    }

    pub(super) fn switch_side_tab(
        &mut self,
        tab: SideTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = if self.side.shows(tab) {
            Shown {
                front: Front::Chapters,
                ..self.side.shown
            }
        } else {
            self.side.shown.with_tab(tab)
        };
        self.show_side(shown, window, cx);
    }

    pub(super) fn go_to_minimap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_side_tab(SideTab::Minimap, window, cx);
        self.choose_on_map(self.section_around_caret(cx));
        window.focus(&self.side.map.focus().clone(), cx);
        cx.notify();
    }

    fn press_side_tab(&mut self, tab: SideTab, window: &mut Window, cx: &mut Context<Self>) {
        let shown = if self.side.shown.tab() == Some(tab) {
            Shown::default()
        } else {
            self.side.shown.with_tab(tab)
        };
        self.show_side(shown, window, cx);
    }

    pub(super) fn go_to_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = Shown {
            outline: true,
            front: Front::Chapters,
            ..self.side.shown
        };
        self.show_side(shown, window, cx);
        let headings = self.headings(cx);
        let row = self.current_heading(cx).unwrap_or(0);
        self.choose_heading(&headings, row);
        window.focus(&self.side.outline, cx);
        cx.notify();
    }

    pub(super) fn reveal_chapter(&mut self, cx: &App) {
        let project = self.project().read(cx);
        let Some(place) = project.current_place(cx) else {
            return;
        };
        let chapters = project.chapters().to_vec();
        let around = folders_around(&place).map(str::to_owned);
        self.side.open_folders.extend(around);
        self.choose_chapter_row(&chapters, place.as_str());
    }

    fn choose_chapter_row(&mut self, chapters: &[ProjectPath], path: &str) {
        self.side.chosen_row = Some(path.to_owned());
        let rows = self.side.rows(chapters);
        if let Some(index) = rows.iter().position(|row| row.path() == path) {
            self.side
                .chapters_scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
    }

    fn item_meant(&self, cx: &App) -> Option<String> {
        let target = self.side.menu_target.as_ref();
        let target = target.map(|(target, _)| target.clone());
        let place = target.or_else(|| self.project().read(cx).current_place(cx))?;
        Some(place.as_str().to_owned())
    }

    pub(super) fn can_step_chapter(&self, place: Place, cx: &App) -> bool {
        let meant = self.item_meant(cx).filter(|_| !self.is_start_shown(cx));
        meant.is_some_and(|item| self.project().read(cx).can_step_chapter(&item, place))
    }

    pub(super) fn step_chapter(
        &mut self,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chosen = self.side.chosen_row.clone();
        let chosen = chosen.filter(|_| self.side.chapters.is_focused(window));
        if let Some(item) = chosen.or_else(|| self.item_meant(cx)) {
            self.step_item(&item, place, cx);
        }
    }

    fn step_item(&mut self, item: &str, place: Place, cx: &mut Context<Self>) {
        let project = self.project().clone();
        project.update(cx, |project, cx| project.step_chapter(item, place, cx));
        let chapters = project.read(cx).chapters().to_vec();
        self.choose_chapter_row(&chapters, item);
        cx.notify();
    }

    fn drag_chapter(&mut self, event: &DragMoveEvent<DraggedChapter>, cx: &mut Context<Self>) {
        let moved = event.drag(cx).path.clone();
        let (at, area) = (event.event.position, event.bounds);
        let scroll = self.side.chapters_scroll.0.borrow().base_handle.clone();
        let height = px(row_height(CHAPTER_ROW));
        let project = self.project().read(cx);
        let rows = self.side.rows(project.chapters());
        let row = (at.y - area.top() - scroll.offset().y) / height;
        let found = area
            .contains(&at)
            .then(|| drop_place(&rows, &moved, row))
            .flatten()
            .filter(|found| project.can_put_chapter(&moved, &found.next_to, found.place));
        if area.contains(&at) {
            let shown = row.max(0.0) as usize;
            let next = if at.y < area.top() + height {
                shown.checked_sub(1)
            } else if at.y > area.bottom() - height {
                Some(shown + 1)
            } else {
                None
            };
            if let Some(next) = next.filter(|next| *next < rows.len()) {
                let list = &self.side.chapters_scroll;
                list.scroll_to_item(next, ScrollStrategy::Nearest);
                cx.notify();
            }
        }
        if self.side.drop_place != found {
            self.side.drop_place = found;
            cx.notify();
        }
    }

    fn drop_chapter(&mut self, dragged: &DraggedChapter, cx: &mut Context<Self>) {
        if let Some(found) = self.side.drop_place.take() {
            self.project().clone().update(cx, |project, cx| {
                project.put_chapter(&dragged.path, &found.next_to, found.place, cx);
            });
        }
        cx.notify();
    }

    fn drop_line(&self, cx: &App) -> Option<AnyElement> {
        let found = self.side.drop_place.as_ref();
        let found = found.filter(|_| cx.has_active_drag())?;
        let count = |count: usize| u16::try_from(count).map_or(0.0, f32::from);
        let scroll = self.side.chapters_scroll.0.borrow().base_handle.clone();
        let line = div()
            .debug_selector(|| "drop-line".into())
            .absolute()
            .left(px(EDGE + INDENT * count(found.depth)))
            .right(px(EDGE))
            .top(px(row_height(CHAPTER_ROW) * count(found.line)) + scroll.offset().y - px(1.0))
            .h(px(DROP_LINE))
            .bg(Theme::of(cx).accent);
        Some(line.into_any_element())
    }

    pub(super) fn chapter_meant(&self, window: &Window, cx: &App) -> Option<PathBuf> {
        let project = self.project().read(cx);
        if let Some((target, _)) = &self.side.menu_target {
            return project.path_of(target);
        }
        let chosen = self.side.chosen_row.as_deref();
        let chosen = chosen.filter(|_| self.side.chapters.is_focused(window));
        let mut chapters = project.chapters().iter();
        let listed = chapters.find(|chapter| Some(chapter.as_str()) == chosen);
        match listed {
            Some(chapter) => project.path_of(chapter),
            None => Some(project.current()?.read(cx).path().to_owned()),
        }
    }

    fn open_chapter_menu(
        &mut self,
        chapter: &ProjectPath,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.side.chosen_row = Some(chapter.as_str().to_owned());
        self.side.menu_target = Some((chapter.clone(), at));
        self.open_menu(MenuPlace::Chapter, window, cx);
    }

    pub(super) fn chapter_menu(&self) -> Option<AnyElement> {
        let (_, at) = self.side.menu_target.as_ref()?;
        self.menu_popup_at(MenuPlace::Chapter, *at)
    }

    fn press_in_chapters(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers == Modifiers::shift()
            && let Some(place) = match key {
                "j" => Some(Place::After),
                "k" => Some(Place::Before),
                _ => None,
            }
        {
            if let Some(item) = self.side.chosen_row.clone() {
                self.step_item(&item, place, cx);
            }
            cx.stop_propagation();
            return;
        }
        let wants_menu = key == "menu" || (key == "f10" && event.keystroke.modifiers.shift);
        if !wants_menu && !is_plain(event) {
            return;
        }
        let chapters = self.project().read(cx).chapters().to_vec();
        let rows = self.side.rows(&chapters);
        let chosen = self.side.chosen_row.as_deref();
        let chosen = rows.iter().position(|row| Some(row.path()) == chosen);
        if let Some(next) = stepped(key, chosen, rows.len()) {
            let path = rows[next].path();
            self.choose_chapter_row(&chapters, path);
        } else {
            let row = chosen.map(|index| (index, rows[index]));
            match (key, row) {
                ("escape", _) => self.settle_focus(window, cx),
                (_, Some((index, ChapterRow::Chapter { path, .. }))) if wants_menu => {
                    self.open_chapter_menu(
                        path,
                        below_row(&self.side.chapters_scroll, index, row_height(CHAPTER_ROW)),
                        window,
                        cx,
                    );
                }
                ("enter" | "space", Some((_, ChapterRow::Chapter { path, .. }))) => {
                    self.open_listed(path, window, cx);
                }
                ("enter" | "space", Some((_, ChapterRow::Folder { path, .. })))
                | (
                    "right",
                    Some((
                        _,
                        ChapterRow::Folder {
                            path,
                            is_open: false,
                            ..
                        },
                    )),
                )
                | (
                    "left",
                    Some((
                        _,
                        ChapterRow::Folder {
                            path,
                            is_open: true,
                            ..
                        },
                    )),
                ) => {
                    self.side.turn_folder(path);
                }
                ("delete", Some((_, ChapterRow::Chapter { path, .. }))) => {
                    self.ask_to_delete_listed(path, window, cx);
                }
                ("left", Some((_, row))) => {
                    if let Some((folder, _)) = row.path().rsplit_once('/') {
                        self.choose_chapter_row(&chapters, folder);
                    }
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn open_listed(&self, chapter: &ProjectPath, window: &mut Window, cx: &mut Context<Self>) {
        self.project().clone().update(cx, |project, cx| {
            project.open_chapter(chapter, window, cx);
        });
    }

    fn ask_to_delete_listed(
        &mut self,
        chapter: &ProjectPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.project().read(cx).path_of(chapter) {
            self.ask_to_delete(&path, window, cx);
        }
    }

    fn delete_button(
        chapter: &ProjectPath,
        is_current: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = Theme::of(cx);
        let label = title_of(DELETE_CHAPTER);
        let hint = described(label, DELETE_CHAPTER, cx);
        let (name, chapter) = (chapter.title().to_owned(), chapter.clone());
        div()
            .id("delete")
            .debug_selector(move || format!("delete-{name}"))
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .size(px(DELETE_BUTTON))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .when(!is_current, |button| {
                button
                    .invisible()
                    .group_hover(ROW_GROUP, gpui::Styled::visible)
            })
            .hover(|style| style.bg(theme.pressed))
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .child(icon("windowClose", DELETE_ICON, theme.text))
            .on_click(cx.listener(move |main, _, window, cx| {
                cx.stop_propagation();
                main.ask_to_delete_listed(&chapter, window, cx);
            }))
    }

    fn click_chapter(
        &mut self,
        chapter: &ProjectPath,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.side.chosen_row = Some(chapter.as_str().to_owned());
        if event.click_count() == 2 {
            if let Some(path) = self.project().read(cx).path_of(chapter) {
                self.ask_for_name(path, window, cx);
            }
        } else {
            self.open_listed(chapter, window, cx);
        }
    }

    fn chapter_row(
        &self,
        index: usize,
        shown: ChapterRow,
        is_focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        let project = self.project().read(cx);
        let name = SharedString::from(shown.name().to_owned());
        let current = project.current_place(cx);
        let look = RowLook {
            is_current: current
                .as_ref()
                .is_some_and(|place| place.as_str() == shown.path()),
            is_marked: is_focused && self.side.chosen_row.as_deref() == Some(shown.path()),
            height: row_height(CHAPTER_ROW),
            depth: u16::try_from(shown.depth()).map_or(0.0, f32::from),
        };
        let opened = match shown {
            ChapterRow::Chapter { path, .. } => project
                .path_of(path)
                .and_then(|path| project.chapter_at(&path, cx)),
            ChapterRow::Folder { .. } => None,
        };
        let other_type = match shown {
            ChapterRow::Chapter { path, .. } => project.other_type_of(path),
            ChapterRow::Folder { .. } => None,
        };
        let other_type = other_type.map(|name| SharedString::from(name.to_owned()));
        let is_unsaved = opened
            .as_ref()
            .is_some_and(|chapter| chapter.read(cx).state() != SaveState::Saved);
        let (face, is_quiet) = match shown {
            ChapterRow::Folder { is_open: true, .. } => ("chevronDown", false),
            ChapterRow::Folder { .. } => ("chevronRight", false),
            ChapterRow::Chapter { .. } => ("file", opened.is_none()),
        };
        let face_color = if look.is_current {
            theme.accent
        } else {
            theme.muted
        };
        let selector = name.clone();
        let row = row(("chapter", index), name.clone(), &look, cx)
            .debug_selector(move || format!("chapter-{selector}"))
            .relative()
            .group(ROW_GROUP)
            .on_drag(
                DraggedChapter {
                    path: shown.path().to_owned(),
                    name: name.clone(),
                },
                |dragged, _, _, cx| cx.new(|_| ChapterInHand(dragged.name.clone())),
            )
            .when(look.is_current, |row| {
                row.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(px(CURRENT_MARK))
                        .bg(theme.accent),
                )
            })
            .when(is_quiet, |row| row.text_color(theme.muted))
            .child(icon(face, ICON, face_color))
            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
            .when_some(other_type, |row, name| {
                let selector = name.clone();
                row.child(
                    div()
                        .debug_selector(move || format!("type-{selector}"))
                        .flex_none()
                        .text_size(small_font_size())
                        .text_color(theme.muted)
                        .child(name),
                )
            })
            .when(is_unsaved, |row| {
                row.aria_description("Not saved yet").child(
                    div()
                        .debug_selector(move || format!("unsaved-{name}"))
                        .flex_none()
                        .size(px(UNSAVED_MARK))
                        .rounded_full()
                        .bg(theme.text),
                )
            });
        match shown {
            ChapterRow::Folder { path, is_open, .. } => {
                let folder = path.to_owned();
                row.aria_expanded(is_open)
                    .on_click(cx.listener(move |main, _, _, cx| {
                        main.side.chosen_row = Some(folder.clone());
                        main.side.turn_folder(&folder);
                        cx.notify();
                    }))
                    .into_any_element()
            }
            ChapterRow::Chapter { path, .. } => {
                let (clicked, asked) = (path.clone(), path.clone());
                row.child(Self::delete_button(path, look.is_current, cx))
                    .on_click(cx.listener(move |main, event, window, cx| {
                        main.click_chapter(&clicked, event, window, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |main, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            main.open_chapter_menu(&asked, event.position, window, cx);
                        }),
                    )
                    .into_any_element()
            }
        }
    }

    fn chapter_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.side.rows(self.project().read(cx).chapters()).len();
        let rows = cx.processor(|main: &mut Self, range: Range<usize>, window, cx| {
            let chapters = main.project().read(cx).chapters().to_vec();
            let is_focused = main.side.chapters.is_focused(window);
            let rows = main.side.rows(&chapters);
            let shown = rows.get(range.clone()).unwrap_or_default().iter();
            let shown = range.zip(shown);
            shown
                .map(|(index, row)| main.chapter_row(index, *row, is_focused, cx))
                .collect::<Vec<_>>()
        });
        div()
            .id("chapters")
            .debug_selector(|| "chapters".into())
            .role(Role::ListBox)
            .aria_label("Chapters")
            .track_focus(&self.side.chapters)
            .on_key_down(cx.listener(Self::press_in_chapters))
            .on_drag_move(cx.listener(|main, event, _, cx| main.drag_chapter(event, cx)))
            .on_drop(cx.listener(|main, dragged, _, cx| main.drop_chapter(dragged, cx)))
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                uniform_list("chapter-rows", count, rows)
                    .track_scroll(&self.side.chapters_scroll)
                    .size_full(),
            )
            .children(self.drop_line(cx))
            .vertical_scrollbar(&self.side.chapters_scroll)
            .into_any_element()
    }

    fn chapters_part(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = Theme::of(cx);
        let folder = self
            .project()
            .read(cx)
            .folder()
            .map(title)
            .unwrap_or_default();
        let hint = described(title_of(SWITCH_PROJECT), SWITCH_PROJECT, cx);
        let project = frame(
            "project",
            format!("Project {folder}"),
            Some(hint),
            true,
            false,
            cx,
        )
        .tab_index(0)
        .m(px(6.0))
        .px(px(8.0))
        .gap(space(8.0))
        .border_1()
        .border_color(theme.border.opacity(0.0))
        .focus(|style| style.border_color(theme.accent))
        .child(icon("folder", ICON, theme.accent))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(folder),
        )
        .child(icon("chevronDown", ICON, theme.muted))
        .on_click(cx.listener(|main, _, window, cx| {
            main.run_in_window(WindowCommand::ShowProjects, window, cx);
        }));
        let label = title_of(NEW_CHAPTER);
        let hint = described(label, NEW_CHAPTER, cx);
        let new_chapter = frame("newChapter", label.to_owned(), Some(hint), true, false, cx)
            .tab_index(0)
            .w(px(row_height(HEADING_ROW)))
            .h(px(row_height(HEADING_ROW)))
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .focus(|style| style.border_color(theme.accent))
            .child(icon("plus", ICON, theme.text))
            .on_click(cx.listener(|main, _, window, cx| {
                main.run_in_window(WindowCommand::NewChapter, window, cx);
            }));
        let heading = div()
            .flex_none()
            .h(px(row_height(CHAPTER_ROW)))
            .pl(px(EDGE))
            .pr(px(6.0))
            .flex()
            .items_center()
            .child(caption("CHAPTERS", cx))
            .child(new_chapter);
        vec![
            project.into_any_element(),
            heading.into_any_element(),
            self.chapter_list(cx),
        ]
    }

    fn headings(&self, cx: &App) -> Vec<Heading> {
        let Some(view) = self.view(cx) else {
            return Vec::new();
        };
        let page = view.read(cx).page();
        let sections = page.outline().sections();
        let top = sections.iter().map(|section| section.level).min();
        let top = top.unwrap_or_default();
        let heading = |section: &odist_core::edit::Section| {
            let title = heading_title(page.document().node(section.heading)?);
            Some(Heading {
                place: section.heading,
                title: if title.is_empty() {
                    EMPTY_HEADING.into()
                } else {
                    title.into()
                },
                depth: section.level - top,
            })
        };
        sections.iter().filter_map(heading).collect()
    }

    fn current_heading(&self, cx: &App) -> Option<usize> {
        let view = self.view(cx)?;
        let page = view.read(cx).page();
        let caret = page.selection().caret.node;
        page.outline().index_around(page.document(), caret)
    }

    fn choose_heading(&mut self, headings: &[Heading], row: usize) {
        self.side.chosen_heading = headings.get(row).map(|heading| heading.place);
        self.side
            .outline_scroll
            .scroll_to_item(row, ScrollStrategy::Nearest);
    }

    pub(super) fn open_heading(&mut self, place: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_choice(Choice::Place(place), window, cx);
        self.settle_focus(window, cx);
    }

    fn section_meant(&self, cx: &App) -> Option<Id> {
        if self.side.means_a_heading() {
            return self.side.chosen_heading;
        }
        self.section_around_caret(cx)
    }

    pub(super) fn section_around_caret(&self, cx: &App) -> Option<Id> {
        self.view(cx)?.read(cx).page().section_around_caret()
    }

    pub(super) fn can_move_section(&self, side: Side, cx: &App) -> bool {
        let view = self.view(cx).filter(|_| !self.is_start_shown(cx));
        let meant = view.zip(self.section_meant(cx));
        meant.is_some_and(|(view, heading)| view.read(cx).page().outline().can_move(heading, side))
    }

    pub(super) fn move_section(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, heading)) = self.view(cx).zip(self.section_meant(cx)) else {
            return;
        };
        if !self.can_move_section(side, cx) {
            return;
        }
        view.update(cx, |view, cx| {
            view.format(window, cx, |page| page.move_section(heading, side));
        });
        let headings = self.headings(cx);
        let row = headings.iter().position(|shown| shown.place == heading);
        if let Some(row) = row {
            self.choose_heading(&headings, row);
        }
        cx.notify();
    }

    fn open_heading_menu(
        &mut self,
        heading: Id,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.side.chosen_heading = Some(heading);
        self.side.heading_menu = Some(at);
        self.open_menu(MenuPlace::Heading, window, cx);
    }

    pub(super) fn heading_menu(&self) -> Option<AnyElement> {
        self.menu_popup_at(MenuPlace::Heading, self.side.heading_menu?)
    }

    fn press_in_outline(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let has_shift = event.keystroke.modifiers == Modifiers::shift();
        let key = match event.keystroke.key.as_str() {
            "g" if has_shift => "end",
            "j" if has_shift => "move down",
            "k" if has_shift => "move up",
            "f10" if has_shift => "menu",
            _ if !is_plain(event) => return,
            "j" => "down",
            "k" => "up",
            key => key,
        };
        let headings = self.headings(cx);
        let chosen = self.side.chosen_heading;
        let chosen = headings
            .iter()
            .position(|heading| Some(heading.place) == chosen);
        if let Some(next) = stepped(key, chosen, headings.len()) {
            self.choose_heading(&headings, next);
        } else {
            match (key, chosen) {
                ("escape", _) => self.settle_focus(window, cx),
                ("move up", _) => self.move_section(Side::Before, window, cx),
                ("move down", _) => self.move_section(Side::After, window, cx),
                ("menu", Some(row)) => {
                    let at = below_row(&self.side.outline_scroll, row, row_height(HEADING_ROW));
                    self.open_heading_menu(headings[row].place, at, window, cx);
                }
                ("enter" | "space", Some(row)) => {
                    self.open_heading(headings[row].place, window, cx);
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn heading_rows(
        &self,
        range: Range<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = Theme::of(cx);
        let headings = self.headings(cx);
        let current = self.current_heading(cx);
        let is_focused = self.side.outline.is_focused(window);
        let shown = headings.get(range.clone()).unwrap_or_default().iter();
        let mut rows = Vec::new();
        for (index, heading) in range.zip(shown) {
            let place = heading.place;
            let look = RowLook {
                is_current: current == Some(index),
                is_marked: is_focused && self.side.chosen_heading == Some(place),
                height: row_height(HEADING_ROW),
                depth: f32::from(heading.depth),
            };
            let selector = heading.title.clone();
            let row = row(("heading", index), heading.title.clone(), &look, cx)
                .debug_selector(move || format!("heading-{selector}"))
                .aria_level(usize::from(heading.depth) + 1)
                .when(heading.depth > 0 && !look.is_current, |row| {
                    row.text_color(theme.muted)
                })
                .child(div().min_w_0().truncate().child(heading.title.clone()))
                .on_click(cx.listener(move |main, _, window, cx| {
                    main.open_heading(place, window, cx);
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |main, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        main.open_heading_menu(place, event.position, window, cx);
                    }),
                );
            rows.push(row.into_any_element());
        }
        rows
    }

    fn outline_part(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = Theme::of(cx);
        let view = self.view(cx);
        let count = view.map_or(0, |view| view.read(cx).page().outline().sections().len());
        let rows = cx.processor(|main: &mut Self, range: Range<usize>, window, cx| {
            main.heading_rows(range, window, cx)
        });
        let heading = div()
            .flex_none()
            .h(px(row_height(CHAPTER_ROW)))
            .px(px(EDGE))
            .flex()
            .items_center()
            .child(caption("OUTLINE", cx));
        let nothing = (count == 0).then(|| {
            div()
                .debug_selector(|| "no-headings".into())
                .px(px(EDGE))
                .text_size(small_font_size())
                .text_color(theme.muted)
                .child("Headings of this chapter appear here.")
        });
        let list = div()
            .id("outline")
            .debug_selector(|| "outline".into())
            .role(Role::ListBox)
            .aria_label("Outline")
            .track_focus(&self.side.outline)
            .on_key_down(cx.listener(Self::press_in_outline))
            .relative()
            .flex_1()
            .min_h_0()
            .children(nothing)
            .child(
                uniform_list("heading-rows", count, rows)
                    .track_scroll(&self.side.outline_scroll)
                    .size_full(),
            )
            .vertical_scrollbar(&self.side.outline_scroll);
        vec![heading.into_any_element(), list.into_any_element()]
    }

    fn preferences_button(cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let hint = described(title_of(PREFERENCES), PREFERENCES, cx);
        let button = frame(
            "preferences",
            PREFERENCES_LABEL.into(),
            Some(hint),
            true,
            false,
            cx,
        )
        .tab_index(0)
        .m(px(6.0))
        .px(px(8.0))
        .gap(space(8.0))
        .justify_start()
        .border_1()
        .border_color(theme.border.opacity(0.0))
        .focus(|style| style.border_color(theme.accent))
        .child(icon("gear", ICON, theme.muted))
        .child(PREFERENCES_LABEL)
        .on_click(cx.listener(|main, _, window, cx| {
            main.run_in_window(WindowCommand::ShowPreferences, window, cx);
        }));
        div()
            .flex_none()
            .border_t_1()
            .border_color(theme.border)
            .child(button)
            .into_any_element()
    }

    fn side_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.side.shown.tab();
        let mut tabs = Vec::new();
        for (tab, focus) in SideTab::ALL.into_iter().zip(&self.side.rail) {
            let label = tab.label();
            let is_shown = shown == Some(tab);
            let button = rail_tab(
                RailTab {
                    id: format!("side{label}"),
                    label: label.to_owned(),
                    hint: if is_shown {
                        format!("{label}: hide this panel")
                    } else {
                        label.to_owned()
                    },
                    icon: Some(tab.icon()),
                    is_shown,
                    focus,
                },
                cx,
            );
            tabs.push(button.on_click(cx.listener(move |main, _, window, cx| {
                main.press_side_tab(tab, window, cx);
            })));
        }
        rail("side-rail", self.side.rail.to_vec(), tabs, cx)
            .border_r_1()
            .into_any_element()
    }

    pub(super) fn sidebar(
        &self,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.side.is_shown() || self.is_start_shown(cx) {
            return None;
        }
        let theme = Theme::of(cx);
        let mut parts = Vec::new();
        if self.side.shows(SideTab::Minimap) {
            parts.push(self.minimap(window, cx));
        }
        if self.side.shows(SideTab::Links) {
            parts.extend(self.links_part(cx));
        }
        if self.side.shows_chapters() {
            parts.extend(self.chapters_part(cx));
        }
        if self.side.shows_chapters() && self.side.shows_outline() {
            let line = div().flex_none().h(px(1.0)).bg(theme.border);
            parts.push(line.into_any_element());
        }
        if self.side.shows_outline() {
            parts.extend(self.outline_part(cx));
        }
        parts.push(Self::preferences_button(cx));
        let content = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .children(parts);
        let label = match self.side.shown.tab() {
            Some(SideTab::Chapters) | None => "Chapters and outline",
            Some(tab) => tab.label(),
        };
        let panel = div()
            .id("sidebar")
            .debug_selector(|| "sidebar".into())
            .role(Role::Group)
            .aria_label(label)
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w(px(width))
            .flex()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.bar_fill())
            .child(self.side_rail(cx))
            .child(content);
        Some(panel.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_step_through_rows_and_stop_at_the_ends() {
        assert_eq!(stepped("down", Some(1), 3), Some(2));
        assert_eq!(stepped("down", Some(2), 3), Some(2));
        assert_eq!(stepped("up", Some(0), 3), Some(0));
        assert_eq!(stepped("down", None, 3), Some(0));
        assert_eq!(stepped("end", None, 3), Some(2));
        assert_eq!(stepped("home", Some(2), 3), Some(0));
        assert_eq!(stepped("down", None, 0), None);
        assert_eq!(stepped("enter", Some(0), 3), None);
    }
}
