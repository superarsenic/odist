use super::aids::Aids;
use super::notice::{Notice, Refusal};
use super::page::Page;
use super::paste_bar::PasteBar;
use super::view::EditorView;
use crate::platform::clipboard;
use gpui::{
    AppContext, Context, EventEmitter, Modifiers, ModifiersChangedEvent, Subscription, Task, Window,
};
use odist_core::style::Styles;
use odist_core::{Document, Selection, StyleSheet};
use odist_interchange::{
    Assets, Cancel, ClipboardContents, CopiedText, ImportError, Paste, PasteLook, PasteTarget,
    assets_used_by, read_paste,
};
use std::sync::Arc;

const READ_AT_ONCE_BYTES: usize = 256 * 1024;
const CONTROL_ALONE: &str = "control";
const MOST_READINGS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteWish {
    Usual,
    Look(PasteLook),
    Nested,
}

#[derive(Clone, Debug)]
pub struct PicturesCopied(pub Document);

#[derive(Clone, Debug)]
pub struct PicturesPasted(pub Assets);

impl EventEmitter<PicturesCopied> for EditorView {}
impl EventEmitter<PicturesPasted> for EditorView {}

struct Offered {
    paste: Paste,
    look: PasteLook,
    revision: u64,
    selection: Selection,
    is_control_alone: bool,
    _keys: Subscription,
}

#[derive(Default)]
pub struct Pasting {
    written: Arc<Styles>,
    offered: Option<Offered>,
    reading: Option<Reading>,
}

struct Reading {
    cancel: Cancel,
    _task: Task<()>,
}

impl Pasting {
    #[must_use]
    pub fn for_another_view(&self) -> Self {
        Self {
            written: Arc::clone(&self.written),
            ..Self::default()
        }
    }

    pub fn withdraw_offer(&mut self) {
        self.offered = None;
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.cancel.ask();
    }
}

struct Aim {
    document: Document,
    selection: Selection,
    revision: u64,
    sheet: StyleSheet,
}

impl Aim {
    fn read(
        &self,
        contents: &ClipboardContents,
        cancel: &Cancel,
    ) -> Result<Option<Paste>, ImportError> {
        let target = PasteTarget {
            document: &self.document,
            selection: self.selection,
            sheet: &self.sheet,
        };
        read_paste(contents, &target, false, cancel)
    }

    fn is_still_right(&self, page: &Page) -> bool {
        self.revision == page.revision() && self.selection == page.selection()
    }
}

impl Offered {
    fn is_outdated(&self, page: &Page) -> bool {
        self.revision != page.revision() || self.selection != page.selection()
    }
}

impl EditorView {
    pub fn set_written_styles(&mut self, written: Arc<Styles>) {
        self.pasting.written = written;
    }

    fn sheet(&self) -> StyleSheet {
        StyleSheet::new(Styles::clone(&self.pasting.written))
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let whole_cells = self.input_mode().selects_whole_cells();
        let fragment = self.page.copied_fragment(whole_cells);
        fragment.is_some_and(|fragment| self.put_on_clipboard(&fragment, cx))
    }

    pub fn put_on_clipboard(&self, fragment: &Document, cx: &mut Context<Self>) -> bool {
        let copied = CopiedText::of(
            fragment,
            &self.sheet(),
            &Assets::new(),
            self.page.layout().headings(),
        );
        let is_written = clipboard(cx).is_some_and(|clipboard| clipboard.write(&copied, cx));
        if is_written && !assets_used_by(fragment).is_empty() {
            cx.emit(PicturesCopied(fragment.clone()));
        }
        is_written
    }

    pub fn add_copied_pictures(
        &self,
        fragment: &Document,
        assets: &Assets,
        cx: &mut Context<Self>,
    ) {
        let sheet = self.sheet();
        let Some(clipboard) = clipboard(cx) else {
            return;
        };
        let headings = self.page.layout().headings();
        let without = CopiedText::of(fragment, &sheet, &Assets::new(), headings);
        let without = ClipboardContents::new(Some(without.html), Some(without.text));
        if clipboard.read(cx).own == without.own {
            clipboard.write(&CopiedText::of(fragment, &sheet, assets, headings), cx);
        }
    }

    pub(super) fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let whole_cells = self.input_mode().selects_whole_cells();
        if self.page.copied_fragment(whole_cells).is_none() {
            return;
        }
        if self.copy(cx) {
            self.change(window, cx, Page::erase_copied);
        } else {
            cx.emit(Notice::NotCut);
        }
    }

    pub(super) fn paste(&mut self, wish: PasteWish, window: &mut Window, cx: &mut Context<Self>) {
        let contents = clipboard(cx).map(|clipboard| clipboard.read(cx));
        let is_rich = !matches!(wish, PasteWish::Look(PasteLook::Plain) | PasteWish::Nested);
        if is_rich
            && let Some(contents) = &contents
            && self.link_selection(contents, window, cx)
        {
            self.pasting.reading = None;
            return;
        }
        let is_foreign = contents
            .as_ref()
            .is_some_and(|contents| contents.own.is_none());
        if is_foreign && is_rich {
            let text = contents
                .as_ref()
                .and_then(|contents| contents.text.as_deref());
            let has_text = text.is_some_and(|text| !text.trim().is_empty());
            if self.paste_files(window, cx) || (!has_text && self.paste_image(window, cx)) {
                self.pasting.reading = None;
                return;
            }
        }
        let Some(contents) = contents.filter(|contents| !contents.is_empty()) else {
            return;
        };
        let aim = self.aim();
        if contents.size() <= READ_AT_ONCE_BYTES {
            self.pasting.reading = None;
            let read = aim.read(&contents, &Cancel::default());
            self.finish_paste(read, wish, window, cx);
        } else {
            self.read_in_background(aim, contents, wish, window, cx);
        }
    }

    fn aim(&self) -> Aim {
        Aim {
            document: self.page.document().clone(),
            selection: self.page.selection(),
            revision: self.page.revision(),
            sheet: self.sheet(),
        }
    }

    fn read_in_background(
        &mut self,
        first: Aim,
        contents: ClipboardContents,
        wish: PasteWish,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let contents = Arc::new(contents);
        let cancel = Cancel::default();
        let asked = cancel.clone();
        let task = cx.spawn_in(window, async move |view, cx| {
            let mut aim = first;
            for reading in 1..=MOST_READINGS {
                let (contents, cancel) = (Arc::clone(&contents), asked.clone());
                let read = cx.background_spawn(async move {
                    let read = aim.read(&contents, &cancel);
                    (aim, read)
                });
                let (used, read) = read.await;
                let next = view.update_in(cx, |view, window, cx| {
                    if reading < MOST_READINGS && !used.is_still_right(&view.page) {
                        return Some(view.aim());
                    }
                    view.finish_paste(read, wish, window, cx);
                    None
                });
                let Ok(Some(next)) = next else {
                    return;
                };
                aim = next;
            }
        });
        self.pasting.reading = Some(Reading {
            cancel,
            _task: task,
        });
    }

    fn finish_paste(
        &mut self,
        read: Result<Option<Paste>, ImportError>,
        wish: PasteWish,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page.composed_text().is_some() {
            return;
        }
        let paste = match read {
            Ok(Some(paste)) => paste,
            Ok(None) | Err(ImportError::Cancelled) => return,
            Err(_) => return cx.emit(Notice::NotPasted),
        };
        let look = match wish {
            PasteWish::Look(look) => look,
            PasteWish::Usual if self.worn::<Aids>(cx).keeps_pasted_look => PasteLook::Original,
            PasteWish::Usual | PasteWish::Nested => PasteLook::Mine,
        };
        let earlier = self.page.revision();
        self.change(window, cx, |page| match wish {
            PasteWish::Nested => page.paste_nested(&paste),
            _ => page.paste(&paste, look),
        });
        if self.page.revision() == earlier {
            return;
        }
        if paste.refused.is_some() {
            cx.emit(Notice::PastedAsText);
        } else if paste.pictures_left_out > 0 {
            cx.emit(Notice::PicturesLeftOut);
        }
        if !paste.assets.is_empty() {
            cx.emit(PicturesPasted(paste.assets.clone()));
        }
        let was_plain_asked = wish == PasteWish::Look(PasteLook::Plain);
        if paste.offers_looks && wish != PasteWish::Nested && !was_plain_asked {
            self.offer_looks(paste, look, cx);
        }
    }

    fn offer_looks(&mut self, paste: Paste, look: PasteLook, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, _, cx| {
            if event.keystroke.key == CONTROL_ALONE {
                return;
            }
            let _ = view.update(cx, |view, _| view.control_is_not_alone());
        });
        self.pasting.offered = Some(Offered {
            paste,
            look,
            revision: self.page.revision(),
            selection: self.page.selection(),
            is_control_alone: false,
            _keys: keys,
        });
        cx.notify();
    }

    pub fn paste_look(&self) -> Option<PasteLook> {
        self.pasting.offered.as_ref().map(|offered| offered.look)
    }

    pub(super) fn choose_paste_look(
        &mut self,
        look: PasteLook,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let offered = self.pasting.offered.take();
        let Some(mut offered) = offered else {
            return;
        };
        if offered.look != look {
            let mut is_switched = false;
            self.change(window, cx, |page| {
                is_switched = page.paste_instead(&offered.paste, look)?;
                Ok(())
            });
            if is_switched {
                offered.look = look;
            }
            offered.revision = self.page.revision();
            offered.selection = self.page.selection();
        }
        self.pasting.offered = Some(offered);
        cx.notify();
    }

    pub fn close_paste_looks(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was_open = self.pasting.offered.take().is_some();
        if was_open {
            if self.paste_bar.is_focused(window) {
                window.focus(&self.focus, cx);
            }
            cx.notify();
        }
        was_open
    }

    pub(super) fn close_outdated_paste_looks(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let offered = self.pasting.offered.as_ref();
        if offered.is_some_and(|offered| offered.is_outdated(&self.page)) {
            self.close_paste_looks(window, cx);
        }
    }

    pub(super) fn control_is_not_alone(&mut self) {
        if let Some(offered) = &mut self.pasting.offered {
            offered.is_control_alone = false;
        }
    }

    pub(super) fn follow_modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.target_below_mouse.is_some() {
            cx.notify();
        }
        let Some(offered) = &mut self.pasting.offered else {
            return;
        };
        let was_alone = std::mem::take(&mut offered.is_control_alone);
        if event.modifiers == Modifiers::control() {
            offered.is_control_alone = true;
        } else if was_alone && !event.modifiers.modified() {
            window.focus(&self.paste_bar, cx);
            cx.notify();
        }
    }

    pub(super) fn paste_bar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<PasteBar> {
        let look = self.paste_look()?;
        let caret = self.shown_caret()?;
        let caret = self.in_window(caret);
        let is_focused = self.paste_bar.is_focused(window);
        PasteBar::beside(caret, self.area(), self.covered(), look, is_focused, cx)
    }
}

impl Page {
    pub(super) fn paste_instead(
        &mut self,
        paste: &Paste,
        look: PasteLook,
    ) -> Result<bool, Refusal> {
        self.run(super::EditorCommand::Undo)?;
        let earlier = self.revision();
        let pasted = self.paste(paste, look);
        if pasted.is_err() || self.revision() == earlier {
            self.run(super::EditorCommand::Redo)?;
            return Ok(false);
        }
        Ok(true)
    }
}
