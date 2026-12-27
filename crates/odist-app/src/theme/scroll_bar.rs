use super::Theme;
use super::size::px;
use gpui::{Hsla, Pixels, transparent_black};
use gpui_component::scroll::{ScrollbarMode, ScrollbarMotion, ScrollbarStyles};
use std::time::Duration;

pub const STRIP: f32 = 12.0;
pub const EDGE: f32 = 2.0;
pub const SHORTEST_THUMB: f32 = 32.0;

const THIN: f32 = 5.0;
const THICK: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbState {
    AtRest,
    BelowTheMouse,
    Pulled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbLook {
    pub thickness: Pixels,
    pub color: Hsla,
}

impl Theme {
    pub fn thumb_radius(&self) -> Pixels {
        self.radius.min(px(THICK))
    }

    pub fn scroll_thumb(&self, state: ThumbState) -> ThumbLook {
        let (thickness, strength) = match state {
            ThumbState::AtRest => (px(THIN), 0.45),
            ThumbState::BelowTheMouse => (px(THICK), 0.65),
            ThumbState::Pulled => (px(THICK), 0.85),
        };
        ThumbLook {
            thickness,
            color: self.muted.opacity(strength),
        }
    }

    pub(super) fn scroll_bars(&self) -> gpui_base::ScrollbarTheme {
        let at_rest = self.scroll_thumb(ThumbState::AtRest);
        let below_the_mouse = self.scroll_thumb(ThumbState::BelowTheMouse);
        let pulled = self.scroll_thumb(ThumbState::Pulled);
        let clear = transparent_black();
        let styles = ScrollbarStyles::default()
            .track(|track| track.bg(clear).border_color(clear).width(px(STRIP)))
            .thumb(|thumb| {
                thumb
                    .bg(at_rest.color)
                    .width(at_rest.thickness)
                    .inset(px(EDGE))
                    .radius(self.thumb_radius())
                    .min_length(px(SHORTEST_THUMB))
            })
            .thumb_hover(|thumb| {
                thumb
                    .bg(below_the_mouse.color)
                    .width(below_the_mouse.thickness)
            })
            .thumb_active(|thumb| thumb.bg(pulled.color).width(pulled.thickness));
        gpui_base::ScrollbarTheme::new()
            .with_mode(ScrollbarMode::Always)
            .with_motion(ScrollbarMotion::default().with_expand(Duration::ZERO))
            .with_styles(styles)
    }
}
