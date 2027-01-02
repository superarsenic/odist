use super::main_window::MainWindow;
use super::toolbar::{described, icon};
use crate::editor::{EditorView, MarginPulled, MarginSide, Notice, ZoomStep};
use crate::files::SplitCommand;
use crate::platform::room_in;
use crate::theme::px;
use crate::theme::{Theme, small_font_size};
use crate::theme::{in_units, row_height, space};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, CursorStyle, DispatchPhase, Entity, Focusable,
    FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, canvas, div, relative,
};
use gpui_component::tooltip::Tooltip;
use odist_core::PageSetup;
use odist_workspace::{Divider, PaneId, SidePanel, SplitDirection};
use std::cell::Cell;
use std::rc::Rc;

const TITLE_HEIGHT: f32 = 28.0;
const GRIP: f32 = 9.0;
const CLOSE_ICON: f32 = 12.0;
const MARGINS_ARE_FIXED: &str =
    "The margins can't be changed, because the settings of the project can't be read.";
const AT_THE_EDGE: f64 = 1e-4;

#[derive(Default)]
pub struct Splits {
    pub(super) shown: Vec<ShownView>,
    pulled: Option<usize>,
    area: Rc<Cell<Bounds<Pixels>>>,
}

pub(super) struct ShownView {
    pane: PaneId,
    view: Entity<EditorView>,
    _changes: [Subscription; 4],
}

fn share(fraction: f64) -> gpui::DefiniteLength {
    #[expect(clippy::cast_possible_truncation, reason = "a share of the window")]
    let fraction = fraction as f32;
    relative(fraction)
}

impl MainWindow {
    pub(super) fn is_divided(&self, cx: &App) -> bool {
        self.project().read(cx).panes().is_divided()
    }

    fn shown_views(&self, cx: &App) -> Vec<(PaneId, Entity<EditorView>)> {
        let project = self.project().read(cx);
        let panes = project.panes().all().into_iter();
        panes
            .filter_map(|pane| Some((pane.id, project.view_in(pane.id, cx)?)))
            .collect()
    }

    pub(super) fn views_on_screen(&self) -> impl Iterator<Item = &Entity<EditorView>> {
        self.splits.shown.iter().map(|shown| &shown.view)
    }

    pub(super) fn watch_splits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.shown_views(cx);
        let known = &self.splits.shown;
        let is_same = known.len() == wanted.len()
            && known
                .iter()
                .zip(&wanted)
                .all(|(shown, (pane, view))| shown.pane == *pane && shown.view == *view);
        if is_same {
            return;
        }
        let shown = wanted.into_iter().map(|(pane, view)| {
            let changes = [
                cx.on_focus(&view.focus_handle(cx), window, move |main, window, cx| {
                    main.use_pane(pane, window, cx);
                }),
                cx.subscribe_in(&view, window, |main, _, step: &ZoomStep, window, cx| {
                    main.step_zoom(*step, window, cx);
                }),
                cx.subscribe(&view, |main, _, pulled: &MarginPulled, cx| {
                    main.set_margin(*pulled, cx);
                }),
                cx.subscribe(&view, |main, _, notice: &Notice, cx| {
                    let text = notice.text();
                    main.messages.update(cx, |bar, cx| bar.show(text, cx));
                }),
            ];
            ShownView {
                pane,
                view,
                _changes: changes,
            }
        });
        self.splits.shown = shown.collect();
    }

    fn set_margin(&self, pulled: MarginPulled, cx: &mut Context<Self>) {
        if !self.project().read(cx).can_change_look() {
            self.messages.update(cx, |bar, cx| {
                bar.show(MARGINS_ARE_FIXED, cx);
            });
            return;
        }
        let project = self.project().clone();
        project.update(cx, |project, cx| {
            let change = |setup: &mut PageSetup| match pulled.side {
                MarginSide::Left => setup.margins.left = pulled.millimetres,
                MarginSide::Right => setup.margins.right = pulled.millimetres,
            };
            project.change_page_setup(change, cx);
        });
    }

    fn use_pane(&mut self, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if self.project().read(cx).panes().active() == pane {
            return;
        }
        self.leave_split(window, cx);
        let project = self.project().clone();
        project.update(cx, |project, cx| project.use_pane(pane, window, cx));
        self.project_changed(window, cx);
    }

    fn leave_split(&self, window: &mut Window, cx: &mut Context<Self>) {
        let has_vim = self.has_vim(cx);
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| {
                view.finish_composing(cx);
                if has_vim {
                    view.with_page(window, cx, |page| {
                        let caret = page.selection().caret;
                        page.select_without_scrolling(odist_core::Selection::at(caret));
                    });
                }
            });
        }
    }

    pub(super) fn run_split(
        &mut self,
        command: SplitCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !command.stays_in_split() {
            self.leave_split(window, cx);
        }
        let project = self.project().clone();
        project.update(cx, |project, cx| project.run_split(command, window, cx));
    }

    pub(super) fn splits(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let left = self.panel_width(SidePanel::Chapters, window, cx);
        let right = self.panel_width(SidePanel::Settings, window, cx);
        let width = in_units(room_in(window).width) - left - right;
        let project = self.project().read(cx);
        let dividers = project.panes().dividers();
        let panes: Vec<_> = project
            .panes()
            .all()
            .into_iter()
            .map(|pane| {
                let title = pane.chapter.map_or("No chapter", |chapter| chapter.title());
                let title = SharedString::from(title.to_owned());
                (pane.id, title, pane.area, pane.is_active)
            })
            .collect();
        let panes = panes.into_iter().enumerate();
        let panes: Vec<_> = panes
            .map(|(place, (id, title, area, is_active))| {
                let view = self.project().read(cx).view_in(id, cx);
                #[expect(clippy::cast_possible_truncation, reason = "a width on the screen")]
                let room = (f64::from(width) * area.width) as f32;
                let find_bar = is_active.then(|| self.find_bar(room, window, cx)).flatten();
                div()
                    .debug_selector(move || format!("split-{place}"))
                    .absolute()
                    .left(share(area.x))
                    .top(share(area.y))
                    .w(share(area.width))
                    .h(share(area.height))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .border_color(theme.border)
                    .when(area.x > AT_THE_EDGE, |split| split.border_l_1())
                    .when(area.y > AT_THE_EDGE, |split| split.border_t_1())
                    .child(split_title(place, id, title, is_active, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .capture_any_mouse_down(cx.listener(move |main, _, window, cx| {
                                main.use_pane(id, window, cx);
                            }))
                            .children(view)
                            .children(find_bar),
                    )
            })
            .collect();
        let dividers = dividers.iter().enumerate();
        let grips: Vec<_> = dividers
            .map(|(index, divider)| self.grip(index, divider, cx))
            .collect();
        div()
            .debug_selector(|| "splits".into())
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(left))
            .right(px(right))
            .child(self.divider_pull(cx))
            .children(panes)
            .children(grips)
            .into_any_element()
    }

    fn grip(&self, index: usize, divider: &Divider, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let Divider {
            area,
            direction,
            share: part,
        } = *divider;
        let is_pulled = self.splits.pulled == Some(index);
        let group = SharedString::from(format!("divider-{index}"));
        let line = div()
            .absolute()
            .group_hover(group.clone(), |line| line.bg(theme.accent));
        let line = if is_pulled {
            line.bg(theme.accent)
        } else {
            line
        };
        let middle = px((GRIP - 1.0) / 2.0);
        let grip = div()
            .id(("divider", index))
            .debug_selector(move || format!("divider-{index}"))
            .group(group)
            .occlude()
            .absolute();
        let grip = match direction {
            SplitDirection::Right => grip
                .left(share(area.x + area.width * part))
                .top(share(area.y))
                .ml(-middle)
                .w(px(GRIP))
                .h(share(area.height))
                .cursor(CursorStyle::ResizeLeftRight)
                .child(line.left(middle).w(px(1.0)).h_full()),
            SplitDirection::Down => grip
                .left(share(area.x))
                .top(share(area.y + area.height * part))
                .mt(-middle)
                .h(px(GRIP))
                .w(share(area.width))
                .cursor(CursorStyle::ResizeUpDown)
                .child(line.top(middle).h(px(1.0)).w_full()),
        };
        grip.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |main, event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                if event.click_count == 2 {
                    main.splits.pulled = None;
                    main.run_split(SplitCommand::Equalize, window, cx);
                } else {
                    main.splits.pulled = Some(index);
                }
                cx.notify();
            }),
        )
        .into_any_element()
    }

    fn pull_divider(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(pulled) = self.splits.pulled else {
            return;
        };
        let area = self.splits.area.get();
        let place = event.position - area.origin;
        let project = self.project().clone();
        let dividers = project.read(cx).panes().dividers();
        let position = match dividers.get(pulled).map(|divider| divider.direction) {
            Some(SplitDirection::Right) => place.x / area.size.width,
            Some(SplitDirection::Down) => place.y / area.size.height,
            None => return,
        };
        project.update(cx, |project, cx| {
            project.move_divider(pulled, position.into(), cx);
        });
    }

    fn drop_divider(&mut self, cx: &mut Context<Self>) {
        if self.splits.pulled.take().is_some() {
            self.project().read(cx).finish_moving_divider();
            cx.notify();
        }
    }

    fn divider_pull(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let area = Rc::clone(&self.splits.area);
        let is_pulled = self.splits.pulled.is_some();
        let main = cx.weak_entity();
        canvas(
            move |bounds, _, _| area.set(bounds),
            move |_, (), window, _| {
                if !is_pulled {
                    return;
                }
                let moved = main.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moved.update(cx, |main, cx| main.pull_divider(event, cx));
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = main.update(cx, MainWindow::drop_divider);
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }
}

fn split_title(
    place: usize,
    pane: PaneId,
    title: SharedString,
    is_active: bool,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    let hint = SharedString::from(described("Close split", "view.split.close", cx));
    let close = div()
        .id(("close-split", place))
        .debug_selector(move || format!("close-split-{place}"))
        .role(Role::Button)
        .aria_label("Close split")
        .flex_none()
        .p(px(5.0))
        .rounded(theme.radius)
        .hover(|style| style.bg(theme.hover))
        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
        .child(icon("windowClose", CLOSE_ICON, theme.muted))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(cx.listener(move |main, _: &ClickEvent, window, cx| {
            let project = main.project().clone();
            project.update(cx, |project, cx| project.close_pane(pane, window, cx));
        }));
    let (color, weight) = if is_active {
        (theme.accent, FontWeight::SEMIBOLD)
    } else {
        (theme.muted, FontWeight::NORMAL)
    };
    div()
        .debug_selector(move || format!("split-title-{place}"))
        .flex_none()
        .h(px(row_height(TITLE_HEIGHT)))
        .flex()
        .items_center()
        .pl(px(10.0))
        .pr(px(2.0))
        .gap(space(6.0))
        .bg(theme.background)
        .border_color(if is_active {
            theme.accent
        } else {
            theme.border
        })
        .border_b(px(if is_active { 2.0 } else { 1.0 }))
        .text_size(small_font_size())
        .text_color(color)
        .font_weight(weight)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |main, _, window, cx| {
                window.prevent_default();
                main.use_pane(pane, window, cx);
            }),
        )
        .child(div().flex_1().min_w_0().truncate().child(title))
        .child(close)
}
