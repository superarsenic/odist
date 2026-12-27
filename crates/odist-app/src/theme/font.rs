use gpui::{App, Global, SharedString};
use odist_workspace::ComputerSettings;

pub const SYSTEM_FONT: &str = ".SystemUIFont";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterfaceFont(pub SharedString);

impl Global for InterfaceFont {}

impl InterfaceFont {
    pub fn chosen(settings: Option<&ComputerSettings>) -> Self {
        let family = settings.and_then(ComputerSettings::interface_font);
        Self(family.map_or(SYSTEM_FONT.into(), SharedString::from))
    }

    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>()
            .cloned()
            .unwrap_or_else(|| Self::chosen(None))
    }
}
