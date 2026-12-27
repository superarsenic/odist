use gpui::{App, Decorations, Window};

const DESKTOPS_WITH_BARS: [&str; 2] = ["Wayland", "X11"];

pub fn has_own_title_bar(window: &Window, cx: &App) -> bool {
    let may_add_bar = DESKTOPS_WITH_BARS.contains(&cx.compositor_name());
    !may_add_bar || matches!(window.window_decorations(), Decorations::Client { .. })
}
