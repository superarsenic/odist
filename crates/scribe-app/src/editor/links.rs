use super::notice::Refusal;
use super::page::Page;
use super::view::EditorView;
use crate::platform::clipboard;
use gpui::{Bounds, Context, EventEmitter, MouseMoveEvent, Pixels, Window};
use scribe_commands::Condition;
use scribe_core::edit::{self, LinkedText};
use scribe_interchange::{ClipboardContents, external};
use scribe_scene::Point;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkCommand {
    Edit,
    Open,
    Remove,
}

impl LinkCommand {
    pub fn called(id: &str) -> Option<Self> {
        match id.strip_prefix("editor.link.")? {
            "edit" => Some(Self::Edit),
            "open" => Some(Self::Open),
            "remove" => Some(Self::Remove),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PointedLink {
    pub address: Arc<str>,
    pub place: Bounds<Pixels>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkEvent {
    Edit,
    Open(Arc<str>),
    PointedAt(Option<PointedLink>),
}

impl EventEmitter<LinkEvent> for EditorView {}

impl Page {
    pub fn link(&self) -> Option<LinkedText> {
        edit::link_in(self.document(), self.selection())
    }

    pub(super) fn meets_on_link(&self, condition: Condition) -> bool {
        match condition {
            Condition::OnLink => self.link().is_some(),
            Condition::CanHoldLink => true,
            _ => false,
        }
    }

    pub(super) fn run_on_link(&mut self, command: LinkCommand) -> Result<(), Refusal> {
        match command {
            LinkCommand::Edit | LinkCommand::Open => Ok(()),
            LinkCommand::Remove => {
                self.commit(edit::set_link(self.document(), self.selection(), None))
            }
        }
    }

    pub fn link_to(&mut self, address: &str, title: &str) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let is_new = selection.is_empty() && edit::link_at(document, selection.caret).is_none();
        let edit = if is_new {
            let marks = self.typing_marks();
            edit::insert_linked_text(document, selection, title, address, &marks)
        } else {
            edit::set_link(document, selection, Some(address))
        };
        self.commit(edit)
    }

    fn pasted_link(&self, contents: &ClipboardContents) -> Option<Arc<str>> {
        let address = external(contents.text.as_deref()?)?;
        let selection = self.selection();
        if selection.is_empty() || !self.document().selected_cells(selection).is_empty() {
            return None;
        }
        let selected = self.copied_fragment(false)?.plain_text();
        external(&selected).is_none().then_some(address)
    }
}

impl EditorView {
    pub(super) fn ask_about_link(&mut self, command: LinkCommand, cx: &mut Context<Self>) {
        let link = self.page.link();
        match command {
            LinkCommand::Open => {
                if let Some(link) = link {
                    cx.emit(LinkEvent::Open(link.address));
                }
            }
            _ => cx.emit(LinkEvent::Edit),
        }
    }

    pub fn link_to(
        &mut self,
        address: &str,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(window, cx, |page| page.link_to(address, title));
    }

    pub(super) fn link_selection(
        &mut self,
        contents: &ClipboardContents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(address) = self.page.pasted_link(contents) else {
            return false;
        };
        if clipboard(cx).is_some_and(|clipboard| clipboard.image().is_some()) {
            return false;
        }
        self.link_to(&address, "", window, cx);
        true
    }

    fn link_at(&mut self, point: Point) -> Option<PointedLink> {
        let (position, area) = self.page.layout_mut().character_at(point)?;
        let link = edit::link_at(self.page.document(), position)?;
        (position.offset < link.to).then(|| PointedLink {
            address: link.address,
            place: self.in_window(area),
        })
    }

    pub(super) fn open_link_at(
        &mut self,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.on_page(position);
        let Some(link) = self.link_at(place) else {
            return false;
        };
        self.point_at_link(None, cx);
        cx.emit(LinkEvent::Open(link.address));
        true
    }

    pub(super) fn see_link_below(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let is_free = event.pressed_button.is_none() && self.is_over_text(event.position);
        let place = self.on_page(event.position);
        let link = is_free.then(|| self.link_at(place)).flatten();
        self.point_at_link(link, cx);
    }

    pub(super) fn point_at_link(&mut self, link: Option<PointedLink>, cx: &mut Context<Self>) {
        let address = |link: &Option<PointedLink>| link.as_ref().map(|link| link.address.clone());
        if address(&link) != address(&self.link_below_mouse) {
            self.link_below_mouse.clone_from(&link);
            cx.emit(LinkEvent::PointedAt(link));
            cx.notify();
        }
    }
}
