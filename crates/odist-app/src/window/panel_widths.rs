use super::main_window::MainWindow;
use crate::platform::room_in;
use crate::theme::Theme;
use crate::theme::in_units;
use crate::theme::px;
use gpui::{
    AnyElement, App, Context, CursorStyle, DispatchPhase, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Styled, Window,
    canvas, div,
};
use odist_workspace::{ComputerSettings, SidePanel, USUAL_PANEL_WIDTH, WIDEST_PANEL};

const ROOM_FOR_TEXT: f32 = 400.0;
const GRIP: f32 = 9.0;
const STEP: f32 = 20.0;
pub const SIDE_PANELS: [SidePanel; 2] = [SidePanel::Chapters, SidePanel::Settings];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelStep {
    Wider,
    Narrower,
}

#[derive(Clone, Copy, Debug)]
pub struct Pulled {
    panel: SidePanel,
    mouse_at_start: f32,
    width_at_start: f32,
    width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Widths {
    chapters: Option<f32>,
    settings: Option<f32>,
}

impl Widths {
    fn of(self, panel: SidePanel) -> f32 {
        let width = match panel {
            SidePanel::Chapters => self.chapters,
            SidePanel::Settings => self.settings,
        };
        width.unwrap_or(0.0)
    }

    fn fitting(self, window_width: f32) -> Self {
        let room = window_width - ROOM_FOR_TEXT;
        let settings = self
            .settings
            .map(|wanted| wanted.min(room.max(USUAL_PANEL_WIDTH)));
        let least = settings.map_or(USUAL_PANEL_WIDTH, |_| SidePanel::Chapters.narrowest());
        let beside = (room - settings.unwrap_or(0.0)).max(least);
        Self {
            chapters: self.chapters.map(|wanted| wanted.min(beside)),
            settings,
        }
    }
}

impl MainWindow {
    fn is_panel_shown(&self, panel: SidePanel) -> bool {
        match panel {
            SidePanel::Chapters => self.side.is_shown(),
            SidePanel::Settings => self.settings.is_some(),
        }
    }

    fn wanted_width(&self, panel: SidePanel, cx: &App) -> f32 {
        let pulled = self.pulled_panel.filter(|pulled| pulled.panel == panel);
        pulled.map_or_else(
            || {
                let settings = self.project().read(cx).settings();
                settings.map_or(USUAL_PANEL_WIDTH, |kept| kept.panel_width(panel))
            },
            |pulled| pulled.width,
        )
    }

    pub(super) fn panel_width(&self, panel: SidePanel, window: &Window, cx: &App) -> f32 {
        let wanted = |panel| {
            self.is_panel_shown(panel)
                .then(|| self.wanted_width(panel, cx))
        };
        let widths = Widths {
            chapters: wanted(SidePanel::Chapters),
            settings: wanted(SidePanel::Settings),
        };
        let room = in_units(room_in(window).width);
        widths.fitting(room).of(panel)
    }

    pub(super) fn can_step_panel(&self, panel: SidePanel, step: PanelStep, cx: &App) -> bool {
        let width = self.wanted_width(panel, cx);
        self.is_panel_shown(panel)
            && !self.is_start_shown(cx)
            && match step {
                PanelStep::Wider => width < WIDEST_PANEL,
                PanelStep::Narrower => width > panel.narrowest(),
            }
    }

    pub(super) fn step_panel(
        &self,
        panel: SidePanel,
        step: PanelStep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let width = self.panel_width(panel, window, cx);
        let width = match step {
            PanelStep::Wider => width + STEP,
            PanelStep::Narrower => width - STEP,
        };
        self.keep_panels(window, cx, |kept| kept.set_panel_width(panel, width));
    }

    pub(super) fn reset_panels(
        &self,
        panels: &[SidePanel],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_panels(window, cx, |kept| {
            for panel in panels {
                kept.reset_panel_width(*panel);
            }
        });
    }

    fn keep_panels(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&ComputerSettings),
    ) {
        if let Some(settings) = self.project().read(cx).settings() {
            change(settings);
        }
        self.cover_view(window, cx);
        cx.notify();
    }

    fn press_panel_grip(
        &mut self,
        panel: SidePanel,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        cx.stop_propagation();
        if event.click_count == 2 {
            self.pulled_panel = None;
            self.reset_panels(&[panel], window, cx);
            return;
        }
        let width = self.panel_width(panel, window, cx);
        self.pulled_panel = Some(Pulled {
            panel,
            mouse_at_start: in_units(event.position.x),
            width_at_start: width,
            width,
        });
        cx.notify();
    }

    fn pull_panel(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pulled) = &mut self.pulled_panel else {
            return;
        };
        let moved = in_units(event.position.x) - pulled.mouse_at_start;
        let wanted = match pulled.panel {
            SidePanel::Chapters => pulled.width_at_start + moved,
            SidePanel::Settings => pulled.width_at_start - moved,
        };
        pulled.width = pulled.panel.within_limits(wanted);
        self.cover_view(window, cx);
        cx.notify();
    }

    fn drop_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pulled) = self.pulled_panel else {
            return;
        };
        let width = self.panel_width(pulled.panel, window, cx);
        self.pulled_panel = None;
        let is_moved = (width - pulled.width_at_start).abs() >= 0.5;
        self.keep_panels(window, cx, |kept| {
            if is_moved {
                kept.set_panel_width(pulled.panel, width);
            }
        });
    }

    pub(super) fn panel_grips(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.is_start_shown(cx) {
            return Vec::new();
        }
        let mut grips = vec![self.panel_pull(cx).into_any_element()];
        for panel in SIDE_PANELS {
            if self.is_panel_shown(panel) {
                grips.push(self.panel_grip(panel, window, cx));
            }
        }
        grips
    }

    fn panel_grip(&self, panel: SidePanel, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let name = match panel {
            SidePanel::Chapters => "sidebar-grip",
            SidePanel::Settings => "settings-grip",
        };
        let accent = Theme::of(cx).accent;
        let is_pulled = self
            .pulled_panel
            .is_some_and(|pulled| pulled.panel == panel);
        let edge = px(self.panel_width(panel, window, cx) - GRIP.midpoint(1.0));
        let line = div()
            .absolute()
            .left(px((GRIP - 1.0) / 2.0))
            .w(px(1.0))
            .h_full()
            .group_hover(name, |line| line.bg(accent));
        let line = if is_pulled { line.bg(accent) } else { line };
        let grip = div()
            .id(name)
            .debug_selector(move || name.into())
            .group(name)
            .occlude()
            .absolute()
            .top_0()
            .h_full()
            .w(px(GRIP))
            .cursor(CursorStyle::ResizeLeftRight)
            .child(line)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |main, event, window, cx| {
                    main.press_panel_grip(panel, event, window, cx);
                }),
            );
        match panel {
            SidePanel::Chapters => grip.left(edge),
            SidePanel::Settings => grip.right(edge),
        }
        .into_any_element()
    }

    fn panel_pull(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_pulled = self.pulled_panel.is_some();
        let main = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if !is_pulled {
                    return;
                }
                let moved = main.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moved.update(cx, |main, cx| main.pull_panel(event, window, cx));
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = main.update(cx, |main, cx| main.drop_panel(window, cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fitting(room: f32, chapters: Option<f32>, settings: Option<f32>) -> [f32; 2] {
        let widths = Widths { chapters, settings }.fitting(room);
        SIDE_PANELS.map(|panel| widths.of(panel))
    }

    #[test]
    fn the_sidebar_is_as_wide_as_the_settings_unless_the_text_needs_the_room() {
        let usual = Some(USUAL_PANEL_WIDTH);
        assert_eq!(fitting(1400.0, None, None), [0.0, 0.0]);
        assert_eq!(fitting(800.0, usual, None), [380.0, 0.0]);
        assert_eq!(fitting(1400.0, usual, usual), [380.0, 380.0]);
        assert_eq!(fitting(1100.0, usual, usual), [320.0, 380.0]);
        assert_eq!(fitting(800.0, usual, usual), [240.0, 380.0]);
    }

    #[test]
    fn wide_panels_give_way_to_the_text() {
        let wide = Some(WIDEST_PANEL);
        assert_eq!(fitting(2000.0, wide, wide), [640.0, 640.0]);
        assert_eq!(fitting(1500.0, wide, wide), [460.0, 640.0]);
        assert_eq!(fitting(900.0, wide, None), [500.0, 0.0]);
        assert_eq!(fitting(640.0, None, wide), [0.0, 380.0]);
    }
}
