mod file;
mod keyboard;
mod own;
mod places;
mod press;

pub use file::{KeyFile, NewKeys, TIME_BETWEEN_LOOKS};
pub use keyboard::{CommandHost, Keyboard};
pub use own::OwnCommand;
pub use places::KeyPlaces;
pub use press::key_press;

use gpui::{App, Global, KeystrokeEvent, Subscription, Window};
use scribe_commands::{KeyPress, Keymap, KeymapFile};
use std::sync::Arc;

pub struct Keys {
    pub keymap: Arc<Keymap>,
    pub uses_vim: bool,
    pub places: KeyPlaces,
    file: KeymapFile,
    own: Vec<OwnCommand>,
    _layout_changes: Subscription,
}

impl Global for Keys {}

impl Keys {
    pub fn shown_for(&self, command: &str) -> String {
        self.keymap.keys_of(command, self.uses_vim)
    }

    pub fn press_of(&self, event: &KeystrokeEvent, window: &Window) -> Option<KeyPress> {
        key_press(
            &event.keystroke,
            window.modifiers(),
            event.input_preference,
            &self.places,
        )
    }
}

pub fn prepare(cx: &mut App) {
    let layout_changes = cx.on_keyboard_layout_change(|cx| {
        cx.global_mut::<Keys>().places = current_places(cx);
    });
    let keys = Keys {
        keymap: Arc::new(Keymap::default()),
        uses_vim: false,
        places: current_places(cx),
        file: KeymapFile::default(),
        own: Vec::new(),
        _layout_changes: layout_changes,
    };
    cx.set_global(keys);
}

fn current_places(cx: &App) -> KeyPlaces {
    KeyPlaces::of(cx.keyboard_mapper().as_ref(), cx.keyboard_layout().name())
}
