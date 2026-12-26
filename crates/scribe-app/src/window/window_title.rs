use gpui::{
    AnyElement, AvailableSpace, Bounds, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Styled, Window, canvas, div, point, prelude::FluentBuilder, px, size,
};

const GAP: f32 = 12.0;

pub fn centred_title(title: String) -> AnyElement {
    let title = SharedString::from(title);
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
            let mut shown = label(title.clone(), None);
            let mut extent = shown.layout_as_root(unlimited, window, cx);
            if extent.width > room.size.width {
                shown = label(title, Some(room.size.width));
                extent = shown.layout_as_root(unlimited, window, cx);
            }
            let middle = window.viewport_size().width / 2.0;
            let left = left_of(room, extent.width, middle);
            let top = room.center().y - extent.height / 2.0;
            shown.prepaint_at(point(left, top), window, cx);
            shown
        },
        |_, mut shown, window: &mut Window, cx| shown.paint(window, cx),
    );
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(placed.size_full())
        .into_any_element()
}

fn label(title: SharedString, width: Option<Pixels>) -> AnyElement {
    div()
        .debug_selector(|| "window-title".into())
        .whitespace_nowrap()
        .when_some(width, |label, width| label.w(width).truncate())
        .child(title)
        .into_any_element()
}

fn left_of(room: Bounds<Pixels>, width: Pixels, middle: Pixels) -> Pixels {
    let last = (room.right() - width).max(room.left());
    (middle - width / 2.0).clamp(room.left(), last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_leaves_the_middle_only_where_something_stands_in_its_way() {
        let room = Bounds {
            origin: point(px(300.0), px(0.0)),
            size: size(px(500.0), px(34.0)),
        };
        assert_eq!(left_of(room, px(100.0), px(500.0)), px(450.0));
        assert_eq!(left_of(room, px(300.0), px(400.0)), px(300.0));
        assert_eq!(left_of(room, px(300.0), px(700.0)), px(500.0));
        assert_eq!(left_of(room, px(600.0), px(500.0)), px(300.0));
    }
}
