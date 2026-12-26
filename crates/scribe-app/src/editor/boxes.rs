use super::notice::Refusal;
use super::page::Page;
use scribe_commands::Condition;
use scribe_core::edit::{self, Side};
use scribe_core::style::BoxStyleRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxCommand {
    Toggle(BoxStyleRef),
    Remove,
    AddParagraph(Side),
}

const COMMANDS: [(&str, BoxCommand); 3] = [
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
            BoxCommand::Toggle(style) => edit::toggle_callout(document, selection, style),
            BoxCommand::Remove => edit::remove_callout(document, selection),
            BoxCommand::AddParagraph(side) => {
                edit::insert_beside_callout(document, selection, side)
            }
        };
        self.commit(edit)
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
