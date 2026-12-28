use super::toolbar::icon;
use crate::platform::frame_of;
use crate::theme::Theme;
use crate::theme::{px, space};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, InteractiveElement, IntoElement, ParentElement,
    Pixels, SharedString, Styled, Window, canvas, div, point, size,
};

const GAP: f32 = 12.0;
const CLEAR_OF_THE_MENUS: f32 = 40.0;
const DIVIDER_HEIGHT: f32 = 16.0;
const ICON: f32 = 14.0;
const NARROWEST: f32 = 70.0;

pub fn centred_title(title: String, cx: &App) -> AnyElement {
    let title = SharedString::from(title);
    let theme = Theme::of(cx);
    let placed = canvas(
        move |room, window, cx| {
            let room = Bounds {
                origin: point(room.left() + px(GAP), room.top()),
                size: size(
                    (room.size.width - px(GAP * 2.0)).max(px(0.0)),
                    room.size.height,
                ),
            };
            let unlimited = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
            let mut shown = in_the_middle(title.clone(), &theme);
            let mut extent = shown.layout_as_root(unlimited, window, cx);
            let middle = frame_of(window).center().x;
            let left = left_in_the_middle(room, extent.width, middle);
            if left.is_none() {
                if room.size.width < px(NARROWEST) {
                    return None;
                }
                shown = beside_the_menus(title, room.size.width, &theme);
                extent = shown.layout_as_root(unlimited, window, cx);
            }
            let top = room.center().y - extent.height / 2.0;
            let origin = point(left.unwrap_or(room.left()), top);
            shown.prepaint_at(origin, window, cx);
            Some(shown)
        },
        |_, shown, window: &mut Window, cx| {
            if let Some(mut shown) = shown {
                shown.paint(window, cx);
            }
        },
    );
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(placed.size_full())
        .into_any_element()
}

fn in_the_middle(title: SharedString, theme: &Theme) -> AnyElement {
    div()
        .debug_selector(|| "window-title".into())
        .whitespace_nowrap()
        .text_color(theme.muted)
        .child(title)
        .into_any_element()
}

fn beside_the_menus(title: SharedString, width: Pixels, theme: &Theme) -> AnyElement {
    let divider = div()
        .debug_selector(|| "title-divider".into())
        .flex_none()
        .w(px(1.0))
        .h(px(DIVIDER_HEIGHT))
        .bg(theme.border);
    let name = div()
        .debug_selector(|| "window-title".into())
        .min_w_0()
        .flex()
        .items_center()
        .gap(space(6.0))
        .child(div().flex_none().child(icon("file", ICON, theme.muted)))
        .child(div().min_w_0().truncate().child(title));
    div()
        .w(width)
        .flex()
        .items_center()
        .gap(px(GAP))
        .text_color(theme.muted)
        .child(divider)
        .child(div().flex_1().min_w_0().flex().justify_center().child(name))
        .into_any_element()
}

fn left_in_the_middle(room: Bounds<Pixels>, width: Pixels, middle: Pixels) -> Option<Pixels> {
    let left = middle - width / 2.0;
    (left >= room.left() + px(CLEAR_OF_THE_MENUS) && left + width <= room.right()).then_some(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_is_in_the_middle_only_where_nothing_stands_in_its_way() {
        let room = Bounds {
            origin: point(px(300.0), px(0.0)),
            size: size(px(500.0), px(34.0)),
        };
        let left = |width: f32, middle: f32| left_in_the_middle(room, px(width), px(middle));
        assert_eq!(left(100.0, 500.0), Some(px(450.0)));
        assert_eq!(left(100.0, 390.0), Some(px(340.0)));
        assert_eq!(left(100.0, 389.0), None);
        assert_eq!(left(300.0, 400.0), None);
        assert_eq!(left(300.0, 700.0), None);
        assert_eq!(left(600.0, 500.0), None);
    }
}
