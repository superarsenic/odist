use super::notice::Refusal;
use super::page::Page;
use odist_commands::Condition;
use odist_core::{Id, ListKind, Position, Selection, Transaction, edit};
use odist_interchange::typed_address;

const FIRST_NUMBER: u16 = 1;
const TYPED_AFTER_MARKER: &str = " ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListCommand {
    Toggle(ListKind),
    Tick,
    Level(i32),
    StartAt(Option<u16>),
}

const COMMANDS: [(&str, ListCommand); 11] = [
    ("number", ListCommand::Toggle(ListKind::Number)),
    ("bullet", ListCommand::Toggle(ListKind::Bullet)),
    ("task", ListCommand::Toggle(ListKind::Task)),
    ("continuation", ListCommand::Toggle(ListKind::Continuation)),
    ("check", ListCommand::Tick),
    ("indent", ListCommand::Level(1)),
    ("outdent", ListCommand::Level(-1)),
    ("tab", ListCommand::Level(1)),
    ("backTab", ListCommand::Level(-1)),
    ("restart", ListCommand::StartAt(Some(FIRST_NUMBER))),
    ("continue", ListCommand::StartAt(None)),
];

impl ListCommand {
    pub fn called(id: &str) -> Option<Self> {
        let name = id.strip_prefix("editor.list.")?;
        let mut commands = COMMANDS.iter();
        commands
            .find(|(known, _)| *known == name)
            .map(|(_, command)| *command)
    }
}

impl Page {
    pub(super) fn meets_in_list(&self, condition: Condition) -> bool {
        let (document, selection) = (self.document(), self.selection());
        match condition {
            Condition::OnTask => edit::is_list(document, selection, ListKind::Task),
            Condition::OnNumberedItem => edit::is_list(document, selection, ListKind::Number),
            Condition::CanIndentListItem => edit::can_change_list_level(document, selection, 1),
            Condition::CanOutdentListItem => edit::can_change_list_level(document, selection, -1),
            Condition::CanTypeInList => {
                let spans = document.selected_spans(selection);
                let mut nodes = spans.iter().filter_map(|span| document.node(span.node));
                nodes.any(|node| node.list().is_some())
            }
            _ => false,
        }
    }

    pub(super) fn run_in_list(&mut self, command: ListCommand) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let edit = match command {
            ListCommand::Toggle(kind) => edit::toggle_list(document, selection, kind),
            ListCommand::Tick => edit::toggle_checked(document, selection),
            ListCommand::Level(steps) => edit::change_list_level(document, selection, steps),
            ListCommand::StartAt(start) => edit::set_list_start(document, selection, start),
        };
        self.commit(edit)
    }

    pub fn is_on_in_list(&self, command: ListCommand) -> bool {
        match command {
            ListCommand::Toggle(kind) => edit::is_list(self.document(), self.selection(), kind),
            _ => false,
        }
    }

    pub(super) fn tick(&mut self, task: Id) -> Result<(), Refusal> {
        let selection = Some(self.selection());
        let edit = edit::toggle_checked(self.document(), Selection::at(Position::new(task, 0)));
        self.commit_in_place(Transaction {
            selection_before: selection,
            selection_after: selection,
            ..edit
        })
    }

    pub fn leave_signs(&mut self, leaves_signs: bool) {
        self.leaves_signs = leaves_signs;
    }

    pub const fn leaves_signs(&self) -> bool {
        self.leaves_signs
    }

    pub fn follow_typed(&mut self, text: &str) -> Result<(), Refusal> {
        if self.leaves_signs {
            Ok(())
        } else if text == TYPED_AFTER_MARKER {
            self.start_typed_format()
        } else if edit::may_end_typed_marks(text) {
            self.format_typed_marks()
        } else {
            Ok(())
        }
    }

    fn format_typed_marks(&mut self) -> Result<(), Refusal> {
        let marks = self.typing_marks();
        let edit = edit::format_typed_marks(self.document(), self.selection(), &typed_address);
        if edit.is_empty() {
            return Ok(());
        }
        self.commit(edit)?;
        self.go_on_with(marks);
        Ok(())
    }

    fn start_typed_format(&mut self) -> Result<(), Refusal> {
        let styles = self.shared_styles();
        let edit = edit::start_typed_format(self.document(), self.selection(), &|style| {
            styles.is_followed_by_body(style)
        });
        if edit.is_empty() {
            return Ok(());
        }
        self.commit(edit)
    }
}
