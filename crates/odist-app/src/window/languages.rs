use super::main_window::MainWindow;
use super::palette_entries::{Choice, Entry, Offered, Pick, PickSearch};
use gpui::{Context, Window};
use odist_workspace::known_languages;

impl MainWindow {
    pub(super) fn offer_languages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.project().read(cx).language(cx);
        let languages = known_languages().into_iter().map(|known| {
            let is_current = known.tag == current;
            Entry::option(known.name, Choice::Language(known.tag), is_current)
        });
        let pick = Pick {
            search: PickSearch::WordsInAnyOrder,
            title: "Language of the project".into(),
            nothing_found: "No languages match",
            entries: languages.collect(),
        };
        self.open_palette(Offered::picking(pick), "", window, cx);
    }
}
