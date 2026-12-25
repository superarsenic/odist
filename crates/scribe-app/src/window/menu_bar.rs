use super::main_window::MainWindow;
use crate::keys::{CommandHost, Keys};
use crate::theme::{RADIUS, Theme};
use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Role, StatefulInteractiveElement, Styled,
    Subscription, WeakEntity, Window, anchored, deferred, div, px,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use scribe_commands::{Command, MENUS, MenuEntry, MenuRow};

const TITLE_HEIGHT: f32 = 24.0;
const WIDTH: f32 = 300.0;
const FROM_THE_EDGES: f32 = 8.0;
const ROOM_FOR_THE_BAR: f32 = 48.0;

pub struct OpenMenu {
    index: usize,
    popup: Entity<PopupMenu>,
    chosen: Option<&'static Command>,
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
    Submenu(&'static str, Vec<Self>),
}

impl MainWindow {
    pub(super) fn open_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = MENUS.get(index) else {
            return;
        };
        let lines = self.lines_of(menu.rows(|_| false), cx);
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
            main.close_menu(window, cx);
        });
        let focus = popup.focus_handle(cx);
        window.focus(&focus, cx);
        self.menu = Some(OpenMenu {
            index,
            popup,
            chosen: None,
            _dismissal: dismissal,
        });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        self.settle_focus(window, cx);
        if let Some(command) = menu.chosen.filter(|command| self.can_run(command, cx)) {
            self.run_command(command, window, cx);
        }
    }

    fn step_menu(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &self.menu else {
            return;
        };
        if event.keystroke.modifiers.modified() {
            return;
        }
        let step = match event.keystroke.key.as_str() {
            "right" => 1,
            "left" => MENUS.len() - 1,
            _ => return,
        };
        cx.stop_propagation();
        self.open_menu((menu.index + step) % MENUS.len(), window, cx);
    }

    fn lines_of(&self, rows: Vec<MenuRow>, cx: &App) -> Vec<Line> {
        let line = |row| match row {
            MenuRow::Separator => Some(Line::Separator),
            MenuRow::Entry(entry) => self.offer(&entry, cx).map(Line::Offer),
            MenuRow::Submenu(submenu) => Some(Line::Submenu(
                submenu.label,
                self.lines_of(submenu.rows(|_| false), cx),
            )),
        };
        rows.into_iter().filter_map(line).collect()
    }

    fn offer(&self, entry: &MenuEntry, cx: &App) -> Option<Offer> {
        let command = Command::find(entry.command)?;
        Some(Offer {
            command,
            label: entry.label(),
            keys: cx.global::<Keys>().keymap.keys_of(command.id, false),
            is_possible: self.can_run(command, cx),
            is_on: entry.is_switch && self.is_on(command, cx),
        })
    }

    pub(super) fn menu_titles(&self, cx: &mut Context<Self>) -> AnyElement {
        let titles = (0..MENUS.len()).map(|index| self.menu_title(index, cx));
        let titles: Vec<_> = titles.collect();
        div()
            .id("menu-bar")
            .role(Role::MenuBar)
            .flex()
            .flex_none()
            .on_key_down(cx.listener(Self::step_menu))
            .children(titles)
            .into_any_element()
    }

    fn menu_title(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let title = MENUS[index].title;
        let open = self.menu.as_ref().filter(|menu| menu.index == index);
        let popup = open.map(|menu| {
            div()
                .absolute()
                .left_0()
                .top(px(TITLE_HEIGHT))
                .child(deferred(
                    anchored()
                        .snap_to_window_with_margin(px(FROM_THE_EDGES))
                        .child(div().occlude().child(menu.popup.clone())),
                ))
        });
        let button = div()
            .id(title)
            .debug_selector(move || format!("menu-{title}"))
            .role(Role::MenuItem)
            .aria_label(title)
            .aria_expanded(open.is_some())
            .relative()
            .occlude()
            .h(px(TITLE_HEIGHT))
            .px(px(8.0))
            .flex()
            .items_center()
            .rounded(RADIUS)
            .hover(|style| style.bg(theme.hover))
            .child(title)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |main, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    if main.menu.as_ref().is_some_and(|menu| menu.index == index) {
                        main.close_menu(window, cx);
                    } else {
                        main.open_menu(index, window, cx);
                    }
                }),
            )
            .on_hover(cx.listener(move |main, is_over: &bool, window, cx| {
                let is_other = main.menu.as_ref().is_some_and(|menu| menu.index != index);
                if *is_over && is_other {
                    main.open_menu(index, window, cx);
                }
            }));
        if open.is_some() {
            button.bg(theme.pressed).children(popup).into_any_element()
        } else {
            button.into_any_element()
        }
    }
}

fn filled(
    menu: PopupMenu,
    lines: &[Line],
    main: &WeakEntity<MainWindow>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let tallest = window.viewport_size().height - px(ROOM_FOR_THE_BAR);
    let menu = menu.min_w(px(WIDTH)).max_h(tallest).scrollable(true);
    lines.iter().fold(menu, |menu, line| match line {
        Line::Separator => menu.separator(),
        Line::Offer(offer) => menu.item(item(offer.clone(), main.clone())),
        Line::Submenu(label, lines) => {
            let (lines, main) = (lines.clone(), main.clone());
            menu.submenu(*label, window, cx, move |menu, window, cx| {
                filled(menu, &lines, &main, window, cx)
            })
        }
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
            .debug_selector(|| format!("option-{}", command.id))
            .flex_1()
            .flex()
            .justify_between()
            .gap(px(24.0))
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
