use gpui::{App, Decorations, Global, Window, WindowDecorations};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBarKind {
    Own,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarChange {
    Now,
    AtTheNextStart,
    NotOffered,
}

impl TitleBarKind {
    pub fn wanted(is_system_wanted: bool) -> Self {
        if is_system_wanted {
            Self::System
        } else {
            Self::Own
        }
    }

    pub fn decorations(self) -> WindowDecorations {
        match self {
            Self::Own => WindowDecorations::Client,
            Self::System => WindowDecorations::Server,
        }
    }
}

pub trait TitleBars {
    fn shown(&self, opened_with: TitleBarKind, window: &Window) -> TitleBarKind;
    fn change(&self, wanted: TitleBarKind, window: &Window) -> BarChange;
}

pub struct TitleBarsOfSystem;

struct CurrentTitleBars(Rc<dyn TitleBars>);

impl Global for CurrentTitleBars {}

pub fn use_title_bars(bars: impl TitleBars + 'static, cx: &mut App) {
    cx.set_global(CurrentTitleBars(Rc::new(bars)));
}

pub fn title_bars(cx: &App) -> Rc<dyn TitleBars> {
    cx.try_global::<CurrentTitleBars>().map_or_else(
        || Rc::new(TitleBarsOfSystem) as _,
        |current| Rc::clone(&current.0),
    )
}

const CHANGES_WHILE_OPEN: bool = cfg!(target_os = "linux");

impl TitleBars for TitleBarsOfSystem {
    fn shown(&self, opened_with: TitleBarKind, window: &Window) -> TitleBarKind {
        if !CHANGES_WHILE_OPEN {
            return opened_with;
        }
        match window.window_decorations() {
            Decorations::Server => TitleBarKind::System,
            Decorations::Client { .. } => TitleBarKind::Own,
        }
    }

    fn change(&self, wanted: TitleBarKind, window: &Window) -> BarChange {
        if !CHANGES_WHILE_OPEN {
            return BarChange::AtTheNextStart;
        }
        window.request_decorations(wanted.decorations());
        if self.shown(wanted, window) == wanted {
            BarChange::Now
        } else {
            BarChange::NotOffered
        }
    }
}
