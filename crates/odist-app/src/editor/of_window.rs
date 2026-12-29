use gpui::{App, Global, WindowId};
use std::collections::HashMap;

struct Worn<T>(HashMap<WindowId, T>);

impl<T: 'static> Global for Worn<T> {}

impl<T> Default for Worn<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

pub trait OfWindow: Global + Clone + Default + PartialEq {
    fn in_window(window: WindowId, cx: &App) -> Self {
        let worn = cx.try_global::<Worn<Self>>();
        let own = worn.and_then(|worn| worn.0.get(&window));
        own.or_else(|| cx.try_global()).cloned().unwrap_or_default()
    }

    fn wear(self, window: WindowId, cx: &mut App) -> bool {
        let worn = cx.try_global::<Worn<Self>>();
        if worn.and_then(|worn| worn.0.get(&window)) == Some(&self) {
            return false;
        }
        cx.default_global::<Worn<Self>>().0.insert(window, self);
        true
    }

    fn take_off(window: WindowId, cx: &mut App) {
        if cx.has_global::<Worn<Self>>() {
            cx.global_mut::<Worn<Self>>().0.remove(&window);
        }
    }

    fn observe<V: 'static>(
        cx: &mut gpui::Context<V>,
        mut follow: impl FnMut(&mut V, &mut gpui::Context<V>) + Clone + 'static,
    ) -> [gpui::Subscription; 2] {
        let mut follow_worn = follow.clone();
        [
            cx.observe_global::<Self>(move |view, cx| follow(view, cx)),
            cx.observe_global::<Worn<Self>>(move |view, cx| follow_worn(view, cx)),
        ]
    }
}
