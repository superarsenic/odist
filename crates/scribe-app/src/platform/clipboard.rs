use gpui::{App, ClipboardItem, Global};
use std::rc::Rc;

pub trait Clipboard {
    fn read_text(&self, cx: &mut App) -> Option<String>;
    fn write_text(&self, text: String, cx: &mut App);
}

pub struct SystemClipboard;

struct CurrentClipboard(Rc<dyn Clipboard>);

impl Global for CurrentClipboard {}

pub fn use_clipboard(clipboard: impl Clipboard + 'static, cx: &mut App) {
    cx.set_global(CurrentClipboard(Rc::new(clipboard)));
}

pub fn clipboard(cx: &App) -> Option<Rc<dyn Clipboard>> {
    cx.try_global::<CurrentClipboard>()
        .map(|current| Rc::clone(&current.0))
}

impl Clipboard for SystemClipboard {
    fn read_text(&self, cx: &mut App) -> Option<String> {
        cx.read_from_clipboard()?.text()
    }

    fn write_text(&self, text: String, cx: &mut App) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}
