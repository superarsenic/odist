use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick, PickSearch};
use gpui::{Context, Window};
use odist_core::edit::{language_of_text, set_chapter_language, set_text_language};
use odist_workspace::{NO_LANGUAGE, known_languages};

const NOT_CHECKED: &str = "No language, not checked";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanguageOf {
    Project,
    Chapter,
    Text,
}

impl LanguageOf {
    const fn title(self) -> &'static str {
        match self {
            Self::Project => "Language of the project",
            Self::Chapter => "Language of the chapter",
            Self::Text => "Language of the text",
        }
    }

    const fn of_the_rest(self) -> Option<&'static str> {
        match self {
            Self::Project => None,
            Self::Chapter => Some("Same as the project"),
            Self::Text => Some("Same as the chapter"),
        }
    }
}

impl MainWindow {
    fn language_of(&self, of: LanguageOf, cx: &Context<Self>) -> Option<String> {
        if of == LanguageOf::Project {
            return Some(self.project().read(cx).language(cx));
        }
        let view = self.view(cx)?;
        let page = view.read(cx).page();
        let document = page.document();
        match of {
            LanguageOf::Text => {
                let language = language_of_text(document, page.selection());
                language.map(|language| language.to_string())
            }
            _ => document.language().map(ToOwned::to_owned),
        }
    }

    pub(super) fn offer_languages(
        &mut self,
        of: LanguageOf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.language_of(of, cx);
        let mut entries = Vec::new();
        if let Some(name) = of.of_the_rest() {
            let choice = Choice::Language(of, None);
            entries.push(Entry::option(name.to_owned(), choice, current.is_none()));
            let choice = Choice::Language(of, Some(NO_LANGUAGE.to_owned()));
            let is_current = current.as_deref() == Some(NO_LANGUAGE);
            entries.push(Entry::option(NOT_CHECKED.to_owned(), choice, is_current));
        }
        entries.extend(known_languages().into_iter().map(|known| {
            let is_current = current.as_ref() == Some(&known.tag);
            Entry::option(
                known.name,
                Choice::Language(of, Some(known.tag)),
                is_current,
            )
        }));
        let pick = Pick {
            search: PickSearch::WordsInAnyOrder,
            title: of.title().into(),
            nothing_found: "No languages match",
            entries,
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }

    pub(super) fn choose_language(
        &mut self,
        of: LanguageOf,
        tag: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if of == LanguageOf::Project {
            if let Some(tag) = tag {
                self.project()
                    .clone()
                    .update(cx, |project, cx| project.choose_language(tag, cx));
            }
            return;
        }
        let Some(view) = self.view(cx) else {
            return;
        };
        view.update(cx, |view, cx| {
            let page = view.page();
            let (document, selection) = (page.document(), page.selection());
            let edit = match of {
                LanguageOf::Text => set_text_language(document, selection, tag),
                _ => set_chapter_language(document, selection, tag),
            };
            view.commit(edit, window, cx);
        });
    }
}
