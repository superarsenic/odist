mod accents;
mod contrast;
mod font;
mod palettes;
pub mod scroll_bar;
mod size;

pub use contrast::visible_on;
pub use font::{InterfaceFont, SYSTEM_FONT};
use gpui::{
    App, Background, Global, Hsla, Pixels, WindowAppearance, linear_color_stop, linear_gradient,
    rgb, transparent_black,
};
use gpui_component::theme::{Theme as WidgetTheme, ThemeMode};
pub use size::{
    WindowScales, fitting, in_units, on_screen, px, row_height, scale, set_compact, set_scale,
    space,
};

use crate::platform::backdrops;
pub use accents::{ACCENT_OF_SCHEME, ACCENTS, Accent, OWN_ACCENT, author_color};
use contrast::{easily_readable, readable_in};
use odist_workspace::{
    ComputerSettings, InterfaceStyle, LightOrDark, Switch, Transparency, WindowBackground,
};
pub use palettes::PALETTES;

pub fn font_size() -> Pixels {
    px(13.0)
}

const WIDGET_TEXT_SHARE: f32 = 0.875;
pub fn small_font_size() -> Pixels {
    px(12.0)
}

pub fn field_height() -> Pixels {
    px(row_height(28.0))
}

const FAILED_ON_LIGHT: u32 = 0x00a5_1d17;
const FAILED_ON_DARK: u32 = 0x00ff_9a92;
const TINTED: f32 = 0.5;
const SHEEN: f32 = 0.035;
const SHEEN_ANGLE: f32 = 180.0;
const STRONG_BORDER: f32 = 0.35;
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
    pub is_high_contrast: bool,
    pub light: Shades,
    pub dark: Shades,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub is_dark: bool,
    has_sheen: bool,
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
    pub bar: Hsla,
    pub radius: Pixels,
    pub small_radius: Pixels,
    pub popup_radius: Pixels,
    pub window: WindowBackground,
    pages: PageColors,
    pageless: PageColors,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageColors {
    pub paper: Hsla,
    pub text: Hsla,
    pub accent: Hsla,
    pub selection: Hsla,
    pub failed: Hsla,
}

impl PageColors {
    fn new(shades: Shades, is_dark: bool) -> Self {
        let accent = Hsla::from(rgb(shades.accent));
        let paper = Hsla::from(rgb(shades.paper));
        let failed = if is_dark {
            FAILED_ON_DARK
        } else {
            FAILED_ON_LIGHT
        };
        Self {
            paper,
            text: rgb(shades.editor_text).into(),
            accent,
            selection: selection(accent, is_dark),
            failed: visible_on(failed, paper),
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

impl Accent {
    pub fn chosen(settings: Option<&ComputerSettings>) -> Option<Self> {
        let settings = settings?;
        let id = settings.accent()?;
        if id == OWN_ACCENT {
            return settings.own_accent().map(Self::own);
        }
        ACCENTS.iter().find(|accent| accent.id == id).copied()
    }
}

impl Shades {
    fn with_accent(mut self, accent: &Accent, is_dark: bool) -> Self {
        (self.accent, self.accent_text) = if is_dark {
            (accent.on_dark, PALETTES[0].dark.accent_text)
        } else {
            (accent.on_light, PALETTES[0].light.accent_text)
        };
        self
    }
}

fn mixed(one: Hsla, other: Hsla, share: f32) -> Hsla {
    one.blend(other.opacity(share))
}

#[derive(Clone, Copy)]
struct Glass {
    opacity: f32,
    text: f32,
    muted: f32,
    accent: f32,
}

impl Glass {
    const fn of(transparency: Transparency) -> Self {
        let (opacity, text, muted, accent) = match transparency {
            Transparency::Low => (0.85, 0.0, 0.6, 0.4),
            Transparency::Medium => (0.7, 1.0, 0.8, 0.6),
            Transparency::High => (0.5, 1.0, 0.8, 0.6),
            Transparency::Highest => (0.3, 1.0, 0.8, 0.6),
        };
        Self {
            opacity,
            text,
            muted,
            accent,
        }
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
        Self::accented(palette, None, is_dark, has_white_pages)
    }

    pub fn accented(
        palette: &Palette,
        chosen: Option<&Accent>,
        is_dark: bool,
        has_white_pages: bool,
    ) -> Self {
        let with_accent = |shades: Shades, is_dark| match chosen {
            Some(accent) => shades.with_accent(accent, is_dark),
            None => shades,
        };
        let shades = if is_dark { palette.dark } else { palette.light };
        let mut shades = with_accent(shades, is_dark);
        shades.accent = if palette.is_high_contrast {
            easily_readable(shades.accent, is_dark, &shades)
        } else {
            readable_in(shades.accent, is_dark, &shades)
        };
        let color = |shade| Hsla::from(rgb(shade));
        let accent = color(shades.accent);
        let pageless = PageColors::new(shades, is_dark);
        let pages = if is_dark && has_white_pages {
            PageColors::new(with_accent(PALETTES[0].light, false), false)
        } else {
            pageless
        };
        Self {
            is_dark,
            has_sheen: false,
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
            bar: color(shades.surface),
            radius: px(7.0),
            small_radius: px(4.0),
            popup_radius: px(9.0),
            window: WindowBackground::Solid,
            pages,
            pageless,
        }
    }

    #[must_use]
    pub fn in_style(mut self, style: InterfaceStyle) -> Self {
        (self.small_radius, self.radius, self.popup_radius) = match style {
            InterfaceStyle::Standard => return self,
            InterfaceStyle::Blocky => (px(0.0), px(0.0), px(0.0)),
            InterfaceStyle::Round => (px(6.0), px(14.0), px(18.0)),
        };
        self
    }

    #[must_use]
    pub fn with_strong_borders(mut self, are_strong: bool) -> Self {
        if are_strong {
            self.border = mixed(self.border, self.muted, STRONG_BORDER);
        }
        self
    }

    #[must_use]
    pub fn over(
        mut self,
        window: WindowBackground,
        transparency: Transparency,
        is_like_system: bool,
    ) -> Self {
        let usual = Glass::of(Transparency::Low);
        let glass = match window {
            WindowBackground::Solid => return self,
            WindowBackground::Tinted if is_like_system => Glass {
                opacity: TINTED,
                ..usual
            },
            WindowBackground::Tinted => usual,
            WindowBackground::Translucent => Glass::of(transparency),
        };
        let strongest = if self.is_dark {
            gpui::white()
        } else {
            gpui::black()
        };
        self.window = window;
        self.bar = self.surface.opacity(glass.opacity);
        self.text = mixed(self.text, strongest, glass.text);
        self.muted = mixed(self.muted, self.text, glass.muted);
        self.accent = mixed(self.accent, self.text, glass.accent);
        self
    }

    #[must_use]
    pub const fn metallic(mut self, has_sheen: bool) -> Self {
        self.has_sheen = has_sheen;
        self
    }

    fn sheen(&self) -> Option<[Hsla; 2]> {
        let is_shown = self.has_sheen && !self.is_see_through();
        let shifted = |by: f32| Hsla {
            l: (self.surface.l + by).clamp(0.0, 1.0),
            ..self.surface
        };
        is_shown.then(|| [shifted(SHEEN), shifted(-SHEEN)])
    }

    pub fn bar_fill(&self) -> Background {
        self.sheen().map_or_else(
            || self.bar.into(),
            |[bright, dim]| {
                let stop = linear_color_stop;
                linear_gradient(SHEEN_ANGLE, stop(bright, 0.0), stop(dim, 1.0))
            },
        )
    }

    pub fn is_see_through(&self) -> bool {
        self.window != WindowBackground::Solid
    }

    pub fn behind_bars(&self) -> Hsla {
        if self.is_see_through() {
            transparent_black()
        } else {
            self.background
        }
    }

    pub const fn detail(&self, is_selected: bool) -> Hsla {
        if is_selected { self.text } else { self.muted }
    }

    pub const fn ruler_fill(&self) -> Hsla {
        self.pageless.paper
    }

    pub const fn page_colors(&self, has_pages: bool) -> PageColors {
        if has_pages { self.pages } else { self.pageless }
    }

    pub fn chosen(settings: Option<&ComputerSettings>, cx: &App) -> Self {
        let palette = Palette::chosen(settings);
        let choice = settings.map(ComputerSettings::light_or_dark);
        let is_dark = match choice.unwrap_or_default() {
            LightOrDark::Dark => true,
            LightOrDark::Light => false,
            LightOrDark::System => is_system_dark(cx),
        };
        let is_on = |switch| settings.is_some_and(|settings| settings.is_on(switch));
        let has_white_pages = is_on(Switch::WhitePages);
        let style = settings.map(ComputerSettings::interface_style);
        let window = settings.map(ComputerSettings::window_background);
        let transparency = settings.map(ComputerSettings::transparency);
        let window =
            window.filter(|window| !palette.is_high_contrast && backdrops(cx).offers(*window, cx));
        Self::accented(
            palette,
            Accent::chosen(settings).as_ref(),
            is_dark,
            has_white_pages,
        )
        .in_style(style.unwrap_or_default())
        .with_strong_borders(is_on(Switch::StrongBorders))
        .over(
            window.unwrap_or_default(),
            transparency.unwrap_or_default(),
            is_dark == is_system_dark(cx),
        )
        .metallic(!palette.is_high_contrast && is_on(Switch::MetallicColors))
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
        let InterfaceFont(family) = InterfaceFont::of(cx);
        WidgetTheme::update(cx, |widgets| {
            widgets.font_family = family;
            self.dress(widgets);
        });
        gpui_base::Theme::global_mut(cx).scrollbar = self.scroll_bars();
        cx.refresh_windows();
    }

    fn dress(&self, widgets: &mut WidgetTheme) {
        widgets.font_size = font_size() / WIDGET_TEXT_SHARE;
        widgets.radius = self.radius;
        widgets.radius_lg = self.popup_radius;
        widgets.focus_ring = false;
        let colors = &mut widgets.colors;
        colors.background = self.behind_bars();
        colors.title_bar = self.bar;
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
    use super::contrast::{contrast_of, luminance};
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

    fn contrast(one: Hsla, other: Hsla) -> f32 {
        contrast_of(luminance(one), luminance(other))
    }

    fn accents() -> impl Iterator<Item = Accent> {
        let steps = [0, 0x33, 0x66, 0x99, 0xcc, 0xff];
        let own = steps.into_iter().flat_map(move |red| {
            steps.into_iter().flat_map(move |green| {
                steps.map(move |blue| Accent::own(red << 16 | green << 8 | blue))
            })
        });
        ACCENTS.into_iter().chain(own)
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
                for ink in [theme.text, theme.muted, theme.accent] {
                    let reached = contrast(ink, theme.ruler_fill());
                    assert!(reached >= FOR_TEXT, "{} {is_dark} {reached}", palette.id);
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
    fn chosen_accents_are_readable_on_every_palette() {
        for palette in &PALETTES {
            for accent in accents() {
                for is_dark in [true, false] {
                    let theme = Theme::accented(palette, Some(&accent), is_dark, false);
                    let (id, label) = (palette.id, accent.label);
                    for surface in [
                        theme.background,
                        theme.surface,
                        theme.control,
                        theme.popup,
                        theme.hover,
                    ] {
                        let reached = contrast(theme.accent, surface);
                        assert!(reached >= 4.5, "{label} on {id} {is_dark} {reached}");
                    }
                    assert!(contrast(theme.accent_text, theme.accent) >= 4.5, "{label}");
                }
            }
        }
    }

    #[test]
    fn the_colours_of_authors_stand_out_on_every_page() {
        for palette in &PALETTES {
            for is_dark in [true, false] {
                let theme = Theme::accented(palette, None, is_dark, false);
                for has_pages in [true, false] {
                    let paper = theme.page_colors(has_pages).paper;
                    for author in 0..ACCENTS.len() {
                        let shown = contrast(author_color(author, paper), paper);
                        assert!(shown >= 3.0, "{} {is_dark} {author}: {shown}", palette.id);
                    }
                }
            }
        }
    }

    #[test]
    fn contrast_schemes_are_easy_to_read_and_have_clear_edges() {
        const FOR_TEXT: f32 = 7.0;
        const FOR_EDGES: f32 = 3.0;
        for palette in PALETTES.iter().filter(|palette| palette.is_high_contrast) {
            for accent in accents().map(Some).chain([None]) {
                for is_dark in [true, false] {
                    let theme = Theme::accented(palette, accent.as_ref(), is_dark, false);
                    let place = (palette.id, accent.map(|accent| accent.id), is_dark);
                    let page = theme.page_colors(true);
                    for surface in [
                        theme.background,
                        theme.surface,
                        theme.control,
                        theme.popup,
                        page.paper,
                    ] {
                        for ink in [theme.text, theme.muted, theme.accent, page.text] {
                            assert!(contrast(ink, surface) >= FOR_TEXT, "{place:?}");
                        }
                        assert!(contrast(theme.border, surface) >= FOR_EDGES, "{place:?}");
                    }
                    for ink in [theme.text, theme.muted, theme.accent] {
                        assert!(contrast(ink, theme.hover) >= FOR_TEXT, "{place:?}");
                    }
                    assert!(contrast(theme.accent_text, theme.accent) >= FOR_TEXT);
                    assert!(contrast(theme.desk, page.paper) >= FOR_EDGES, "{place:?}");
                }
            }
        }
        assert!(PALETTES.iter().any(|palette| palette.is_high_contrast));
    }

    #[test]
    fn a_cursor_of_any_colour_is_visible_on_every_page() {
        const FOR_CURSORS: f32 = 3.0;
        for palette in &PALETTES {
            for (is_dark, has_white_pages) in [(true, false), (true, true), (false, false)] {
                let theme = Theme::accented(palette, None, is_dark, has_white_pages);
                for has_pages in [true, false] {
                    let page = theme.page_colors(has_pages);
                    for color in [0, 0x00ff_ffff, 0x0080_8080, 0x0012_ab34, 0x00ff_ff00] {
                        let shown = visible_on(color, page.paper);
                        assert!(contrast(shown, page.paper) >= FOR_CURSORS, "{color:x}");
                    }
                    for shown in [page.accent, page.text, page.failed] {
                        assert!(contrast(shown, page.paper) >= FOR_CURSORS);
                    }
                }
            }
        }
    }

    #[test]
    fn an_own_accent_is_shown_as_chosen_where_it_is_readable() {
        let light_blue = Accent::own(0x00bc_d6ff);
        assert_eq!(light_blue.on_dark, 0x00bc_d6ff);
        assert_ne!(light_blue.on_light, 0x00bc_d6ff);
        let dark_blue = Accent::own(0x0003_3f99);
        assert_eq!(dark_blue.on_light, 0x0003_3f99);
        assert_ne!(dark_blue.on_dark, 0x0003_3f99);
    }

    #[test]
    fn bars_stay_readable_over_any_wallpaper() {
        let tint = |is_dark| {
            let shade = if is_dark { 0x003c_3c3c } else { 0x00d8_d8d8 };
            Hsla::from(rgb(shade))
        };
        for palette in PALETTES.iter().filter(|palette| !palette.is_high_contrast) {
            for accent in accents().map(Some).chain([None]) {
                for is_dark in [true, false] {
                    let solid = Theme::accented(palette, accent.as_ref(), is_dark, false);
                    let usual = Transparency::Low;
                    let translucent = solid.over(WindowBackground::Translucent, usual, true);
                    let other_way = solid.over(WindowBackground::Tinted, usual, false);
                    let tinted = solid.over(WindowBackground::Tinted, usual, true);
                    for (theme, wallpaper) in [
                        (translucent, gpui::white()),
                        (translucent, gpui::black()),
                        (other_way, tint(!is_dark)),
                        (tinted, tint(is_dark)),
                    ] {
                        let bar = wallpaper.blend(theme.bar);
                        for ink in [theme.text, theme.muted, theme.accent] {
                            let reached = contrast(ink, bar);
                            let accent = accent.map(|accent| accent.id);
                            assert!(
                                reached >= 4.5,
                                "{} {accent:?} {is_dark} {reached}",
                                palette.id
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn clearer_bars_show_more_and_stay_readable_over_a_wallpaper_like_the_scheme() {
        let over_any = |transparency| match transparency {
            Transparency::Low | Transparency::Medium => 4.5,
            Transparency::High | Transparency::Highest => 1.0,
        };
        for palette in PALETTES.iter().filter(|palette| !palette.is_high_contrast) {
            for accent in accents().map(Some).chain([None]) {
                for is_dark in [true, false] {
                    let solid = Theme::accented(palette, accent.as_ref(), is_dark, false);
                    let alike = if is_dark { 0x003c_3c3c } else { 0x00d8_d8d8 };
                    let mut before = 1.0;
                    for transparency in Transparency::ALL {
                        let theme = solid.over(WindowBackground::Translucent, transparency, true);
                        assert!(theme.bar.a < before);
                        before = theme.bar.a;
                        let bar = Hsla::from(rgb(alike)).blend(theme.bar);
                        for ink in [theme.text, theme.muted, theme.accent] {
                            let reached = contrast(ink, bar);
                            assert!(reached >= 4.5, "{} {transparency:?} {reached}", palette.id);
                        }
                        for wallpaper in [gpui::white(), gpui::black()] {
                            let reached = contrast(theme.text, wallpaper.blend(theme.bar));
                            let needed = over_any(transparency);
                            assert!(reached >= needed, "{} {is_dark} {reached}", palette.id);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn metallic_bars_stay_readable() {
        for palette in PALETTES.iter().filter(|palette| !palette.is_high_contrast) {
            for accent in accents().map(Some).chain([None]) {
                for is_dark in [true, false] {
                    let theme = Theme::accented(palette, accent.as_ref(), is_dark, false);
                    assert!(theme.sheen().is_none());
                    for shade in theme.metallic(true).sheen().unwrap() {
                        for ink in [theme.text, theme.muted, theme.accent] {
                            let reached = contrast(ink, shade);
                            let accent = accent.map(|accent| accent.id);
                            assert!(
                                reached >= 4.5,
                                "{} {accent:?} {is_dark} {reached}",
                                palette.id
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn styles_change_the_corners_and_nothing_that_is_read() {
        let standard = Theme::new(&PALETTES[0], true, false);
        assert_eq!(standard.in_style(InterfaceStyle::Standard), standard);
        let blocky = standard.in_style(InterfaceStyle::Blocky);
        let round = standard.in_style(InterfaceStyle::Round);
        assert_eq!((blocky.radius, blocky.popup_radius), (px(0.0), px(0.0)));
        assert!(blocky.radius < standard.radius && standard.radius < round.radius);
        for other in [blocky, round] {
            assert_eq!(
                (other.text, other.surface, other.border),
                (standard.text, standard.surface, standard.border)
            );
        }
    }

    #[test]
    fn strong_borders_stand_out_in_every_scheme_and_style() {
        for palette in &PALETTES {
            for is_dark in [true, false] {
                for style in [InterfaceStyle::Standard, InterfaceStyle::Round] {
                    let usual = Theme::new(palette, is_dark, false).in_style(style);
                    let strong = usual.with_strong_borders(true);
                    let on_bar = |theme: Theme| contrast(theme.border, theme.surface);
                    assert!(on_bar(strong) > on_bar(usual), "{}", palette.id);
                    assert_eq!(strong.radius, usual.radius);
                    assert_eq!(usual.with_strong_borders(false), usual);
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
