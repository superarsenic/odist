use gpui::{App, Global};
use std::rc::Rc;

const USUAL_LANGUAGE: &str = "en";
const NO_LANGUAGE: [&str; 2] = ["C", "POSIX"];

pub trait Language {
    fn preferred(&self) -> Option<String>;
}

pub struct LanguageOfSystem;

struct CurrentLanguage(Rc<dyn Language>);

impl Global for CurrentLanguage {}

pub fn use_language(language: impl Language + 'static, cx: &mut App) {
    cx.set_global(CurrentLanguage(Rc::new(language)));
}

pub fn language(cx: &App) -> Rc<dyn Language> {
    cx.try_global::<CurrentLanguage>().map_or_else(
        || Rc::new(LanguageOfSystem) as _,
        |current| Rc::clone(&current.0),
    )
}

pub fn system_language(cx: &App) -> String {
    let preferred = language(cx).preferred();
    let named = preferred.filter(|tag| !tag.is_empty() && !NO_LANGUAGE.contains(&tag.as_str()));
    named.unwrap_or_else(|| USUAL_LANGUAGE.to_owned())
}

impl Language for LanguageOfSystem {
    fn preferred(&self) -> Option<String> {
        sys_locale::get_locale()
    }
}
