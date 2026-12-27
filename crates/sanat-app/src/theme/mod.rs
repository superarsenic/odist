mod palettes;
pub mod scroll_bar;

use gpui::{App, Global, Hsla, Pixels, WindowAppearance, px, rgb};
use gpui_component::theme::{Theme as WidgetTheme, ThemeMode};

pub use palettes::PALETTES;
use sanat_workspace::{ComputerSettings, LightOrDark, Switch};

pub const RADIUS: Pixels = px(7.0);
pub const FONT_SIZE: Pixels = px(13.0);
const WIDGET_TEXT_SHARE: f32 = 0.875;
pub const SMALL_FONT_SIZE: Pixels = px(12.0);
pub const FIELD_HEIGHT: Pixels = px(28.0);
const FAILED_ON_LIGHT: u32 = 0x00a5_1d17;
const FAILED_ON_DARK: u32 = 0x00ff_9a92;
pub const SAVED: u32 = 0x003f_b950;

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
    pub failed: Hsla,
    pages: PageColors,
    pageless: PageColors,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageColors {
    pub paper: Hsla,
    pub text: Hsla,
    pub accent: Hsla,
    pub selection: Hsla,
}

impl PageColors {
    fn new(shades: Shades, is_dark: bool) -> Self {
        let accent = Hsla::from(rgb(shades.accent));
        Self {
            paper: rgb(shades.paper).into(),
            text: rgb(shades.editor_text).into(),
            accent,
            selection: selection(accent, is_dark),
        }
    }
}

fn selection(accent: Hsla, is_dark: bool) -> Hsla {
    accent.opacity(if is_dark { 0.30 } else { 0.24 })
}

impl Palette {
    pub fn chosen(settings: Option<&ComputerSettings>) -> &'static Self {
        let id = settings.and_then(ComputerSettings::palette);
        let mut known = PALETTES.iter();
        known
            .find(|palette| Some(palette.id) == id.as_deref())
            .unwrap_or(&PALETTES[0])
    }
}

impl Global for Theme {}

fn is_system_dark(cx: &App) -> bool {
    matches!(
        cx.window_appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl Theme {
    pub fn new(palette: &Palette, is_dark: bool, has_white_pages: bool) -> Self {
        let shades = if is_dark { palette.dark } else { palette.light };
        let color = |shade| Hsla::from(rgb(shade));
        let accent = color(shades.accent);
        let pageless = PageColors::new(shades, is_dark);
        let pages = if is_dark && has_white_pages {
            PageColors::new(PALETTES[0].light, false)
        } else {
            pageless
        };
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
            selection: selection(accent, is_dark),
            desk: color(shades.desk),
            failed: color(if is_dark {
                FAILED_ON_DARK
            } else {
                FAILED_ON_LIGHT
            }),
            pages,
            pageless,
        }
    }

    pub const fn detail(&self, is_selected: bool) -> Hsla {
        if is_selected { self.text } else { self.muted }
    }

    pub const fn page_colors(&self, has_pages: bool) -> PageColors {
        if has_pages { self.pages } else { self.pageless }
    }

    pub fn chosen(settings: Option<&ComputerSettings>, cx: &App) -> Self {
        let palette = Palette::chosen(settings);
        let choice = settings.map(ComputerSettings::light_or_dark);
        Self::new(
            palette,
            match choice.unwrap_or_default() {
                LightOrDark::Dark => true,
                LightOrDark::Light => false,
                LightOrDark::System => is_system_dark(cx),
            },
            settings.is_some_and(|settings| settings.is_on(Switch::WhitePages)),
        )
    }

    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>()
            .copied()
            .unwrap_or_else(|| Self::new(&PALETTES[0], true, false))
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
        gpui_base::Theme::global_mut(cx).scrollbar = self.scroll_bars();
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
    use gpui_component::scroll::ScrollbarMode;

    #[gpui::test]
    fn widgets_wear_the_chosen_palette(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            for palette in &PALETTES {
                for is_dark in [true, false] {
                    let theme = Theme::new(palette, is_dark, false);
                    theme.apply(cx);
                    let widgets = WidgetTheme::global(cx);
                    assert_eq!(Theme::of(cx), theme);
                    assert_eq!(widgets.mode.is_dark(), is_dark, "{}", palette.id);
                    assert_eq!(widgets.colors.ring, theme.accent, "{}", palette.id);
                    assert_eq!(widgets.tokens.popover.color, theme.popup, "{}", palette.id);
                    let bars = gpui_base::Theme::global(cx).scrollbar;
                    assert_eq!(bars.mode(), ScrollbarMode::Always, "{}", palette.id);
                }
            }
        });
    }

    fn luminance(color: Hsla) -> f32 {
        let color = gpui::Rgba::from(color);
        let linear = |channel: f32| {
            if channel <= 0.040_45 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    fn contrast(one: Hsla, other: Hsla) -> f32 {
        let (one, other) = (luminance(one), luminance(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    #[test]
    fn every_palette_is_readable_in_light_and_dark() {
        const FOR_TEXT: f32 = 4.5;
        const FOR_PAGES: f32 = 7.0;
        const FOR_ICONS: f32 = 3.0;
        for palette in &PALETTES {
            for (is_dark, has_white_pages) in [(true, false), (true, true), (false, false)] {
                let theme = Theme::new(palette, is_dark, has_white_pages);
                let surfaces = [
                    theme.background,
                    theme.surface,
                    theme.control,
                    theme.popup,
                    theme.hover,
                ];
                for surface in surfaces {
                    for ink in [theme.text, theme.muted, theme.accent] {
                        let reached = contrast(ink, surface);
                        assert!(reached >= FOR_TEXT, "{} {is_dark} {reached}", palette.id);
                    }
                }
                for surface in [theme.surface, theme.popup] {
                    assert!(contrast(theme.failed, surface) >= FOR_TEXT);
                    let selected = surface.blend(theme.accent_soft);
                    assert!(contrast(theme.detail(true), selected) >= FOR_TEXT);
                    assert!(contrast(theme.accent, selected) >= FOR_ICONS);
                }
                assert!(contrast(theme.accent_text, theme.accent) >= FOR_TEXT);
                for has_pages in [true, false] {
                    let page = theme.page_colors(has_pages);
                    assert!(
                        contrast(page.text, page.paper) >= FOR_PAGES,
                        "{}",
                        palette.id
                    );
                }
            }
        }
    }

    #[test]
    fn white_pages_change_only_the_pages_of_the_dark_theme() {
        for palette in &PALETTES {
            let dark = Theme::new(palette, true, false);
            let white = Theme::new(palette, true, true);
            assert_eq!(white.page_colors(true).paper, gpui::white());
            assert_eq!(white.page_colors(false), dark.page_colors(false));
            assert_eq!((white.desk, white.text), (dark.desk, dark.text));
            let light = Theme::new(palette, false, false);
            assert_eq!(Theme::new(palette, false, true), light);
        }
    }
}
