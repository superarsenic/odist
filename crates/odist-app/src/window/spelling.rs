use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick, PickSearch};
use crate::editor::{EditorView, Spelling, UnknownWord};
use crate::keys::CommandHost;
use gpui::{App, Context, Entity, Window};
use odist_commands::Command;
use odist_spell::{OwnWords, Wanted};
use odist_workspace::Switch;
use std::sync::Arc;

const ADD_TO: [&str; 2] = [
    "editor.spelling.addToProject",
    "editor.spelling.addToPersonal",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordList {
    Personal,
    Project,
}

impl MainWindow {
    pub(super) fn wear_spelling(&self, cx: &mut Context<Self>) {
        let project = self.project().read(cx);
        let settings = project.settings();
        let settings = settings.filter(|settings| settings.is_on(Switch::Spelling));
        let wanted = settings.map(|settings| {
            let mut own_words = settings.own_words();
            for word in project.own_words().iter() {
                own_words.add(word);
            }
            Wanted {
                language: project.language(cx).into(),
                own_words: Arc::new(own_words),
            }
        });
        Spelling(wanted).apply(cx);
    }

    fn view_of_words(&self, cx: &App) -> Option<Entity<EditorView>> {
        let is_on = Spelling::of(cx).0.is_some() && !self.is_start_shown(cx);
        self.view(cx).filter(|_| is_on)
    }

    pub(super) fn checks_spelling(&self, cx: &App) -> bool {
        self.view_of_words(cx).is_some()
    }

    pub(super) fn unknown_word(&self, cx: &App) -> Option<UnknownWord> {
        self.view_of_words(cx)?.read(cx).unknown_word_at_caret()
    }

    pub(super) fn offer_corrections(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view_of_words(cx) else {
            return;
        };
        let Some(word) = view.update(cx, |view, cx| view.go_to_unknown_word(window, cx)) else {
            self.tell("No unknown words were found in this chapter.", cx);
            return;
        };
        let corrections = view.read(cx).corrections(&word, cx).into_iter();
        let corrections =
            corrections.map(|text| Entry::new(text.clone(), Choice::Correction(text)));
        let additions = ADD_TO.iter().filter_map(|id| Command::find(id));
        let additions = additions.filter(|command| self.can_run(command, cx));
        let additions =
            additions.map(|command| Entry::new(command.title.to_owned(), Choice::Command(command)));
        let pick = Pick {
            search: PickSearch::Letters,
            title: format!("Spelling suggestions for “{}”", word.text).into(),
            nothing_found: "No suggestions match",
            entries: corrections.chain(additions).collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }

    pub(super) fn correct_word(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.view_of_words(cx) {
            view.update(cx, |view, cx| view.correct_word(text, window, cx));
        }
    }

    pub(super) fn change_words(
        &mut self,
        list: WordList,
        change: impl FnOnce(&mut OwnWords) -> bool,
        cx: &mut Context<Self>,
    ) {
        match list {
            WordList::Project => self
                .project()
                .clone()
                .update(cx, |project, cx| project.change_words(change, cx)),
            WordList::Personal => {
                if let Some(settings) = self.project().read(cx).settings() {
                    let mut words = settings.own_words();
                    if change(&mut words) {
                        settings.set_own_words(&words);
                    }
                }
            }
        }
        self.wear_spelling(cx);
    }

    pub(super) fn add_word(&mut self, list: WordList, cx: &mut Context<Self>) {
        if let Some(word) = self.unknown_word(cx) {
            self.change_words(list, |words| words.add(&word.text), cx);
        }
    }

    pub(super) fn offer_added_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project().read(cx);
        let personal = project.settings().map(|settings| settings.own_words());
        let entries = |words: &OwnWords, list, detail: &str| -> Vec<Entry> {
            let words = words.iter().map(|word| Entry {
                detail: detail.to_owned(),
                ..Entry::new(word.to_owned(), Choice::RemoveWord(list, word.to_owned()))
            });
            words.collect()
        };
        let mut all = entries(
            project.own_words(),
            WordList::Project,
            "remove from project dictionary",
        );
        all.extend(entries(
            &personal.unwrap_or_default(),
            WordList::Personal,
            "remove from your dictionary",
        ));
        all.sort_by_key(|entry| entry.title.to_lowercase());
        let pick = Pick {
            search: PickSearch::Letters,
            title: "Added words".into(),
            nothing_found: "No added words",
            entries: all,
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }
}
