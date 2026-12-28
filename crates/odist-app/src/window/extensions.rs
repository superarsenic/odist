use super::extension_tab::WidgetUsed;
use super::main_window::MainWindow;
use super::running_extensions::{ExtensionCommand, ExtensionStopped};
use crate::files::{Problem, ProjectEvent, title};
use crate::keys::OwnCommand;
use gpui::{App, Context, Window};
use odist_commands::{Category, SettingsTab};
use odist_core::edit::extension_values;
use odist_script::{Effect, Facts, Place, Scope};

const PREFIX: &str = "extension.";
const START_AGAIN: &str = "To start it again, turn it off and on in Preferences under Extensions.";

fn id_of(command: &ExtensionCommand) -> String {
    format!("{PREFIX}{}.{}", command.extension, command.id)
}

impl MainWindow {
    pub(super) fn extension_commands(&self, cx: &App) -> Vec<OwnCommand> {
        let commands = self.extensions.read(cx).commands().into_iter();
        let own = commands.map(|command| OwnCommand {
            id: id_of(&command),
            title: command.title,
            category: Category::Extensions,
        });
        own.collect()
    }

    pub(super) fn extension_command(&self, id: &str, cx: &App) -> Option<ExtensionCommand> {
        if !id.starts_with(PREFIX) || self.is_start_shown(cx) {
            return None;
        }
        let mut commands = self.extensions.read(cx).commands().into_iter();
        commands.find(|command| id_of(command) == id)
    }

    fn facts_of(&self, extension: &str, cx: &App) -> Facts {
        let project = self.project().read(cx);
        let view = self.view(cx);
        let chapter = project.current().zip(view).map(|(chapter, view)| Place {
            title: crate::files::name_of(chapter.read(cx).path()),
            words: self.words.read(cx).words(),
            data: extension_values(view.read(cx).page().document(), extension),
        });
        Facts {
            chapter,
            project: Place {
                title: project.folder().map(title).unwrap_or_default(),
                words: project.words(),
                data: project.extension_values(extension),
            },
        }
    }

    fn shown_extension(&self) -> Option<u32> {
        match self.settings_tab() {
            SettingsTab::Extension(serial) => Some(serial),
            _ => None,
        }
    }

    pub(super) fn extensions_follow(&self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.project().read(cx).extension_code().clone();
        self.extensions
            .update(cx, |extensions, cx| extensions.follow(&wanted, cx));
        let ids = self.extensions.read(cx).ids();
        let facts = ids.iter().map(|id| self.facts_of(id, cx)).collect();
        let shown = self.shown_extension();
        self.extensions
            .update(cx, |extensions, cx| extensions.learn(facts, shown, cx));
        let is_wanted = self.extensions.read(cx).asks_for_project_words();
        self.project()
            .update(cx, |project, cx| project.want_words(is_wanted, cx));
        if let Some((panel, serial)) = self.settings.as_ref().zip(shown) {
            panel
                .extension
                .update(cx, |tab, cx| tab.follow(serial, window, cx));
        }
    }

    pub(super) fn extensions_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_own_styles(cx);
        self.settings_follow_text(window, cx);
        cx.notify();
    }

    pub(super) fn tell_stopped(&self, stopped: &ExtensionStopped, cx: &mut Context<Self>) {
        let title = format!("The extension “{}” was stopped", stopped.name);
        let text = format!("{}\n{START_AGAIN}", stopped.problem);
        let problem = Problem::plain(title, text);
        self.project()
            .update(cx, |_, cx| cx.emit(ProjectEvent::Problem(problem)));
    }

    pub(super) fn use_widget(
        &self,
        used: &WidgetUsed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u32> {
        let done = self.extensions.update(cx, |extensions, cx| {
            extensions.use_widget(used.serial, &used.widget, used.used, cx)
        });
        self.carry_out(done, window, cx)
    }

    pub(super) fn run_extension(
        &mut self,
        command: &ExtensionCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let done = self.extensions.update(cx, |extensions, cx| {
            extensions.run_command(&command.extension, &command.id, cx)
        });
        if let Some(tab) = self.carry_out(done, window, cx) {
            self.show_extension(tab, window, cx);
        }
    }

    fn carry_out(
        &self,
        done: Option<(String, Vec<Effect>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u32> {
        let (extension, effects) = done?;
        let mut of_chapter = Vec::new();
        let mut shown = None;
        for effect in effects {
            match effect {
                Effect::ShowTab => shown = self.extensions.read(cx).tab_of(&extension),
                Effect::Keep {
                    scope: Scope::Chapter,
                    key,
                    value,
                } => of_chapter.push((key, value)),
                Effect::Keep {
                    scope: Scope::Project,
                    key,
                    value,
                } => self.project().update(cx, |project, cx| {
                    project.set_extension_value(&extension, &key, value, cx);
                }),
            }
        }
        if let Some(view) = self.view(cx).filter(|_| !of_chapter.is_empty()) {
            view.update(cx, |view, cx| {
                view.format(window, cx, |page| {
                    page.set_extension_values(&extension, &of_chapter)
                });
            });
        }
        self.extensions_follow(window, cx);
        shown
    }
}
