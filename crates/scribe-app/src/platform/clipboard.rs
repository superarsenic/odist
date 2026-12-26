use gpui::{App, ClipboardItem, Global};
use scribe_interchange::{ClipboardContents, CopiedText};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub trait Clipboard {
    fn read(&self, cx: &mut App) -> ClipboardContents;
    fn write(&self, copied: &CopiedText, cx: &mut App) -> bool;

    fn files(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn image(&self) -> Option<CopiedImage> {
        None
    }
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

    fn files(&self) -> Vec<PathBuf> {
        let files = self.with(|system| system.get().file_list().ok()).flatten();
        files.unwrap_or_default()
    }

    fn image(&self) -> Option<CopiedImage> {
        let image = self.with(|system| system.get_image().ok()).flatten()?;
        Some(CopiedImage {
            width: u32::try_from(image.width).ok()?,
            height: u32::try_from(image.height).ok()?,
            rgba: image.bytes.into_owned(),
        })
    }
}

#[derive(Default)]
pub struct MemoryClipboard {
    contents: RefCell<ClipboardContents>,
    files: RefCell<Vec<PathBuf>>,
    image: RefCell<Option<CopiedImage>>,
}

impl MemoryClipboard {
    pub fn holding(html: Option<&str>, text: Option<&str>) -> Self {
        let owned = |part: Option<&str>| part.map(str::to_owned);
        Self {
            contents: RefCell::new(ClipboardContents::new(owned(html), owned(text))),
            ..Self::default()
        }
    }

    pub fn holding_files(files: Vec<PathBuf>) -> Self {
        Self {
            files: RefCell::new(files),
            ..Self::default()
        }
    }

    pub fn holding_image(image: CopiedImage, text: Option<&str>) -> Self {
        Self {
            image: RefCell::new(Some(image)),
            ..Self::holding(None, text)
        }
    }
}

impl Clipboard for MemoryClipboard {
    fn read(&self, _: &mut App) -> ClipboardContents {
        self.contents.borrow().clone()
    }

    fn write(&self, copied: &CopiedText, _: &mut App) -> bool {
        let CopiedText { html, text } = copied.clone();
        self.contents
            .replace(ClipboardContents::new(Some(html), Some(text)));
        self.files.take();
        self.image.take();
        true
    }

    fn files(&self) -> Vec<PathBuf> {
        self.files.borrow().clone()
    }

    fn image(&self) -> Option<CopiedImage> {
        self.image.borrow().clone()
    }
}
