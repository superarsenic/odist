mod keyboard;
mod places;
mod press;

pub use keyboard::{CommandHost, Keyboard};
pub use places::KeyPlaces;
pub use press::key_press;

use gpui::{App, Global, Subscription};
use scribe_commands::Keymap;

pub struct Keys {
    pub keymap: Keymap,
    pub places: KeyPlaces,
    _layout_changes: Subscription,
}

impl Global for Keys {}

pub fn prepare(cx: &mut App) {
    let layout_changes = cx.on_keyboard_layout_change(|cx| {
        cx.global_mut::<Keys>().places = current_places(cx);
    });
    let keys = Keys {
        keymap: Keymap::default(),
        places: current_places(cx),
        _layout_changes: layout_changes,
    };
    cx.set_global(keys);
}

fn current_places(cx: &App) -> KeyPlaces {
    KeyPlaces::of(cx.keyboard_mapper().as_ref(), cx.keyboard_layout().name())
}
