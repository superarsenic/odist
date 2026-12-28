use super::{Engine, run_named};
use crate::ex::{Address, ExCommand, OptionChange, OptionRequest, option_names, parse_ex};
use crate::keys::{BACKSPACE, ENTER, ESCAPE};
use crate::mode::Mode;
use crate::view::{Line, View};
use odist_core::Position;

const SAVE: &str = "document.checkpoint";
const QUIT: &str = "app.quit";
const CLOSE_SPLIT: &str = "view.split.close";
const LIST_OF_CHAPTERS: &str = "palette.navigate";

impl Engine {
    pub(super) fn feed_command_line(&mut self, view: &mut View<'_>, key: char) -> bool {
        match key {
            ESCAPE => self.leave_command_line(view),
            ENTER => {
                let line = std::mem::take(&mut self.command_line);
                self.leave_command_line(view);
                self.run_command_line(view, &line);
                self.clamp(view);
            }
            BACKSPACE => {
                if self.command_line.pop().is_none() {
                    self.leave_command_line(view);
                }
            }
            _ if key >= ' ' => self.command_line.push(key),
            _ => {}
        }
        true
    }

    fn leave_command_line(&mut self, view: &mut View<'_>) {
        self.command_line.clear();
        self.enter(Mode::Normal);
        let selection = view.host.selection();
        let shows_visual = !selection.is_empty() && self.shown_selection == Some(selection);
        if let Some(visual) = self.visual.filter(|_| shows_visual) {
            view.place_cursor(visual.caret);
        }
        self.clamp(view);
    }

    pub(super) fn run_command_line(&mut self, view: &mut View<'_>, line: &str) {
        match parse_ex(line) {
            Ok(command) => self.run_ex(view, command),
            Err(message) => {
                view.host.show_message(&message);
                self.fail();
            }
        }
    }

    pub(super) fn run_ex(&mut self, view: &mut View<'_>, command: ExCommand) {
        match command {
            ExCommand::Nothing => {}
            ExCommand::GoTo(address) => self.go_to_address(view, address),
            ExCommand::Substitute(range, substitution) => {
                self.substitute(view, range, &substitution);
            }
            ExCommand::Operate(range, operator, register) => {
                self.operate_on_range(view, range, operator, register);
            }
            ExCommand::Normal(range, keys, is_mapped) => {
                self.run_normal(view, range, &keys, is_mapped);
            }
            ExCommand::ForEach(global) => self.run_for_each(view, &global),
            ExCommand::ClearHighlight => view.host.clear_search_highlight(),
            ExCommand::Save => run(view, SAVE),
            ExCommand::Close => close(view),
            ExCommand::SaveAndClose => {
                run(view, SAVE);
                close(view);
            }
            ExCommand::Quit => run(view, QUIT),
            ExCommand::Run(command) => run(view, command),
            ExCommand::RunNamed(command) => run_named(view, &command),
            ExCommand::OpenChapter(name) => open_chapter(view, &name),
            ExCommand::ShowOptions => show_options(view),
            ExCommand::ChangeOptions(requests) => {
                for request in requests {
                    change_option(view, &request);
                }
            }
        }
    }

    fn go_to_address(&mut self, view: &mut View<'_>, address: Address) {
        let from = view.cursor();
        if let Some(line) = self.line_of(view, address, false) {
            self.leave_for_jump(view, from);
            let position = view.first_text_of(line);
            view.place_cursor(position);
        }
    }

    pub(super) fn line_of(
        &mut self,
        view: &mut View<'_>,
        address: Address,
        at_the_end: bool,
    ) -> Option<Line> {
        let last = view.page.last();
        let selected = |place: Position| {
            let place = Some(place).filter(|place| view.page.holds(place.node))?;
            let length = view.page.length(view.page.index_of(place.node));
            Some(Position::new(place.node, place.offset.0.min(length)))
        };
        let position = match address {
            Address::Paragraph(number) => {
                let block = number.saturating_sub(1).min(last);
                let offset = if at_the_end {
                    view.page.length(block)
                } else {
                    0
                };
                view.page.at(block, offset)
            }
            Address::CurrentLine => view.cursor(),
            Address::LastLine => view.page.at(last, view.page.length(last)),
            Address::SelectionStart => selected(self.places().last_selection()?.anchor)?,
            Address::SelectionEnd => selected(self.places().last_selection()?.caret)?,
        };
        Some(view.line_at(position))
    }
}

fn run(view: &mut View<'_>, command: &str) {
    view.host.run_command(command);
    view.reload();
}

fn close(view: &mut View<'_>) {
    let command = if view.host.is_split() {
        CLOSE_SPLIT
    } else {
        QUIT
    };
    run(view, command);
}

fn open_chapter(view: &mut View<'_>, name: &str) {
    if name.is_empty() {
        run(view, LIST_OF_CHAPTERS);
    } else if view.host.open_chapter(name) {
        view.reload();
    } else {
        let message = format!("No chapter named {name}");
        view.host.show_message(&message);
    }
}

fn show_options(view: &mut View<'_>) {
    let options: Vec<String> = option_names()
        .filter_map(|name| Some(written_option(name, view.host.option(name)?)))
        .collect();
    view.host.show_message(&options.join("  "));
}

fn change_option(view: &mut View<'_>, request: &OptionRequest) {
    let known = request
        .name
        .and_then(|name| Some((name, view.host.option(name)?)));
    let Some((name, current)) = known else {
        let message = format!("Unknown option: {}", request.written);
        view.host.show_message(&message);
        return;
    };
    match request.change {
        OptionChange::Show => view.host.show_message(&written_option(name, current)),
        OptionChange::Toggle => view.host.set_option(name, !current),
        OptionChange::Set(wanted) => view.host.set_option(name, wanted),
    }
}

fn written_option(name: &str, is_on: bool) -> String {
    if is_on {
        name.to_owned()
    } else {
        format!("no{name}")
    }
}
