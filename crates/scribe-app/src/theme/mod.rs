mod palettes;

use gpui::{App, Global, Hsla, Pixels, WindowAppearance, px, rgb};
use gpui_component::theme::{Theme as WidgetTheme, ThemeMode};

pub use palettes::PALETTES;
use scribe_workspace::{ComputerSettings, LightOrDark};

pub const RADIUS: Pixels = px(7.0);
pub const FONT_SIZE: Pixels = px(13.0);
const WIDGET_TEXT_SHARE: f32 = 0.875;
pub const SMALL_FONT_SIZE: Pixels = px(12.0);
pub const FIELD_HEIGHT: Pixels = px(28.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shades {
    pub background: u32,
    pub surface: u32,
    pub control: u32,
    pub popup: u32,
    pub border: u32,
    pub text: u32,
    pub editor_text: u32,
    pub muted: u32,
    pub hover: u32,
    pub pressed: u32,
    pub accent: u32,
    pub desk: u32,
    pub paper: u32,
    pub accent_text: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub id: &'static str,
    pub label: &'static str,
    pub light: Shades,
    pub dark: Shades,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub is_dark: bool,
    pub background: Hsla,
    pub surface: Hsla,
    pub control: Hsla,
    pub popup: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub accent_soft: Hsla,
    pub selection: Hsla,
    pub desk: Hsla,
    pub paper: Hsla,
    pub editor_text: Hsla,
}

impl Global for Theme {}

fn is_system_dark(cx: &App) -> bool {
    matches!(
        cx.window_appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl Theme {
    pub fn new(palette: &Palette, is_dark: bool) -> Self {
        let shades = if is_dark { palette.dark } else { palette.light };
        let color = |shade| Hsla::from(rgb(shade));
        let accent = color(shades.accent);
        Self {
            is_dark,
            background: color(shades.background),
            surface: color(shades.surface),
            control: color(shades.control),
            popup: color(shades.popup),
            border: color(shades.border),
            text: color(shades.text),
            muted: color(shades.muted),
            hover: color(shades.hover),
            pressed: color(shades.pressed),
            accent,
            accent_text: color(shades.accent_text),
            accent_soft: accent.opacity(if is_dark { 0.16 } else { 0.12 }),
            selection: accent.opacity(if is_dark { 0.30 } else { 0.24 }),
            desk: color(shades.desk),
            paper: color(shades.paper),
            editor_text: color(shades.editor_text),
        }
    }

    pub fn chosen(settings: Option<&ComputerSettings>, cx: &App) -> Self {
        let palette = settings.and_then(ComputerSettings::palette);
        let palette = PALETTES
            .iter()
            .find(|known| Some(known.id) == palette.as_deref())
            .unwrap_or(&PALETTES[0]);
        let choice = settings.map(ComputerSettings::light_or_dark);
        Self::new(
            palette,
            match choice.unwrap_or_default() {
                LightOrDark::Dark => true,
                LightOrDark::Light => false,
                LightOrDark::System => is_system_dark(cx),
            },
        )
    }

    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>()
            .copied()
            .unwrap_or_else(|| Self::new(&PALETTES[0], true))
    }

    pub fn apply(self, cx: &mut App) {
        cx.set_global(self);
        let mode = if self.is_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        WidgetTheme::change(mode, None, cx);
        WidgetTheme::update(cx, |widgets| self.dress(widgets));
        cx.refresh_windows();
    }

    fn dress(&self, widgets: &mut WidgetTheme) {
        widgets.font_size = FONT_SIZE / WIDGET_TEXT_SHARE;
        widgets.radius = RADIUS;
        widgets.focus_ring = false;
        let colors = &mut widgets.colors;
        colors.background = self.background;
        colors.title_bar = self.surface;
        colors.title_bar_border = self.border;
        colors.foreground = self.text;
        colors.border = self.border;
        colors.input = self.border;
        colors.ring = self.accent;
        colors.caret = self.text;
        colors.selection = self.selection;
        colors.muted = self.surface;
        colors.muted_foreground = self.muted;
        colors.accent = self.hover;
        colors.accent_foreground = self.text;
        colors.popover = self.popup;
        colors.popover_foreground = self.text;
        colors.list = self.popup;
        colors.list_hover = self.hover;
        colors.list_active = self.hover;
        colors.list_active_border = self.accent;
        colors.primary = self.accent;
        colors.primary_foreground = self.accent_text;
        colors.secondary = self.control;
        colors.secondary_hover = self.hover;
        colors.secondary_active = self.pressed;
        colors.secondary_foreground = self.text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn widgets_wear_the_chosen_palette(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            for palette in &PALETTES {
                for is_dark in [true, false] {
                    let theme = Theme::new(palette, is_dark);
                    theme.apply(cx);
                    let widgets = WidgetTheme::global(cx);
                    assert_eq!(Theme::of(cx), theme);
                    assert_eq!(widgets.mode.is_dark(), is_dark, "{}", palette.id);
                    assert_eq!(widgets.colors.ring, theme.accent, "{}", palette.id);
                    assert_eq!(widgets.tokens.popover.color, theme.popup, "{}", palette.id);
                }
            }
        });
    }
}
