use crate::ComputerSettings;
use odist_core::Id;
use odist_spell::OwnWords;
use serde_json::{Value, json};

pub const SMALLEST_ZOOM: f64 = 0.25;
pub const LARGEST_ZOOM: f64 = 4.0;

pub const USUAL_PANEL_WIDTH: f32 = 380.0;
pub const WIDEST_PANEL: f32 = 640.0;

const USUAL_ZOOM: f64 = 1.0;
const ZOOM_STEPS: [f64; 16] = [
    SMALLEST_ZOOM,
    0.33,
    0.5,
    0.67,
    0.75,
    0.8,
    0.9,
    USUAL_ZOOM,
    1.1,
    1.25,
    1.5,
    1.75,
    2.0,
    2.5,
    3.0,
    LARGEST_ZOOM,
];
const ON_A_STEP: f64 = 0.005;
const ZOOM: &str = "editor/zoom";
const LIGHT_OR_DARK: &str = "interface/colorScheme";
const PALETTE: &str = "interface/palette";
const ACCENT: &str = "interface/accent";
const OWN_ACCENT: &str = "interface/ownAccent";
const OWN_COLORS: &str = "colors/own";
pub(crate) const OWN_WORDS: &str = "dictionary/own";
const STYLE: &str = "interface/style";
const SIZE: &str = "interface/size";
const FONT: &str = "interface/font";
const CURSOR_SHAPE: &str = "editor/cursorShape";
const CURSOR_THICKNESS: &str = "editor/cursorThickness";
const CURSOR_COLOR: &str = "editor/cursorColor";
const OWN_CURSOR_COLOR: &str = "editor/ownCursorColor";
const WINDOW_BACKGROUND: &str = "interface/windowBackground";
const TRANSPARENCY: &str = "interface/transparency";
const SIDEBAR: &str = "interface/sidebarVisible";
const CHAPTERS_WIDTH: &str = "interface/sidebarWidth";
const SETTINGS_WIDTH: &str = "interface/settingsWidth";
const AUTHOR_NAME: &str = "author/name";
const AUTHOR_ID: &str = "author/agentId";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidePanel {
    Chapters,
    Settings,
}

impl SidePanel {
    const fn key(self) -> &'static str {
        match self {
            Self::Chapters => CHAPTERS_WIDTH,
            Self::Settings => SETTINGS_WIDTH,
        }
    }

    pub const fn narrowest(self) -> f32 {
        match self {
            Self::Chapters => 240.0,
            Self::Settings => 350.0,
        }
    }

    pub fn within_limits(self, width: f32) -> f32 {
        if width.is_nan() {
            return USUAL_PANEL_WIDTH;
        }
        width.clamp(self.narrowest(), WIDEST_PANEL)
    }
}

pub fn larger_zoom(zoom: f64) -> f64 {
    let mut steps = ZOOM_STEPS.into_iter();
    steps
        .find(|step| *step > zoom + ON_A_STEP)
        .unwrap_or(LARGEST_ZOOM)
}

pub fn smaller_zoom(zoom: f64) -> f64 {
    let mut steps = ZOOM_STEPS.into_iter().rev();
    steps
        .find(|step| *step < zoom - ON_A_STEP)
        .unwrap_or(SMALLEST_ZOOM)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch {
    Compact,
    CursorBlinks,
    MenuBar,
    Toolbar,
    Ruler,
    StatusBar,
    WhitePages,
    MetallicColors,
    StrongBorders,
    FacingPages,
    FirstPageAlone,
    LineNumbers,
    RelativeLineNumbers,
    ParagraphBars,
    TableGuides,
    TableSettingsInTables,
    PanelFollowsCursor,
    PasteKeepsLook,
    MarkdownShortcuts,
    TypewriterScrolling,
    DimOtherParagraphs,
    Spelling,
    Comments,
    ResolvedComments,
    ReviewExtension,
    RevisionsExtension,
    TagsExtension,
    TtrpgExtension,
    VimExtension,
    Vim,
    VimKeyHints,
    VimDisplayLines,
    WelcomeScreen,
    UpdateCheck,
}

struct Description {
    key: &'static str,
    is_on_at_first: bool,
    command: Option<&'static str>,
}

const fn described(
    key: &'static str,
    is_on_at_first: bool,
    command: Option<&'static str>,
) -> Description {
    Description {
        key,
        is_on_at_first,
        command,
    }
}

impl Switch {
    pub const ALL: [Self; 34] = [
        Self::Compact,
        Self::CursorBlinks,
        Self::MenuBar,
        Self::Toolbar,
        Self::Ruler,
        Self::StatusBar,
        Self::WhitePages,
        Self::MetallicColors,
        Self::StrongBorders,
        Self::FacingPages,
        Self::FirstPageAlone,
        Self::LineNumbers,
        Self::RelativeLineNumbers,
        Self::ParagraphBars,
        Self::TableGuides,
        Self::TableSettingsInTables,
        Self::PanelFollowsCursor,
        Self::PasteKeepsLook,
        Self::MarkdownShortcuts,
        Self::TypewriterScrolling,
        Self::DimOtherParagraphs,
        Self::Spelling,
        Self::Comments,
        Self::ResolvedComments,
        Self::ReviewExtension,
        Self::RevisionsExtension,
        Self::TagsExtension,
        Self::TtrpgExtension,
        Self::VimExtension,
        Self::Vim,
        Self::VimKeyHints,
        Self::VimDisplayLines,
        Self::WelcomeScreen,
        Self::UpdateCheck,
    ];

    fn is_on_with(self, kept: Option<&Value>) -> bool {
        let kept = kept.and_then(Value::as_bool);
        kept.unwrap_or(self.description().is_on_at_first)
    }

    const fn description(self) -> Description {
        match self {
            Self::MetallicColors => described(
                "interface/metallicColors",
                false,
                Some("view.metallicColors.toggle"),
            ),
            Self::StrongBorders => described(
                "interface/strongBorders",
                false,
                Some("view.strongBorders.toggle"),
            ),
            Self::Compact => described("interface/compact", false, Some("view.compact.toggle")),
            Self::CursorBlinks => described(
                "editor/cursorBlinks",
                true,
                Some("view.cursorBlinks.toggle"),
            ),
            Self::MenuBar => described(
                "interface/menuBarVisible",
                true,
                Some("view.menuBar.toggle"),
            ),
            Self::Toolbar => described(
                "interface/toolbarVisible",
                true,
                Some("view.toolbar.toggle"),
            ),
            Self::Ruler => described("interface/rulerVisible", true, Some("view.ruler.toggle")),
            Self::StatusBar => described(
                "interface/statusBarVisible",
                true,
                Some("view.statusBar.toggle"),
            ),
            Self::WhitePages => {
                described("editor/whitePages", false, Some("view.whitePages.toggle"))
            }
            Self::FacingPages => {
                described("editor/facingPages", false, Some("view.facingPages.toggle"))
            }
            Self::FirstPageAlone => described(
                "editor/firstPageAlone",
                true,
                Some("view.firstPageAlone.toggle"),
            ),
            Self::LineNumbers => {
                described("editor/lineNumbers", false, Some("view.lineNumbers.toggle"))
            }
            Self::RelativeLineNumbers => described(
                "editor/relativeLineNumbers",
                true,
                Some("view.relativeLineNumbers.toggle"),
            ),
            Self::ParagraphBars => described(
                "editor/paragraphBars",
                true,
                Some("view.paragraphBars.toggle"),
            ),
            Self::TableGuides => {
                described("editor/tableGuides", false, Some("view.tableGuides.toggle"))
            }
            Self::TableSettingsInTables => described(
                "interface/tableSettingsAutomatic",
                false,
                Some("view.tableSettings.automatic"),
            ),
            Self::PanelFollowsCursor => described(
                "interface/panelFollowsCursor",
                true,
                Some("view.panelFollowsCursor.toggle"),
            ),
            Self::MarkdownShortcuts => described(
                "editor/markdownShortcuts",
                true,
                Some("editor.markdownShortcuts.toggle"),
            ),
            Self::PasteKeepsLook => described(
                "editor/pasteKeepsLook",
                false,
                Some("editor.pasteKeepsLook.toggle"),
            ),
            Self::TypewriterScrolling => {
                described("distractionFree/typewriterScrolling", false, None)
            }
            Self::DimOtherParagraphs => described("distractionFree/focusDimming", false, None),
            Self::Spelling => described("editor/spelling", true, Some("view.spelling.toggle")),
            Self::Comments => described("editor/comments", true, Some("view.comments.toggle")),
            Self::ResolvedComments => described(
                "editor/resolvedComments",
                false,
                Some("view.resolvedComments.toggle"),
            ),
            Self::ReviewExtension => described(
                "extension/odist.review",
                false,
                Some("app.extensions.review"),
            ),
            Self::RevisionsExtension => described(
                "extension/odist.revisions",
                false,
                Some("app.extensions.revisions"),
            ),
            Self::TagsExtension => {
                described("extension/odist.tags", false, Some("app.extensions.tags"))
            }
            Self::TtrpgExtension => {
                described("extension/odist.ttrpg", false, Some("app.extensions.ttrpg"))
            }
            Self::VimExtension => {
                described("extension/odist.vim", false, Some("app.extensions.vim"))
            }
            Self::Vim => described("editor/vimEnabled", false, Some("editor.vim.toggle")),
            Self::VimKeyHints => described("editor/whichKey", true, Some("view.whichKey.toggle")),
            Self::VimDisplayLines => described(
                "editor/vimDisplayLines",
                true,
                Some("view.vimDisplayLines.toggle"),
            ),
            Self::WelcomeScreen => described("application/welcomeScreen", true, None),
            Self::UpdateCheck => described("application/updateCheck", false, None),
        }
    }

    pub const fn is_on_at_first(self) -> bool {
        self.description().is_on_at_first
    }

    pub const fn command(self) -> Option<&'static str> {
        self.description().command
    }

    pub fn of_command(id: &str) -> Option<Self> {
        let mut switches = Self::ALL.into_iter();
        switches.find(|switch| switch.command() == Some(id))
    }
}

fn color_of(code: &str) -> Option<u32> {
    let digits = code.strip_prefix('#')?;
    let is_code = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    let number = u32::from_str_radix(digits, 16).ok();
    number.filter(|_| is_code)
}

fn code_of(color: u32) -> String {
    format!("#{:06x}", color & 0x00ff_ffff)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LightOrDark {
    #[default]
    System,
    Light,
    Dark,
}

impl LightOrDark {
    const NAMES: [(Self, &'static str); 3] = [
        (Self::System, "system"),
        (Self::Light, "light"),
        (Self::Dark, "dark"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InterfaceStyle {
    #[default]
    Standard,
    Blocky,
    Round,
}

impl InterfaceStyle {
    const NAMES: [(Self, &'static str); 3] = [
        (Self::Standard, "standard"),
        (Self::Blocky, "blocky"),
        (Self::Round, "round"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InterfaceSize {
    Small,
    #[default]
    Normal,
    Large,
    VeryLarge,
    Largest,
}

impl InterfaceSize {
    const NAMES: [(Self, &'static str); 5] = [
        (Self::Small, "small"),
        (Self::Normal, "normal"),
        (Self::Large, "large"),
        (Self::VeryLarge, "veryLarge"),
        (Self::Largest, "largest"),
    ];

    pub const fn scale(self) -> f32 {
        match self {
            Self::Small => 0.9,
            Self::Normal => 1.0,
            Self::Large => 1.25,
            Self::VeryLarge => 1.5,
            Self::Largest => 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorShape {
    #[default]
    Line,
    Block,
    Underline,
}

impl CursorShape {
    const NAMES: [(Self, &'static str); 3] = [
        (Self::Line, "line"),
        (Self::Block, "block"),
        (Self::Underline, "underline"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorThickness {
    Thin,
    #[default]
    Normal,
    Thick,
}

impl CursorThickness {
    const NAMES: [(Self, &'static str); 3] = [
        (Self::Thin, "thin"),
        (Self::Normal, "normal"),
        (Self::Thick, "thick"),
    ];

    pub const fn in_points(self) -> f32 {
        match self {
            Self::Thin => 1.0,
            Self::Normal => 2.0,
            Self::Thick => 4.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorColor {
    #[default]
    Accent,
    Text,
    Own,
}

impl CursorColor {
    const NAMES: [(Self, &'static str); 3] = [
        (Self::Accent, "accent"),
        (Self::Text, "text"),
        (Self::Own, "own"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WindowBackground {
    #[default]
    Solid,
    Tinted,
    Translucent,
}

impl WindowBackground {
    const NAMES: [(Self, &'static str); 3] = [
        (Self::Solid, "solid"),
        (Self::Tinted, "tinted"),
        (Self::Translucent, "translucent"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Transparency {
    #[default]
    Low,
    Medium,
    High,
    Highest,
}

impl Transparency {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Highest];

    const NAMES: [(Self, &'static str); 4] = [
        (Self::Low, "low"),
        (Self::Medium, "medium"),
        (Self::High, "high"),
        (Self::Highest, "highest"),
    ];
}

impl ComputerSettings {
    pub fn is_on(&self, switch: Switch) -> bool {
        let kept = self.get(switch.description().key);
        match switch {
            Switch::LineNumbers => {
                let kept = kept.as_ref().and_then(Value::as_bool);
                kept.unwrap_or_else(|| self.is_on(Switch::Vim))
            }
            Switch::StrongBorders => {
                let kept = kept.as_ref().and_then(Value::as_bool);
                kept.unwrap_or_else(|| self.interface_style() == InterfaceStyle::Blocky)
            }
            _ => switch.is_on_with(kept.as_ref()),
        }
    }

    pub fn is_in_use(&self, switch: Switch) -> bool {
        let needs_it = switch == Switch::VimExtension && self.is_on(Switch::Vim);
        needs_it || self.is_on(switch)
    }

    pub fn flip(&self, switch: Switch) {
        let on = !self.is_in_use(switch);
        self.turn(switch, on);
        match switch {
            Switch::VimExtension => self.turn(Switch::Vim, on),
            Switch::Vim => self.turn(Switch::VimExtension, true),
            _ => {}
        }
    }

    pub fn turn(&self, switch: Switch, on: bool) {
        self.set(switch.description().key, on.into());
    }

    fn text(&self, key: &str) -> Option<String> {
        let kept = self.get(key);
        kept.as_ref().and_then(Value::as_str).map(str::to_owned)
    }

    fn named<T: Copy + Default>(&self, key: &str, names: &[(T, &str)]) -> T {
        let kept = self.text(key);
        let mut names = names.iter();
        names
            .find(|(_, name)| kept.as_deref() == Some(name))
            .map_or_else(T::default, |(choice, _)| *choice)
    }

    fn set_named<T: PartialEq>(&self, key: &str, names: &[(T, &str)], choice: T) {
        for (_, name) in names.iter().filter(|(one, _)| *one == choice) {
            self.set(key, json!(name));
        }
    }

    pub fn light_or_dark(&self) -> LightOrDark {
        self.named(LIGHT_OR_DARK, &LightOrDark::NAMES)
    }

    pub fn set_light_or_dark(&self, choice: LightOrDark) {
        self.set_named(LIGHT_OR_DARK, &LightOrDark::NAMES, choice);
    }

    pub fn interface_style(&self) -> InterfaceStyle {
        self.named(STYLE, &InterfaceStyle::NAMES)
    }

    pub fn set_interface_style(&self, style: InterfaceStyle) {
        self.set_named(STYLE, &InterfaceStyle::NAMES, style);
    }

    pub fn interface_size(&self) -> InterfaceSize {
        self.named(SIZE, &InterfaceSize::NAMES)
    }

    pub fn set_interface_size(&self, size: InterfaceSize) {
        self.set_named(SIZE, &InterfaceSize::NAMES, size);
    }

    pub fn interface_font(&self) -> Option<String> {
        self.text(FONT).filter(|family| !family.is_empty())
    }

    pub fn set_interface_font(&self, family: Option<&str>) {
        self.set(FONT, family.unwrap_or_default().into());
    }

    pub fn cursor_shape(&self) -> CursorShape {
        self.named(CURSOR_SHAPE, &CursorShape::NAMES)
    }

    pub fn set_cursor_shape(&self, shape: CursorShape) {
        self.set_named(CURSOR_SHAPE, &CursorShape::NAMES, shape);
    }

    pub fn cursor_thickness(&self) -> CursorThickness {
        self.named(CURSOR_THICKNESS, &CursorThickness::NAMES)
    }

    pub fn set_cursor_thickness(&self, thickness: CursorThickness) {
        self.set_named(CURSOR_THICKNESS, &CursorThickness::NAMES, thickness);
    }

    pub fn cursor_color(&self) -> CursorColor {
        self.named(CURSOR_COLOR, &CursorColor::NAMES)
    }

    pub fn set_cursor_color(&self, color: CursorColor) {
        self.set_named(CURSOR_COLOR, &CursorColor::NAMES, color);
    }

    pub fn own_cursor_color(&self) -> Option<u32> {
        color_of(&self.text(OWN_CURSOR_COLOR)?)
    }

    pub fn set_own_cursor_color(&self, color: u32) {
        self.set(OWN_CURSOR_COLOR, code_of(color).into());
    }

    pub fn window_background(&self) -> WindowBackground {
        self.named(WINDOW_BACKGROUND, &WindowBackground::NAMES)
    }

    pub fn set_window_background(&self, background: WindowBackground) {
        self.set_named(WINDOW_BACKGROUND, &WindowBackground::NAMES, background);
    }

    pub fn transparency(&self) -> Transparency {
        self.named(TRANSPARENCY, &Transparency::NAMES)
    }

    pub fn set_transparency(&self, transparency: Transparency) {
        self.set_named(TRANSPARENCY, &Transparency::NAMES, transparency);
    }

    pub fn accent(&self) -> Option<String> {
        self.text(ACCENT)
    }

    pub fn own_accent(&self) -> Option<u32> {
        color_of(&self.text(OWN_ACCENT)?)
    }

    pub fn set_own_accent(&self, color: u32) {
        self.set(OWN_ACCENT, code_of(color).into());
    }

    pub fn own_colors(&self) -> Vec<u32> {
        let kept = self.get(OWN_COLORS);
        let kept = kept.as_ref().and_then(Value::as_array);
        let codes = kept.into_iter().flatten().filter_map(Value::as_str);
        codes.filter_map(color_of).collect()
    }

    pub fn set_own_colors(&self, colors: &[u32]) {
        let codes: Vec<_> = colors.iter().map(|color| code_of(*color)).collect();
        self.set(OWN_COLORS, codes.into());
    }

    pub fn own_words(&self) -> OwnWords {
        let kept = self.get(OWN_WORDS);
        let kept = kept.as_ref().and_then(Value::as_array);
        let words = kept.into_iter().flatten().filter_map(Value::as_str);
        words.collect()
    }

    pub fn set_own_words(&self, words: &OwnWords) {
        self.set(OWN_WORDS, words.iter().collect::<Vec<_>>().into());
    }

    pub fn set_accent(&self, id: &str) {
        self.set(ACCENT, id.into());
    }

    pub fn palette(&self) -> Option<String> {
        self.text(PALETTE)
    }

    pub fn set_palette(&self, id: &str) {
        self.set(PALETTE, id.into());
    }

    pub fn zoom(&self) -> f64 {
        let kept = self.get(ZOOM).as_ref().and_then(Value::as_f64);
        kept.unwrap_or(USUAL_ZOOM)
            .clamp(SMALLEST_ZOOM, LARGEST_ZOOM)
    }

    pub fn set_zoom(&self, zoom: f64) {
        self.set(ZOOM, zoom.clamp(SMALLEST_ZOOM, LARGEST_ZOOM).into());
    }

    pub fn keeps_sidebar_open(&self) -> Option<bool> {
        self.get(SIDEBAR).as_ref().and_then(Value::as_bool)
    }

    pub fn keep_sidebar_open(&self, is_open: bool) {
        self.set(SIDEBAR, is_open.into());
    }

    pub fn panel_width(&self, panel: SidePanel) -> f32 {
        let kept = self.get(panel.key()).as_ref().and_then(Value::as_f64);
        #[expect(clippy::cast_possible_truncation, reason = "a width on the screen")]
        let width = kept.map_or(USUAL_PANEL_WIDTH, |kept| kept as f32);
        panel.within_limits(width)
    }

    pub fn set_panel_width(&self, panel: SidePanel, width: f32) {
        let width = panel.within_limits(width).round();
        self.set(panel.key(), f64::from(width).into());
    }

    pub fn reset_panel_width(&self, panel: SidePanel) {
        self.remove(panel.key());
    }

    pub fn has_own_panel_width(&self, panel: SidePanel) -> bool {
        self.panel_width(panel) != USUAL_PANEL_WIDTH
    }

    pub fn author_name(&self) -> String {
        self.text(AUTHOR_NAME).unwrap_or_default()
    }

    pub fn set_author_name(&self, name: &str) {
        let words: Vec<&str> = name.split_whitespace().collect();
        self.set(AUTHOR_NAME, words.join(" ").into());
    }

    pub fn author_id(&self) -> Id {
        let kept = self.text(AUTHOR_ID).and_then(|id| Id::parse(&id));
        kept.unwrap_or_else(|| {
            let id = Id::generate();
            self.set(AUTHOR_ID, id.to_string().into());
            id
        })
    }
}
