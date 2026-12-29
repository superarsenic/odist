use super::brand_note::{brand_name, brand_note};
use super::main_window::MainWindow;
use crate::keys::{CommandHost, Keys};
use crate::platform::room_in;
use crate::theme::Theme;
use crate::theme::{font_size, px, space};
use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Point, Role,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, anchored, deferred, div,
    prelude::FluentBuilder,
};
use gpui_base::actions::SelectDown;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use odist_commands::{
    CHAPTER_MENU, Command, Condition, EDITOR_OPTIONS, MENUS, Menu, MenuEntry, MenuRow,
    OUTLINE_MENU, SettingsTab, TEXT_MENU,
};
use odist_workspace::Switch;

const TITLE_HEIGHT: f32 = 24.0;
const ROOM_FOR_THE_NAME: f32 = 720.0;
const WIDTH: f32 = 300.0;
const FROM_THE_EDGES: f32 = 8.0;
const ROOM_FOR_THE_BAR: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPlace {
    Bar(usize),
    EditorOptions,
    Settings(SettingsTab),
    Chapter,
    Heading,
    Text(Point<Pixels>),
}

impl MenuPlace {
    fn menu(self) -> Option<Menu> {
        match self {
            Self::Bar(index) => MENUS.get(index).copied(),
            Self::EditorOptions => Some(EDITOR_OPTIONS),
            Self::Settings(tab) => Some(tab.menu()),
            Self::Chapter => Some(CHAPTER_MENU),
            Self::Heading => Some(OUTLINE_MENU),
            Self::Text(_) => Some(TEXT_MENU),
        }
    }
}

pub struct OpenMenu {
    place: MenuPlace,
    popup: Entity<PopupMenu>,
    chosen: Option<&'static Command>,
    correction: Option<String>,
    _dismissal: Subscription,
}

#[derive(Clone)]
struct Offer {
    command: &'static Command,
    label: &'static str,
    keys: String,
    is_possible: bool,
    is_on: bool,
}

#[derive(Clone)]
enum Line {
    Separator,
    Offer(Offer),
    Correction(String),
    Submenu(&'static str, Vec<Self>),
}

impl MainWindow {
    pub(super) fn open_menu(
        &mut self,
        place: MenuPlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = place.menu() else {
            return;
        };
        if !matches!(place, MenuPlace::Chapter | MenuPlace::Heading) {
            self.side.forget_target();
        }
        self.tools.close();
        let rows = menu.rows(|condition| self.offers_when(condition, cx));
        let mut lines = self.lines_of(rows, cx);
        if matches!(place, MenuPlace::Text(_)) {
            lines.splice(0..0, self.corrections(cx));
        }
        let main = cx.weak_entity();
        let popup = PopupMenu::build(window, cx, |popup, window, cx| {
            filled(
                popup.accessibility_label(menu.title),
                &lines,
                &main,
                window,
                cx,
            )
        });
        let dismissal = cx.subscribe_in(&popup, window, |main, _, _: &DismissEvent, window, cx| {
            main.dismiss_menu(window, cx);
        });
        let focus = popup.focus_handle(cx);
        window.focus(&focus, cx);
        self.menu = Some(OpenMenu {
            place,
            popup,
            chosen: None,
            correction: None,
            _dismissal: dismissal,
        });
        cx.notify();
    }

    fn offers_when(&self, condition: Condition, cx: &App) -> bool {
        match condition {
            Condition::OnUnknownWord => return self.unknown_word(cx).is_some(),
            Condition::HasVim => return self.offers_vim(cx),
            Condition::HasReview => return self.offers_review(cx),
            Condition::HasRevisions => return self.offers_revisions(cx),
            Condition::HasTtrpg => return self.offers_ttrpg(cx),
            Condition::HasTags => return self.offers_tags(cx),
            Condition::HasExtensionBlocks => return self.has_extension_blocks(cx),
            _ => {}
        }
        self.view(cx)
            .is_some_and(|view| view.read(cx).page().meets(condition))
    }

    fn corrections(&self, cx: &App) -> Vec<Line> {
        let (Some(view), Some(word)) = (self.view(cx), self.unknown_word(cx)) else {
            return Vec::new();
        };
        let corrections = view.read(cx).corrections(&word, cx).into_iter();
        let mut lines: Vec<Line> = corrections.map(Line::Correction).collect();
        if !lines.is_empty() {
            lines.push(Line::Separator);
        }
        lines
    }

    fn dismiss_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kept = self.menu.as_mut().and_then(|open| {
            let menu = open.place.menu().filter(|menu| menu.stays_open)?;
            Some((menu, open.popup.clone(), open.chosen.take()?))
        });
        match kept {
            Some((menu, popup, chosen)) => {
                self.run_and_keep_open(menu, &popup, chosen, window, cx);
            }
            None => self.close_menu(window, cx),
        }
    }

    fn run_and_keep_open(
        &mut self,
        menu: Menu,
        popup: &Entity<PopupMenu>,
        chosen: &'static Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.can_run(chosen, cx) {
            self.run_command(chosen, window, cx);
        }
        let lines = self.lines_of(menu.rows(|condition| self.offers_when(condition, cx)), cx);
        let main = cx.weak_entity();
        popup.update(cx, |popup, cx| {
            popup.rebuild(window, cx, |popup, window, cx| {
                filled(popup, &lines, &main, window, cx)
            });
        });
        let focus = popup.focus_handle(cx);
        window.focus(&focus, cx);
        for _ in 0..steps_down_to(chosen, &lines) {
            window.dispatch_action(Box::new(SelectDown), cx);
        }
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        self.settle_focus(window, cx);
        if menu.place == MenuPlace::Heading {
            window.focus(self.side.outline(), cx);
        }
        if let Some(text) = menu.correction {
            self.correct_word(&text, window, cx);
        }
        if let Some(command) = menu.chosen.filter(|command| self.can_run(command, cx)) {
            self.run_command(command, window, cx);
        }
        self.side.forget_target();
    }

    fn step_menu(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(MenuPlace::Bar(index)) = self.menu.as_ref().map(|menu| menu.place) else {
            return;
        };
        if event.keystroke.modifiers.modified() || !self.is_shown(Switch::MenuBar, cx) {
            return;
        }
        let step = match event.keystroke.key.as_str() {
            "right" => 1,
            "left" => MENUS.len() - 1,
            _ => return,
        };
        cx.stop_propagation();
        self.open_menu(MenuPlace::Bar((index + step) % MENUS.len()), window, cx);
    }

    fn lines_of(&self, rows: Vec<MenuRow>, cx: &App) -> Vec<Line> {
        let line = |row| match row {
            MenuRow::Separator => Some(Line::Separator),
            MenuRow::Entry(entry) => self.offer(&entry, cx).map(Line::Offer),
            MenuRow::Submenu(submenu) => Some(Line::Submenu(
                submenu.label,
                self.lines_of(
                    submenu.rows(|condition| self.offers_when(condition, cx)),
                    cx,
                ),
            )),
        };
        rows.into_iter().filter_map(line).collect()
    }

    fn offer(&self, entry: &MenuEntry, cx: &App) -> Option<Offer> {
        let command = Command::find(entry.command)?;
        let mut needed = entry.needs_switched_on.iter();
        let is_ready =
            needed.all(|switch| Command::find(switch).is_some_and(|known| self.is_on(known, cx)));
        Some(Offer {
            command,
            label: entry.label(),
            keys: cx.global::<Keys>().shown_for(command.id),
            is_possible: is_ready && self.can_run(command, cx),
            is_on: entry.is_switch && self.is_on(command, cx),
        })
    }

    pub(super) fn switch_menu(
        &mut self,
        place: MenuPlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.menu.as_ref().is_some_and(|menu| menu.place == place) {
            self.close_menu(window, cx);
        } else {
            self.open_menu(place, window, cx);
        }
    }

    pub(super) fn menu_popup(&self, place: MenuPlace, top: f32) -> Option<AnyElement> {
        let menu = self.menu.as_ref().filter(|menu| menu.place == place)?;
        Some(below(top, div().occlude().child(menu.popup.clone())))
    }

    pub(super) fn menu_popup_at(&self, place: MenuPlace, at: Point<Pixels>) -> Option<AnyElement> {
        let menu = self.menu.as_ref().filter(|menu| menu.place == place)?;
        let popup = anchored()
            .position(at)
            .snap_to_window_with_margin(px(FROM_THE_EDGES))
            .child(div().occlude().child(menu.popup.clone()));
        Some(deferred(popup).into_any_element())
    }

    pub(super) fn text_menu(&self) -> Option<AnyElement> {
        let place = self.menu.as_ref()?.place;
        match place {
            MenuPlace::Text(at) => self.menu_popup_at(place, at),
            _ => None,
        }
    }

    pub(super) fn menu_titles(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let has_room = room_in(window).width >= px(ROOM_FOR_THE_NAME);
        let mut titles = vec![self.own_title(has_room, cx)];
        if self.is_shown(Switch::MenuBar, cx) {
            titles.extend(MENUS.iter().enumerate().skip(1).map(|(index, menu)| {
                let title = div().px(px(8.0)).child(menu.title);
                self.menu_title(index, title.into_any_element(), cx)
            }));
        }
        div()
            .id("menu-bar")
            .role(Role::MenuBar)
            .flex()
            .flex_none()
            .on_key_down(cx.listener(Self::step_menu))
            .children(titles)
            .into_any_element()
    }

    fn own_title(&self, has_room: bool, cx: &mut Context<Self>) -> AnyElement {
        let color = Theme::of(cx).text;
        let logo = if has_room {
            div().px(px(6.0)).child(brand_name(font_size(), color))
        } else {
            div().px(px(3.0)).child(brand_note(font_size(), color))
        };
        div()
            .flex_none()
            .ml(px(3.0))
            .child(self.menu_title(0, logo.into_any_element(), cx))
            .into_any_element()
    }

    fn menu_title(&self, index: usize, shown: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let title = MENUS[index].title;
        let place = MenuPlace::Bar(index);
        let popup = self.menu_popup(place, TITLE_HEIGHT);
        let is_open = popup.is_some();
        let button = div()
            .id(title)
            .debug_selector(move || format!("menu-{title}"))
            .role(Role::MenuItem)
            .aria_label(title)
            .aria_expanded(is_open)
            .relative()
            .occlude()
            .h(px(TITLE_HEIGHT))
            .flex()
            .items_center()
            .rounded(theme.radius)
            .hover(|style| style.bg(theme.hover))
            .child(shown)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |main, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    main.switch_menu(place, window, cx);
                }),
            )
            .on_hover(cx.listener(move |main, is_over: &bool, window, cx| {
                let open = main.menu.as_ref().map(|menu| menu.place);
                let is_other = matches!(open, Some(MenuPlace::Bar(other)) if other != index);
                if *is_over && is_other {
                    main.open_menu(place, window, cx);
                }
            }));
        if is_open {
            button.bg(theme.pressed).children(popup).into_any_element()
        } else {
            button.into_any_element()
        }
    }
}

pub fn below(top: f32, content: impl IntoElement) -> AnyElement {
    div()
        .absolute()
        .left_0()
        .top(px(top))
        .child(deferred(
            anchored()
                .snap_to_window_with_margin(px(FROM_THE_EDGES))
                .child(content),
        ))
        .into_any_element()
}

fn steps_down_to(chosen: &Command, lines: &[Line]) -> usize {
    let is_possible = |line: &&Line| match line {
        Line::Separator => false,
        Line::Correction(_) => true,
        Line::Offer(offer) => offer.is_possible,
        Line::Submenu(..) => true,
    };
    let is_chosen =
        |line: &Line| matches!(line, Line::Offer(offer) if offer.command.id == chosen.id);
    let place = lines.iter().filter(is_possible).position(is_chosen);
    place.map_or(0, |place| place + 1)
}

fn filled(
    menu: PopupMenu,
    lines: &[Line],
    main: &WeakEntity<MainWindow>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let tallest = room_in(window).height - px(ROOM_FOR_THE_BAR);
    let menu = menu.min_w(px(WIDTH)).max_h(tallest).scrollable(true);
    lines.iter().fold(menu, |menu, line| match line {
        Line::Separator => menu.separator(),
        Line::Offer(offer) => menu.item(item(offer.clone(), main.clone())),
        Line::Correction(text) => menu.item(correction(text.clone(), main.clone())),
        Line::Submenu(label, lines) => {
            let (lines, main) = (lines.clone(), main.clone());
            menu.submenu(*label, window, cx, move |menu, window, cx| {
                filled(menu, &lines, &main, window, cx)
            })
        }
    })
}

fn correction(text: String, main: WeakEntity<MainWindow>) -> PopupMenuItem {
    let name = text.clone();
    let shown = move |_: &mut Window, _: &mut App| {
        let name = name.clone();
        div()
            .id("correction")
            .debug_selector({
                let name = name.clone();
                move || format!("correction-{name}")
            })
            .flex_1()
            .font_weight(FontWeight::BOLD)
            .child(name)
    };
    PopupMenuItem::element(shown)
        .accessibility_label(text.clone())
        .on_click(move |_, _, cx| {
            let _ = main.update(cx, |main, _| {
                if let Some(menu) = &mut main.menu {
                    menu.correction = Some(text.clone());
                }
            });
        })
}

fn item(offer: Offer, main: WeakEntity<MainWindow>) -> PopupMenuItem {
    let Offer {
        command,
        label,
        keys,
        is_possible,
        is_on,
    } = offer;
    let shown = move |_: &mut Window, cx: &mut App| {
        div()
            .id(command.id)
            .debug_selector(|| format!("option-{}", command.id))
            .when_some(command.explanation(), |row, explanation| {
                row.tooltip(move |window, cx| Tooltip::new(explanation).build(window, cx))
            })
            .flex_1()
            .flex()
            .justify_between()
            .gap(space(24.0))
            .child(label)
            .child(
                div()
                    .flex_none()
                    .text_color(Theme::of(cx).muted)
                    .child(keys.clone()),
            )
    };
    PopupMenuItem::element(shown)
        .accessibility_label(label)
        .disabled(!is_possible)
        .checked(is_on)
        .on_click(move |_, _, cx| {
            let _ = main.update(cx, |main, _| {
                if let Some(menu) = &mut main.menu {
                    menu.chosen = Some(command);
                }
            });
        })
}
