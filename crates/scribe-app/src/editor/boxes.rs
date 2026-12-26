use super::notice::Refusal;
use super::page::Page;
use super::view::EditorView;
use gpui::{Bounds, Context, MouseButton, MouseDownEvent, Pixels, Window};
use scribe_commands::Condition;
use scribe_core::edit::{self, Side};
use scribe_core::style::BoxStyleRef;
use scribe_core::{ColorChoice, Id, Node, attribute};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxCommand {
    Toggle(BoxStyleRef),
    Remove,
    AddParagraph(Side),
    Color(Option<ColorChoice>),
    Label,
}

const COMMANDS: [(&str, BoxCommand); 4] = [
    ("label", BoxCommand::Label),
    ("remove", BoxCommand::Remove),
    ("paragraphBefore", BoxCommand::AddParagraph(Side::Before)),
    ("paragraphAfter", BoxCommand::AddParagraph(Side::After)),
];

impl BoxCommand {
    pub fn called(id: &str) -> Option<Self> {
        let name = id.strip_prefix("editor.callout.")?;
        let mut styles = BoxStyleRef::BUILT_IN.into_iter();
        let toggle = styles.find(|style| style.name() == name).map(Self::Toggle);
        let mut commands = COMMANDS.iter();
        toggle.or_else(|| {
            commands
                .find(|(known, _)| *known == name)
                .map(|(_, command)| *command)
        })
    }
}

impl Page {
    pub(super) fn meets_in_box(&self, condition: Condition) -> bool {
        let (document, selection) = (self.document(), self.selection());
        match condition {
            Condition::CanHoldBox | Condition::HasBoxStyle => {
                edit::can_toggle_callout(document, selection)
            }
            Condition::InBox => edit::callout_around(document, selection).is_some(),
            _ => false,
        }
    }

    pub(super) fn run_in_box(&mut self, command: BoxCommand) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let edit = match command {
            BoxCommand::Label => return Ok(()),
            BoxCommand::Color(color) => edit::set_callout_color(document, selection, color),
            BoxCommand::Toggle(style) => edit::toggle_callout(document, selection, style),
            BoxCommand::Remove => edit::remove_callout(document, selection),
            BoxCommand::AddParagraph(side) => {
                edit::insert_beside_callout(document, selection, side)
            }
        };
        self.commit(edit)
    }

    pub fn has_box_color(&self, color: Option<ColorChoice>) -> bool {
        self.box_style().is_some() && self.box_color() == color
    }

    pub fn box_style(&self) -> Option<BoxStyleRef> {
        let callout = edit::callout_around(self.document(), self.selection())?;
        let kind = callout.attributes.get(attribute::CALLOUT_KIND);
        let style = kind.and_then(|kind| BoxStyleRef::from_name(kind.as_str()?));
        Some(
            style
                .filter(|style| self.styles().has_box(*style))
                .unwrap_or_default(),
        )
    }

    pub fn box_color(&self) -> Option<ColorChoice> {
        let callout = edit::callout_around(self.document(), self.selection())?;
        let own = callout.attributes.get(attribute::CALLOUT_COLOR)?;
        ColorChoice::from_text(own.as_str()?)
    }

    pub fn label_of_box(&self, callout: Id) -> Option<String> {
        let shown = self.styles().callout(self.document().node(callout)?);
        Some(
            shown
                .label
                .map_or_else(String::new, |label| label.to_string()),
        )
    }

    fn name_box(&mut self, callout: Id, label: &str) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let Some(node) = document.node(callout) else {
            return Ok(());
        };
        let unnamed = Node {
            attributes: node.attributes.with(attribute::CALLOUT_TITLE, None),
            ..Node::clone(node)
        };
        let usual = self.styles().callout(&unnamed).label;
        let edit = edit::set_callout_title(document, selection, callout, label, usual.as_deref());
        if edit.is_empty() {
            return Ok(());
        }
        self.commit_in_place(edit)
    }

    pub fn is_on_in_box(&self, command: BoxCommand) -> bool {
        match command {
            BoxCommand::Toggle(style) => {
                edit::has_callout_style(self.document(), self.selection(), style)
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelWanted(pub Id);

impl EditorView {
    pub(super) fn press_label(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let place = self.on_page(event.position);
        let callout = self.page().layout().box_label_at(place);
        let Some(callout) = callout.filter(|_| event.button == MouseButton::Left) else {
            return false;
        };
        self.accept_composition(window, cx);
        cx.emit(LabelWanted(callout));
        true
    }

    pub(super) fn ask_for_label(&mut self, cx: &mut Context<Self>) {
        let page = self.page_mut();
        let callout = edit::callout_around(page.document(), page.selection());
        if let Some(callout) = callout.map(|callout| callout.id) {
            page.show_caret();
            cx.emit(LabelWanted(callout));
            cx.notify();
        }
    }

    pub fn label_place(&self, callout: Id) -> Option<Bounds<Pixels>> {
        let layout = self.page().layout();
        let label = layout.box_label_area(callout);
        let area = label.or_else(|| layout.box_areas(callout).first().copied())?;
        Some(self.in_window(area))
    }

    pub fn name_box(
        &mut self,
        callout: Id,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(window, cx, |page| page.name_box(callout, label));
    }
}
