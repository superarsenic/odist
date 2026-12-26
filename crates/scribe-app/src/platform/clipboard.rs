use gpui::{App, ClipboardItem, Global};
use scribe_interchange::{ClipboardContents, CopiedText};
use std::cell::RefCell;
use std::rc::Rc;

pub trait Clipboard {
    fn read(&self, cx: &mut App) -> ClipboardContents;
    fn write(&self, copied: &CopiedText, cx: &mut App) -> bool;
}

struct CurrentClipboard(Rc<dyn Clipboard>);

impl Global for CurrentClipboard {}

pub fn use_clipboard(clipboard: impl Clipboard + 'static, cx: &mut App) {
    cx.set_global(CurrentClipboard(Rc::new(clipboard)));
}

pub fn clipboard(cx: &App) -> Option<Rc<dyn Clipboard>> {
    cx.try_global::<CurrentClipboard>()
        .map(|current| Rc::clone(&current.0))
}

#[derive(Default)]
pub struct SystemClipboard(RefCell<Option<arboard::Clipboard>>);

impl SystemClipboard {
    fn with<T>(&self, use_it: impl FnOnce(&mut arboard::Clipboard) -> T) -> Option<T> {
        let mut system = self.0.borrow_mut();
        if system.is_none() {
            *system = arboard::Clipboard::new().ok();
        }
        system.as_mut().map(use_it)
    }
}

impl Clipboard for SystemClipboard {
    fn read(&self, cx: &mut App) -> ClipboardContents {
        let found = self.with(|system| {
            let html = system.get().html().ok();
            ClipboardContents::new(html, system.get_text().ok())
        });
        found.unwrap_or_else(|| {
            let item = cx.read_from_clipboard();
            ClipboardContents::new(None, item.and_then(|item| item.text()))
        })
    }

    fn write(&self, copied: &CopiedText, cx: &mut App) -> bool {
        let CopiedText { html, text } = copied;
        let written = self.with(|system| system.set_html(html, Some(text)).is_ok());
        written.unwrap_or_else(|| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            let kept = cx.read_from_clipboard().and_then(|item| item.text());
            kept.as_deref() == Some(text)
        })
    }
}

#[derive(Default)]
pub struct MemoryClipboard(RefCell<ClipboardContents>);

impl MemoryClipboard {
    pub fn holding(html: Option<&str>, text: Option<&str>) -> Self {
        let owned = |part: Option<&str>| part.map(str::to_owned);
        Self(RefCell::new(ClipboardContents::new(
            owned(html),
            owned(text),
        )))
    }
}

impl Clipboard for MemoryClipboard {
    fn read(&self, _: &mut App) -> ClipboardContents {
        self.0.borrow().clone()
    }

    fn write(&self, copied: &CopiedText, _: &mut App) -> bool {
        let CopiedText { html, text } = copied.clone();
        self.0
            .replace(ClipboardContents::new(Some(html), Some(text)));
        true
    }
}
