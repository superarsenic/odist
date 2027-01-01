use super::about_dialog::{AboutDialog, Closed};
use super::block_styles_dialog::{BlockStylesClosed, BlockStylesDialog};
use super::button::button;
use super::carried_pictures::CarriedPictures;
use super::character_choices::name_of_character_style;
use super::color_chooser::OwnColors;
use super::commands::{TablePlace, WindowCommand};
use super::community_warning::{CommunityAnswer, CommunityWarning};
use super::details_dialog::{DetailsDialog, DetailsEvent};
use super::dialogs::{NameDialog, NameEvent, ProblemDialog, shaded};
use super::export_dialog::ExportDialog;
use super::key_hints::KeyHints;
use super::label_field::{LabelEvent, LabelField};
use super::languages::LanguageOf;
use super::links_tab::LinkIndex;
use super::menu_bar::{MenuPlace, OpenMenu};
use super::palette::{Palette, PaletteEvent};
use super::palette_entries::{CHAPTERS, COMMANDS, Choice, HEADINGS, Heading, Offered, Projects};
use super::panel_widths::{Pulled, SIDE_PANELS};
use super::preferences_dialog::{PreferencesDialog, PreferencesEvent, Topic};
use super::project_search::ProjectSearch;
use super::quiet::Quiet;
use super::review_offer::ReviewOffer;
use super::revisions_dialog::RevisionsDialog;
use super::running_extensions::RunningExtensions;
use super::search::Search;
use super::settings_panel::{SettingsInTable, SettingsPanel};
use super::sidebar::{SideTab, Sidebar};
use super::size_picker::{SizeEvent, SizeFor, SizePicker};
use super::spelling::WordList;
use super::splits::Splits;
use super::start_screen::{StartEvent, StartScreen};
use super::status::{Told, status_bar};
use super::style_key::StyleKey;
use super::styles_dialog::{StylesClosed, StylesDialog};
use super::tag_index::TagIndex;
use super::text_tip::TextTip;
use super::toolbar::{Toolbar, name_of_style};
use super::trail::Trail;
use super::update_notice::{Restart, RestartCover, Updating};
use super::vault_dialog::VaultDialog;
use super::vim::Vim;
use super::window_title::centred_title;
use super::word_count::WordCount;
use super::{SMALLEST_HEIGHT, SMALLEST_WIDTH};
use crate::commands::Run;
use crate::editor::Cursor;
use crate::editor::{
    Aids, BoxCommand, ChangeCommand, ContentsCommand, EditorCommand, EditorView, KnownTags,
    LabelWanted, LinkCommand, LinkEvent, MenuWanted, NamedPart, OfWindow, RevisionsWanted, Shared,
    Spelling, TableCommand, TypedOver, Writer, Zoom, ZoomStep,
};
use crate::files::{Chapter, OpenProjects, Problem, Project, ProjectEvent, Remedy, name_of, title};
use crate::keys::{CommandHost, Keyboard, Keys};
use crate::message_bar::MessageBar;
use crate::platform::{backdrop_of, backdrops, has_own_title_bar, room_in};
use crate::theme::InterfaceFont;
use crate::theme::{
    ACCENT_OF_SCHEME, Accent, OWN_ACCENT, Palette as ColorScheme, Theme, font_size, small_font_size,
};
use crate::theme::{WindowScales, fitting, in_units, set_compact, set_scale};
use crate::theme::{px, row_height, space};
use crate::updates::WEBSITE;
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, MouseButton, NavigationDirection, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, WindowId, div,
};
use gpui_component::TitleBar;
use odist_commands::{
    COMMANDS as KNOWN_COMMANDS, Command, Condition, Focus, Key, KeyPress, LocalCommand, Named,
    Place,
};
use odist_core::edit::ChapterDetails;
use odist_core::style::ParagraphChanges;
use odist_core::{NotePlace, PageSetup, Position, StyleRef};
use odist_workspace::CursorColor;
use odist_workspace::{
    ComputerSettings, ExportPlan, LARGEST_ZOOM, LightOrDark, ProjectPath, SMALLEST_ZOOM, SidePanel,
    Switch, WindowBackground, larger_zoom, smaller_zoom,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const NAME: &str = "Odist";
pub const KEYS: &str = "MainWindow";
const ROOM_FOR_KEYS_IN_THE_BAR: f32 = 900.0;
const TEXT_FIELD: &str = "Input";
const SHOW_COMMANDS: &str = "palette.commands";
const BACK: &str = "editor.place.back";
const FORWARD: &str = "editor.place.forward";
const ROOM_FOR_LANGUAGE: f32 = 900.0;
const TITLE_BAR_HEIGHT: f32 = 34.0;
const BETWEEN_TITLES: &str = " — ";

pub(super) enum Question {
    Problem(Entity<ProblemDialog>),
    Name(Entity<NameDialog>),
    Details(Entity<DetailsDialog>),
    Palette(Entity<Palette>),
    Styles(Entity<StylesDialog>),
    BlockStyles(Entity<BlockStylesDialog>),
    Revisions(Entity<RevisionsDialog>),
    Preferences(Entity<PreferencesDialog>),
    Community(Entity<CommunityWarning>),
    About(Entity<AboutDialog>),
    Export(Entity<ExportDialog>),
    Vault(Entity<VaultDialog>),
    Update(Entity<RestartCover>),
    Size(Entity<SizePicker>),
    Label(Entity<LabelField>),
    Search(Entity<ProjectSearch>),
}

struct Dialog {
    question: Question,
    _answer: Subscription,
}

impl Dialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.question {
            Question::Problem(dialog) => dialog.focus_handle(cx),
            Question::Name(dialog) => dialog.focus_handle(cx),
            Question::Details(dialog) => dialog.focus_handle(cx),
            Question::Palette(palette) => palette.focus_handle(cx),
            Question::Styles(styles) => styles.focus_handle(cx),
            Question::BlockStyles(dialog) => dialog.focus_handle(cx),
            Question::Revisions(dialog) => dialog.focus_handle(cx),
            Question::Preferences(dialog) => dialog.focus_handle(cx),
            Question::Community(warning) => warning.focus_handle(cx),
            Question::About(dialog) => dialog.focus_handle(cx),
            Question::Export(dialog) => dialog.focus_handle(cx),
            Question::Vault(dialog) => dialog.focus_handle(cx),
            Question::Update(cover) => cover.focus_handle(cx),
            Question::Size(picker) => picker.focus_handle(cx),
            Question::Label(label) => label.focus_handle(cx),
            Question::Search(search) => search.focus_handle(cx),
        }
    }
}

struct Watched {
    chapter: Entity<Chapter>,
    view: Entity<EditorView>,
    _changes: [Subscription; 6],
}

pub struct MainWindow {
    pub(super) shown_in: WindowId,
    project: Entity<Project>,
    pub(super) messages: Entity<MessageBar>,
    pub(super) words: Entity<WordCount>,
    pub(super) tags: Entity<TagIndex>,
    pub(super) links: Entity<LinkIndex>,
    pub(super) extensions: Entity<RunningExtensions>,
    start: Entity<StartScreen>,
    is_start_wanted: bool,
    dialog: Option<Dialog>,
    pub(super) menu: Option<OpenMenu>,
    pub(super) tools: Toolbar,
    pub(super) settings: Option<SettingsPanel>,
    pub(super) settings_in_table: SettingsInTable,
    pub(super) comments_in_tab: Option<gpui::WeakEntity<EditorView>>,
    pub(super) splits: Splits,
    pub(super) quiet: Option<Quiet>,
    pub(super) export_plan: ExportPlan,
    pub(super) side: Sidebar,
    pub(super) pulled_panel: Option<Pulled>,
    pub(super) vim: Vim,
    pub(super) trail: Trail,
    pub(super) search: Search,
    pub(super) carried: CarriedPictures,
    pub(super) key_hints: KeyHints,
    pub(super) text_tip: TextTip,
    problems: VecDeque<Problem>,
    watched: Option<Watched>,
    renaming: Option<Task<()>>,
    empty_buttons: [FocusHandle; 2],
    is_finished: bool,
    pub(super) restart: Option<Restart>,
    pub(super) has_looked_for_updates: bool,
    pub(super) updating: Option<Updating>,
    pub(super) review_offer: ReviewOffer,
    worn_background: WindowBackground,
    _watching_keys: Task<()>,
    keyboard: Option<Entity<Keyboard<Self>>>,
    _changes: [Subscription; 16],
}

const FURTHER_SWITCHES: [&str; 9] = [
    "view.theme.system",
    "editor.paragraph.keepWithNext",
    "editor.table.headerRow",
    "editor.table.rowBreaks",
    "editor.table.totalRow",
    "editor.table.stripedRows",
    "editor.table.stripedColumns",
    "editor.table.firstColumn",
    "editor.table.lastColumn",
];

fn is_switch(command: &Command) -> bool {
    command.id.ends_with(".toggle")
        || FURTHER_SWITCHES.contains(&command.id)
        || Switch::of_command(command.id).is_some()
}

impl MainWindow {
    pub fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let start = cx.new(|cx| StartScreen::new(window, cx));
        let watching_keys = Self::watch_keys(&project, window, cx);
        let words = cx.new(|_| WordCount::default());
        let tags = cx.new(|_| TagIndex::default());
        let links = cx.new(|_| LinkIndex::default());
        let extensions = cx.new(|_| RunningExtensions::default());
        let side = Sidebar::new(cx);
        let changes = [
            cx.observe_in(&project, window, |main, _, window, cx| {
                main.project_changed(window, cx);
            }),
            cx.subscribe_in(&project, window, |main, _, event, window, cx| {
                main.hear_project(event, window, cx);
            }),
            cx.subscribe_in(&start, window, Self::hear_start),
            cx.observe(&links, |_, _, cx| cx.notify()),
            cx.observe(&tags, |main, tags, cx| {
                let known = KnownTags(Arc::clone(tags.read(cx).all()));
                known.wear(main.shown_in, cx);
            }),
            cx.on_release(|main, cx| main.take_off(cx)),
            cx.observe_global_in::<WindowScales>(window, |main, window, cx| {
                main.wear_size(window, cx);
            }),
            cx.observe_in(&words, window, |main, _, window, cx| {
                main.extensions_follow(window, cx);
                cx.notify();
            }),
            cx.observe_in(&extensions, window, |main, _, window, cx| {
                main.extensions_changed(window, cx);
            }),
            cx.subscribe(&extensions, |main, _, stopped, cx| {
                main.tell_stopped(stopped, cx);
            }),
            cx.on_focus(side.outline(), window, |main, _, _| {
                main.side.use_outline(true)
            }),
            cx.on_blur(side.outline(), window, |main, _, _| {
                main.side.use_outline(false)
            }),
            cx.observe_window_bounds(window, |main, window, cx| {
                main.quiet_follows_window(window, cx);
                main.wear_size(window, cx);
                if main.side.is_shown() || main.settings.is_some() {
                    main.cover_view(window, cx);
                }
            }),
            cx.observe_global::<OwnColors>(|main, cx| {
                let settings = main.project.read(cx).settings();
                let own = &cx.global::<OwnColors>().0;
                if let Some(settings) = settings.filter(|settings| settings.own_colors() != *own) {
                    settings.set_own_colors(own);
                }
            }),
            cx.observe_window_appearance(window, |main, _, cx| main.wear_own_settings(cx)),
            cx.observe_window_activation(window, |main, window, cx| {
                let settings = main.project.read(cx).settings();
                if let Some(settings) = settings.filter(|_| window.is_window_active()) {
                    settings.read_again();
                }
            }),
        ];
        let main = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let may_close = main.update(cx, |main, cx| main.may_close(window, cx));
            may_close.unwrap_or(true)
        });
        let itself = cx.entity();
        cx.defer_in(window, move |main, window, cx| {
            main.keyboard = Some(Keyboard::listen(&itself, window, cx));
        });
        Self {
            shown_in: window.window_handle().window_id(),
            project,
            messages: cx.new(|_| MessageBar::default()),
            words,
            tags,
            links,
            extensions,
            start,
            is_start_wanted: false,
            dialog: None,
            menu: None,
            tools: Toolbar::default(),
            settings: None,
            settings_in_table: SettingsInTable::default(),
            comments_in_tab: None,
            splits: Splits::default(),
            quiet: None,
            export_plan: ExportPlan::default(),
            side,
            pulled_panel: None,
            vim: Vim::default(),
            trail: Trail::default(),
            search: Search::default(),
            carried: CarriedPictures::default(),
            key_hints: KeyHints::default(),
            text_tip: TextTip::default(),
            problems: VecDeque::new(),
            watched: None,
            renaming: None,
            worn_background: WindowBackground::Solid,
            empty_buttons: [cx.focus_handle(), cx.focus_handle()],
            is_finished: false,
            restart: None,
            has_looked_for_updates: false,
            updating: None,
            review_offer: ReviewOffer::new(cx),
            _watching_keys: watching_keys,
            keyboard: None,
            _changes: changes,
        }
    }

    pub(super) fn worn<T: OfWindow>(&self, cx: &App) -> T {
        T::in_window(self.shown_in, cx)
    }

    fn take_off(&self, cx: &mut App) {
        Aids::take_off(self.shown_in, cx);
        KnownTags::take_off(self.shown_in, cx);
        Spelling::take_off(self.shown_in, cx);
        Zoom::take_off(self.shown_in, cx);
        WindowScales::forget(self.shown_in, cx);
    }

    pub fn project(&self) -> &Entity<Project> {
        &self.project
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let question = self.dialog.as_ref().map(|dialog| &dialog.question);
        let is_asking = matches!(question, Some(Question::Problem(_)));
        if !self.is_finished && !is_asking {
            self.project
                .update(cx, |project, cx| project.finish(window, cx));
        }
        self.is_finished
    }

    pub(super) fn is_start_shown(&self, cx: &App) -> bool {
        let project = self.project.read(cx);
        self.is_start_wanted || (project.folder().is_none() && !project.is_busy())
    }

    pub(super) fn view(&self, cx: &App) -> Option<Entity<EditorView>> {
        let chapter = self.project.read(cx).current()?;
        Some(chapter.read(cx).view().clone())
    }

    pub(super) fn settle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.tools.close();
        let focus = if let Some(dialog) = &self.dialog {
            dialog.focus_handle(cx)
        } else if self.is_start_shown(cx) {
            self.start.focus_handle(cx)
        } else if let Some(view) = self.view(cx) {
            view.focus_handle(cx)
        } else {
            self.empty_buttons[0].clone()
        };
        window.focus(&focus, cx);
        cx.notify();
    }

    fn is_writing_comment(&self, window: &Window, cx: &App) -> bool {
        self.view(cx)
            .is_some_and(|view| view.read(cx).is_writing_comment(window, cx))
    }

    fn is_text_focused(&self, window: &Window, cx: &App) -> bool {
        self.view(cx)
            .is_some_and(|view| view.focus_handle(cx).is_focused(window))
    }

    pub(super) fn project_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.project.read(cx).current().cloned();
        let view = self.view(cx);
        let watched = self.watched.as_ref();
        let is_other_chapter = watched.map(|watched| &watched.chapter) != current.as_ref();
        let is_other = is_other_chapter || watched.map(|watched| &watched.view) != view.as_ref();
        self.trail.enter(self.project.read(cx).folder());
        self.watch_splits(window, cx);
        self.tags_follow(cx);
        self.links_follow(cx);
        self.wear_spelling(cx);
        self.cover_view(window, cx);
        if is_other {
            if let Some(former) = self.watched.take() {
                former
                    .view
                    .update(cx, |view, cx| view.set_matches(None, 0.0, cx));
                let project = self.project.read(cx);
                let place = project.place_of(former.chapter.read(cx).path());
                let panes = project.panes();
                let mut shown = panes.all().into_iter();
                let is_left = place.as_ref().is_some_and(|place| {
                    shown.all(|pane| panes.chapter_of(pane.id) != Some(place))
                });
                if is_left {
                    self.trail_leaves(&former.view, cx);
                }
            }
            self.is_start_wanted &= current.is_none();
            self.watched = current.map(|chapter| self.watch(chapter, window, cx));
            if is_other_chapter {
                self.reveal_chapter(cx);
            }
            self.search_follows_chapter(window, cx);
            self.restart_vim(window, cx);
            self.point_at(None, cx);
        }
        self.show_recent(cx);
        self.follow_own_styles(cx);
        self.consider_review(cx);
        let is_covered = self.dialog.is_some() || self.is_start_shown(cx);
        let nothing_typed = self.start.read(cx).is_name_empty(cx);
        let is_astray = is_covered && self.is_text_focused(window, cx);
        let is_lost = window.focused(cx).is_none() && nothing_typed;
        if is_other || is_astray || is_lost {
            self.settle_focus(window, cx);
        }
        window.set_window_title(&self.title(cx));
        self.settings_follow_text(window, cx);
        cx.notify();
    }

    fn show_recent(&self, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let recent = project.recent_projects().to_vec();
        let at_start = project
            .settings()
            .is_none_or(|settings| settings.is_on(Switch::WelcomeScreen));
        let uses_vim = self.offers_vim(cx);
        self.start
            .update(cx, |start, cx| start.show(&recent, at_start, uses_vim, cx));
    }

    fn watch(
        &self,
        chapter: Entity<Chapter>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Watched {
        let view = chapter.read(cx).view().clone();
        self.words.update(cx, |words, cx| words.follow(&view, cx));
        Watched {
            chapter,
            view: view.clone(),
            _changes: [
                cx.observe_in(&view, window, |main, view, window, cx| {
                    main.words.update(cx, |words, cx| words.follow(&view, cx));
                    main.tags_follow(cx);
                    main.links_follow(cx);
                    main.settings_follow_text(window, cx);
                    main.search_follows_text(window, cx);
                    main.vim_follows_text(window, cx);
                }),
                cx.subscribe_in(&view, window, |main, _, typed: &TypedOver, window, cx| {
                    main.type_over(&typed.0, window, cx);
                }),
                cx.subscribe_in(&view, window, |main, _, wanted: &MenuWanted, window, cx| {
                    main.open_menu(MenuPlace::Text(wanted.0), window, cx);
                }),
                cx.subscribe_in(
                    &view,
                    window,
                    |main, view, wanted: &LabelWanted, window, cx| {
                        main.edit_label(view, wanted.0, window, cx);
                    },
                ),
                cx.subscribe_in(
                    &view,
                    window,
                    |main, _, wanted: &RevisionsWanted, window, cx| {
                        main.show_revisions(wanted.0, window, cx);
                    },
                ),
                cx.subscribe_in(&view, window, |main, _, event: &LinkEvent, window, cx| {
                    main.hear_of_link(event, window, cx);
                }),
            ],
        }
    }

    pub fn title(&self, cx: &App) -> String {
        let project = self.project.read(cx);
        let chapter = project.current();
        let chapter = chapter.map(|chapter| name_of(chapter.read(cx).path()));
        let parts: Vec<String> = chapter
            .into_iter()
            .chain(project.folder().map(title))
            .collect();
        if parts.is_empty() {
            NAME.into()
        } else {
            parts.join(BETWEEN_TITLES)
        }
    }

    fn hear_project(&mut self, event: &ProjectEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ProjectEvent::Problem(problem) => {
                let dialog = self.dialog.as_ref().map(|dialog| &dialog.question);
                if matches!(dialog, Some(Question::Preferences(_))) {
                    self.drop_dialog();
                }
                self.tell_problem(problem.clone(), window, cx);
            }
            ProjectEvent::Message(text) => {
                self.messages
                    .update(cx, |bar, cx| bar.show(text.clone(), cx));
            }
            ProjectEvent::ReadyToPrint(file) => cx.open_with_system(file),
            ProjectEvent::VaultChosen { vault, folder } => {
                self.import_vault(vault.clone(), folder.clone(), window, cx);
            }
            ProjectEvent::Entered => self.leave_start(window, cx),
            ProjectEvent::Named(path) => self.ask_for_name(path.clone(), window, cx),
            ProjectEvent::NewWindow(folder, chapter) => {
                self.open_beside(folder, chapter.as_ref(), window, cx);
            }
            ProjectEvent::PreferencesChanged => {
                self.wear_own_settings(cx);
                self.wear_size(window, cx);
                self.cover_view(window, cx);
            }
            ProjectEvent::SettingsReady | ProjectEvent::SettingsChanged => {
                if matches!(event, ProjectEvent::SettingsReady) {
                    self.show_side_at_start(window, cx);
                }
                self.wear_own_settings(cx);
                self.wear_size(window, cx);
                self.wear_zoom(window, cx);
                self.cover_view(window, cx);
                self.look_for_updates_at_start(window, cx);
            }
            ProjectEvent::Finished => {
                if !self.restart_updated(window, cx) {
                    self.leave(window);
                }
            }
        }
    }

    pub(super) fn leave(&mut self, window: &mut Window) {
        self.is_finished = true;
        window.remove_window();
    }

    pub(super) fn tell(&self, text: &'static str, cx: &mut Context<Self>) {
        self.messages.update(cx, |bar, cx| bar.show(text, cx));
    }

    pub(super) fn drop_dialog(&mut self) {
        self.dialog = None;
    }

    pub(super) fn wear_settings(&self, cx: &mut Context<Self>) {
        self.wear_own_settings(cx);
        self.project.read(cx).tell_other_windows();
    }

    fn open_beside(
        &mut self,
        folder: &Path,
        chapter: Option<&ProjectPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_start(window, cx);
        let wanted = chapter.map_or_else(|| folder.to_owned(), |chapter| chapter.inside(folder));
        let project = self.project.read(cx);
        let (computer, fonts) = (project.computer().clone(), project.fonts().clone());
        let bounds = super::beside(window, cx);
        let opening = super::open_window(computer, fonts, Some(wanted), bounds, cx);
        cx.spawn_in(window, async move |main, cx| {
            if let Err(error) = opening.await {
                let problem = Problem::plain("The window could not be opened", error.to_string());
                let _ = main.update_in(cx, |main, window, cx| {
                    main.tell_problem(problem, window, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn wear_own_settings(&self, cx: &mut Context<Self>) {
        let settings = self.project.read(cx).settings();
        let theme = Theme::chosen(settings, cx);
        let font = InterfaceFont::chosen(settings);
        let is_new_font = InterfaceFont::of(cx) != font;
        let cursor = settings.map(|settings| Cursor::chosen(settings, self.has_vim(cx)));
        cx.set_global(cursor.unwrap_or_default());
        cx.set_global(font);
        if is_new_font || Theme::of(cx) != theme {
            theme.apply(cx);
        }
        let aids = Aids::chosen(self.project.read(cx).settings(), self.is_quiet());
        aids.wear(self.shown_in, cx);
        self.wear_spelling(cx);
        let settings = self.project.read(cx).settings();
        let own = settings.map(|settings| OwnColors(settings.own_colors()));
        if let Some(own) = own.filter(|own| cx.try_global() != Some(own)) {
            cx.set_global(own);
        }
        let settings = self.project.read(cx).settings();
        let writer = settings.map(|settings| Writer {
            id: settings.author_id(),
            name: settings.author_name(),
        });
        if let Some(writer) = writer {
            cx.set_global(writer);
        }
        cx.global_mut::<Keys>().uses_vim = self.has_vim(cx);
        self.show_vim(cx);
        if let Some(view) = self.view(cx) {
            view.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    fn wear_size(&self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.project.read(cx).settings();
        let size = settings.map(ComputerSettings::interface_size);
        let room = room_in(window);
        let room = [room.width, room.height].map(f32::from);
        let least = [SMALLEST_WIDTH, SMALLEST_HEIGHT];
        let is_compact = settings.is_some_and(|settings| settings.is_on(Switch::Compact));
        let fits = fitting(size.unwrap_or_default().scale(), room, least);
        let is_resized = set_scale(WindowScales::keep(self.shown_in, fits, cx));
        if set_compact(is_compact) || is_resized {
            let settings = self.project.read(cx).settings();
            Theme::chosen(settings, cx).apply(cx);
            self.cover_view(window, cx);
            self.show_matches(cx);
        }
    }

    fn wear_zoom(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(zoom) = self.project.read(cx).settings().map(|kept| kept.zoom()) {
            self.show_zoom(Zoom(zoom), window, cx);
        }
    }

    fn show_zoom(&self, zoom: Zoom, window: &mut Window, cx: &mut Context<Self>) {
        zoom.wear(self.shown_in, cx);
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.set_zoom(zoom, window, cx));
        }
        cx.notify();
    }

    fn choose_zoom(&self, zoom: f64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(settings) = self.project.read(cx).settings() {
            settings.set_zoom(zoom);
        }
        self.show_zoom(Zoom(zoom), window, cx);
    }

    pub(super) fn step_zoom(&self, step: ZoomStep, window: &mut Window, cx: &mut Context<Self>) {
        let zoom = self.worn::<Zoom>(cx).0;
        let next = match step {
            ZoomStep::In => larger_zoom(zoom),
            ZoomStep::Out => smaller_zoom(zoom),
        };
        self.choose_zoom(next, window, cx);
    }

    pub(super) fn tell_problem(
        &mut self,
        problem: Problem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.problems.push_back(problem);
        self.show_next_problem(window, cx);
    }

    fn show_next_problem(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        let Some(problem) = self.problems.pop_front() else {
            return;
        };
        let dialog = cx.new(|cx| ProblemDialog::new(problem, cx));
        let choice = cx.subscribe_in(&dialog, window, |main, _, remedy: &Remedy, window, cx| {
            main.close_dialog(window, cx);
            if *remedy == Remedy::KeepOpen {
                main.restart = None;
            }
            let remedy = remedy.clone();
            main.project
                .update(cx, |project, cx| project.apply(remedy, window, cx));
        });
        self.dialog = Some(Dialog {
            question: Question::Problem(dialog),
            _answer: choice,
        });
        self.settle_focus(window, cx);
    }

    pub(super) fn ask_to_delete(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.problems.push_back(Problem::deletion(path));
        self.show_next_problem(window, cx);
    }

    pub(super) fn ask_for_name(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        let dialog = cx.new(|cx| NameDialog::new(path, window, cx));
        let answer = cx.subscribe_in(&dialog, window, Self::hear_name);
        self.dialog = Some(Dialog {
            question: Question::Name(dialog),
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    fn show_preferences(&mut self, topic: Topic, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        self.accept_typed_settings(window, cx);
        let (project, is_quiet) = (self.project.clone(), self.is_quiet());
        let dialog = cx.new(|cx| PreferencesDialog::new(project, topic, is_quiet, window, cx));
        let answer = cx.subscribe_in(&dialog, window, |main, _, event, window, cx| match event {
            PreferencesEvent::Switched(switch) => {
                main.run_in_window(WindowCommand::Turn(*switch), window, cx);
            }
            PreferencesEvent::LightOrDark(choice) => main.choose_theme(*choice, cx),
            PreferencesEvent::OwnCursor(color) => {
                if let Some(settings) = main.project.read(cx).settings() {
                    settings.set_own_cursor_color(*color);
                    settings.set_cursor_color(CursorColor::Own);
                }
                main.wear_settings(cx);
            }
            PreferencesEvent::Font => main.wear_settings(cx),
            PreferencesEvent::OwnAccent(color) => {
                if let Some(settings) = main.project.read(cx).settings() {
                    settings.set_own_accent(*color);
                    settings.set_accent(OWN_ACCENT);
                }
                main.wear_settings(cx);
            }
            PreferencesEvent::Run(command) => main.run_in_window(*command, window, cx),
            PreferencesEvent::SwitchQuiet => {
                main.close_dialog(window, cx);
                main.switch_quiet(window, cx);
            }
            PreferencesEvent::EnableCommunity => {
                main.close_dialog(window, cx);
                main.warn_about_community(window, cx);
            }
            PreferencesEvent::Closed => main.close_dialog(window, cx),
        });
        self.dialog = Some(Dialog {
            question: Question::Preferences(dialog),
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    fn warn_about_community(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let warning = cx.new(CommunityWarning::new);
        let answer = cx.subscribe_in(&warning, window, |main, _, answer, window, cx| {
            main.close_dialog(window, cx);
            if *answer == CommunityAnswer::Enable {
                main.project.update(cx, |project, cx| {
                    if let Some(settings) = project.settings() {
                        settings.use_community_extensions(true);
                    }
                    project.read_extensions(cx);
                });
            }
            main.show_preferences(Topic::Extensions, window, cx);
        });
        self.dialog = Some(Dialog {
            question: Question::Community(warning),
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    fn show_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        self.accept_typed_settings(window, cx);
        let dialog = cx.new(|cx| AboutDialog::new(window, cx));
        let answer = cx.subscribe_in(&dialog, window, |main, _, _: &Closed, window, cx| {
            main.close_dialog(window, cx);
        });
        self.dialog = Some(Dialog {
            question: Question::About(dialog),
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    fn show_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx).filter(|_| self.dialog.is_none()) else {
            return;
        };
        let details = ChapterDetails::of(view.read(cx).page().document());
        let own_name = self.project.read(cx).author_name();
        let dialog = cx.new(|cx| DetailsDialog::new(&details, own_name, window, cx));
        let answer =
            cx.subscribe_in(
                &dialog,
                window,
                move |main, dialog, event, window, cx| match event {
                    DetailsEvent::Dismissed => main.close_dialog(window, cx),
                    DetailsEvent::Accepted(wanted) => {
                        let checked = view.read(cx).page().check_details(wanted);
                        if let Err(error) = checked {
                            let error = error.to_string();
                            return dialog.update(cx, |dialog, cx| dialog.refuse(error, cx));
                        }
                        main.close_dialog(window, cx);
                        view.update(cx, |view, cx| {
                            view.format(window, cx, |page| page.set_details(wanted));
                        });
                    }
                },
            );
        self.dialog = Some(Dialog {
            question: Question::Details(dialog),
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    fn hear_name(
        &mut self,
        dialog: &Entity<NameDialog>,
        event: &NameEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.renaming.is_some() {
            return;
        }
        let NameEvent::Chosen(path, name) = event else {
            return self.close_dialog(window, cx);
        };
        let renaming = self
            .project
            .update(cx, |project, cx| project.rename(path, name, window, cx));
        let dialog = dialog.clone();
        self.renaming = Some(cx.spawn_in(window, async move |main, cx| {
            let renamed = renaming.await;
            let _ = main.update_in(cx, |main, window, cx| {
                main.renaming = None;
                match renamed {
                    Ok(()) => main.close_dialog(window, cx),
                    Err(error) => {
                        dialog.update(cx, |dialog, cx| dialog.refuse(error, cx));
                        main.settle_focus(window, cx);
                    }
                }
            });
        }));
    }

    fn offered(&self, cx: &App) -> Offered {
        let keymap = &cx.global::<Keys>().keymap;
        let of_the_window = LocalCommand::in_place(Place::Window);
        let commands = KNOWN_COMMANDS
            .iter()
            .chain(of_the_window)
            .filter(|command| command.id != SHOW_COMMANDS && self.can_run(command, cx))
            .map(|command| (command, keymap.keys_of(command.id, false)))
            .collect();
        let switches = KNOWN_COMMANDS.iter().filter(|command| is_switch(command));
        let states = switches.map(|command| (command.id, self.is_on(command, cx)));
        let own = cx.global::<Keys>().own_commands().iter();
        let own = own
            .filter(|own| self.can_run_own(&own.id, cx))
            .map(|own| (own.clone(), keymap.keys_of(&own.id, false)))
            .collect();
        let project = self.project.read(cx);
        let current = project.current_place(cx);
        let others = project.chapters().iter();
        let others = others.filter(|chapter| Some(*chapter) != current.as_ref());
        let chapters = others
            .map(|chapter| (chapter.clone(), project.is_open(chapter, cx)))
            .collect();
        let view = self.view(cx).filter(|_| !self.is_start_shown(cx));
        let page = view.as_ref().map(|view| view.read(cx).page());
        let headings = page.map(|page| {
            let headings = page.headings();
            let headings = headings.map(|(place, level)| Heading { place, level });
            headings.collect()
        });
        Offered {
            projects: None,
            links: None,
            pick: None,
            commands,
            states: states.collect(),
            recent: project
                .settings()
                .map_or_else(Vec::new, ComputerSettings::recent_commands),
            own,
            chapters,
            document: page.map(|page| page.document().clone()),
            headings: headings.unwrap_or_default(),
        }
    }

    fn show_palette(&mut self, query: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            self.open_palette(self.offered(cx), query, window, cx);
        }
    }

    pub(super) fn open_palette(
        &mut self,
        offered: Offered,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        let palette = cx.new(|cx| Palette::new(offered, query, window, cx));
        let answer = cx.subscribe_in(&palette, window, |main, palette, event, window, cx| {
            if let PaletteEvent::Chosen(Choice::NewProject(name)) = event
                && let Err(error) = main.create_project(name, window, cx)
            {
                palette.update(cx, |palette, cx| palette.refuse(error, cx));
                return;
            }
            main.close_dialog(window, cx);
            if let PaletteEvent::Chosen(choice) = event {
                main.follow_choice(choice.clone(), window, cx);
            }
        });
        self.dialog = Some(Dialog {
            question: Question::Palette(palette),
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    pub(super) fn show_styles_at_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_on_contents = self
            .view(cx)
            .is_some_and(|view| view.read(cx).page().meets(Condition::OnContents));
        let current = StyleKey::Paragraph(if is_on_contents {
            StyleRef::Contents(1)
        } else {
            self.style_at_caret(cx)
        });
        self.show_styles(current, window, cx);
    }

    pub(super) fn show_box_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.view(cx);
        let style = view.and_then(|view| view.read(cx).page().box_style());
        self.show_styles(StyleKey::Box(style.unwrap_or_default()), window, cx);
    }

    fn show_styles(&mut self, current: StyleKey, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        self.accept_typed_settings(window, cx);
        let (project, view) = (self.project.clone(), self.view(cx));
        let styles = cx.new(|cx| StylesDialog::new(project, view, current, window, cx));
        let closed = cx.subscribe_in(&styles, window, |main, _, _: &StylesClosed, window, cx| {
            main.close_dialog(window, cx);
        });
        self.dialog = Some(Dialog {
            question: Question::Styles(styles),
            _answer: closed,
        });
        self.settle_focus(window, cx);
    }

    pub(super) fn edit_block_styles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let block = self
            .view(cx)
            .and_then(|view| view.read(cx).page().block_type());
        let project = self.project.clone();
        let dialog = cx.new(|cx| BlockStylesDialog::new(project, block.as_deref(), window, cx));
        let closed = cx.subscribe_in(
            &dialog,
            window,
            |main, _, _: &BlockStylesClosed, window, cx| main.close_dialog(window, cx),
        );
        self.dialog = Some(Dialog {
            question: Question::BlockStyles(dialog),
            _answer: closed,
        });
        self.settle_focus(window, cx);
    }

    fn edit_label(
        &mut self,
        view: &Entity<EditorView>,
        named: NamedPart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        let field = cx.new(|cx| LabelField::new(view.clone(), named, window, cx));
        let view = view.clone();
        let answer = cx.subscribe_in(&field, window, move |main, _, event, window, cx| {
            main.close_dialog(window, cx);
            if let LabelEvent::Accepted(label) = event {
                view.update(cx, |view, cx| view.set_name(named, label, window, cx));
            }
        });
        self.dialog = Some(Dialog {
            question: Question::Label(field),
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    fn ask_for_size(&mut self, purpose: SizeFor, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        let picker = cx.new(|cx| SizePicker::new(purpose, cx));
        let answer = cx.subscribe_in(&picker, window, |main, _, event, window, cx| {
            main.close_dialog(window, cx);
            let (SizeEvent::Chosen(purpose, size), Some(view)) = (event, main.view(cx)) else {
                return;
            };
            let command = match purpose {
                SizeFor::NewTable => TableCommand::Insert(*size),
                SizeFor::DividedCell => TableCommand::Divide(*size),
            };
            view.update(cx, |view, cx| {
                view.run_command_of_text(EditorCommand::Table(command), window, cx);
            });
        });
        self.dialog = Some(Dialog {
            question: Question::Size(picker),
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    pub(super) fn follow_choice(
        &mut self,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(settings) = self.project.read(cx).settings() {
            match &choice {
                Choice::Command(command) => settings.remember_command(command.id),
                Choice::OwnCommand(id) => settings.remember_command(id),
                _ => {}
            }
        }
        match choice {
            Choice::Command(command) => self.run_command(command, window, cx),
            Choice::OwnCommand(id) => {
                self.run_own(&id, window, cx);
            }
            Choice::Version(version) => {
                if let Some(view) = self.view(cx) {
                    view.update(cx, |view, cx| view.show_version(version, window, cx));
                }
            }
            Choice::Correction(text) => self.correct_word(&text, window, cx),
            Choice::RemoveWord(list, word) => {
                self.change_words(list, |words| words.remove(&word), cx);
            }
            Choice::UnknownWord(word) => self.offer_places_for(&word, window, cx),
            Choice::FindWord(word) => self.find_word(&word, window, cx),
            Choice::AddWord(list, word) => {
                self.change_words(list, |words| words.add(&word), cx);
                self.offer_unknown_words(window, cx);
            }
            Choice::Language(of, tag) => self.choose_language(of, tag.as_deref(), window, cx),
            Choice::Project(folder) => self.enter_project(folder, window, cx),
            Choice::NewProject(_) => {}
            Choice::CharacterStyle(style) => self.switch_character_style(style, window, cx),
            Choice::Box(style) => self.change_box(BoxCommand::Toggle(style), window, cx),
            Choice::Listed(place) => self.go_to_place(place, window, cx),
            Choice::Link { address, title } => self.link_to(&address, &title, window, cx),
            Choice::RemoveLink => {
                if let Some(view) = self.view(cx) {
                    view.update(cx, |view, cx| {
                        let command = EditorCommand::Link(LinkCommand::Remove);
                        view.run_command_of_text(command, window, cx);
                    });
                }
            }
            Choice::ExtensionBlock(kind) => self.put_extension_block(&kind, window, cx),
            Choice::BoxColor(color) => self.change_box(BoxCommand::Color(color), window, cx),
            Choice::Place(place) => {
                self.remember_place(window, cx);
                if let Some(view) = self.view(cx) {
                    view.update(cx, |view, cx| {
                        view.with_page(window, cx, |page| {
                            page.put_caret(Position::new(place, 0), false);
                        });
                    });
                }
            }
            Choice::Chapter(chapter) => {
                self.is_start_wanted = false;
                self.project
                    .update(cx, |project, cx| project.open_chapter(&chapter, window, cx));
            }
        }
    }

    pub fn palette(&self) -> Option<&Entity<Palette>> {
        match &self.dialog.as_ref()?.question {
            Question::Palette(palette) => Some(palette),
            _ => None,
        }
    }

    pub(super) fn question(&self) -> Option<&Question> {
        self.dialog.as_ref().map(|dialog| &dialog.question)
    }

    pub(super) fn ask(
        &mut self,
        question: Question,
        answer: Subscription,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dialog = Some(Dialog {
            question,
            _answer: answer,
        });
        self.settle_focus(window, cx);
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        self.settle_focus(window, cx);
        self.show_next_problem(window, cx);
    }

    fn show_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_recent(cx);
        self.start.update(cx, |start, cx| start.clear(window, cx));
        self.is_start_wanted = true;
        self.settle_focus(window, cx);
    }

    pub(super) fn leave_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_start_wanted = false;
        self.settle_focus(window, cx);
    }

    fn enter_project(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.project.read(cx).folder() == Some(&folder) {
            self.leave_start(window, cx);
        } else {
            self.project
                .update(cx, |project, cx| project.open_folder(folder, window, cx));
        }
    }

    fn create_project(
        &self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.project
            .update(cx, |project, cx| project.create_project(name, window, cx))
    }

    fn offer_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let projects = Projects {
            recent: project.recent_projects().to_vec(),
            current: project.folder().map(Path::to_owned),
        };
        self.open_palette(Offered::projects(projects), "", window, cx);
    }

    fn hear_start(
        &mut self,
        start: &Entity<StartScreen>,
        event: &StartEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            StartEvent::Open(folder) => self.enter_project(folder.clone(), window, cx),
            StartEvent::Forget(folder) => {
                self.project
                    .update(cx, |project, cx| project.forget_recent(folder, cx));
            }
            StartEvent::Create(name) => {
                if let Err(error) = self.create_project(name, window, cx) {
                    start.update(cx, |start, cx| {
                        start.refuse(error, cx);
                        start.focus_name(window, cx);
                    });
                }
            }
            StartEvent::ChooseProject => {
                self.run_in_window(WindowCommand::OpenProjectFile, window, cx);
            }
            StartEvent::Import(name) => {
                let asked = self.project.update(cx, |project, cx| {
                    project.choose_files_for_new_project(name, window, cx)
                });
                if let Err(error) = asked {
                    start.update(cx, |start, cx| {
                        start.refuse(error, cx);
                        start.focus_name(window, cx);
                    });
                }
            }
            StartEvent::ImportVault(name) => {
                let asked = self
                    .project
                    .update(cx, |project, cx| project.choose_vault(name, window, cx));
                if let Err(error) = asked {
                    start.update(cx, |start, cx| {
                        start.refuse(error, cx);
                        start.focus_name(window, cx);
                    });
                }
            }
            StartEvent::OpenSample => self.run_in_window(WindowCommand::OpenSample, window, cx),
            StartEvent::ShowAtStart(on) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.turn(Switch::WelcomeScreen, *on);
                }
            }
            StartEvent::UseVim => {
                self.run_in_window(WindowCommand::Turn(Switch::VimExtension), window, cx);
            }
            StartEvent::Dismissed => self.leave_start(window, cx),
        }
    }

    pub(super) fn run_in_window(
        &mut self,
        command: WindowCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            WindowCommand::FindInProject => self.find_in_project(window, cx),
            WindowCommand::ShowCommands => self.show_palette(COMMANDS, window, cx),
            WindowCommand::ShowCharacterStyles => self.offer_character_styles(window, cx),
            WindowCommand::ShowBoxStyles => self.offer_box_styles(window, cx),
            WindowCommand::EditBlockStyles => self.edit_block_styles(window, cx),
            WindowCommand::CreateRevision => self.create_revision(window, cx),
            WindowCommand::ShowRevisions => self.show_revisions_at_caret(window, cx),
            WindowCommand::SaveVersion => self.save_version(window, cx),
            WindowCommand::OfferVersions => self.offer_versions(window, cx),
            WindowCommand::ShowExtensionBlocks => self.offer_extension_blocks(window, cx),
            WindowCommand::ShowBoxColors => self.offer_box_colors(window, cx),
            WindowCommand::ShowHeadings => self.show_palette(HEADINGS, window, cx),
            WindowCommand::ShowChapters => self.show_palette(CHAPTERS, window, cx),
            WindowCommand::ShowStart => self.show_start(window, cx),
            WindowCommand::ShowProjects => self.offer_projects(window, cx),
            WindowCommand::EditKeys => self.edit_keys(window, cx),
            WindowCommand::EditMappings => self.edit_mappings(window, cx),
            WindowCommand::ExportPreferences => {
                self.project
                    .update(cx, |project, cx| project.export_preferences(window, cx));
            }
            WindowCommand::ImportPreferences => {
                self.project
                    .update(cx, |project, cx| project.import_preferences(window, cx));
            }
            WindowCommand::Search(command) => self.run_search_command(command, window, cx),
            WindowCommand::CreateProject => {
                self.show_start(window, cx);
                self.start
                    .update(cx, |start, cx| start.focus_name(window, cx));
            }
            WindowCommand::RenameChapter => {
                if let Some(path) = self.chapter_meant(window, cx) {
                    self.ask_for_name(path, window, cx);
                }
            }
            WindowCommand::SwitchQuiet => self.switch_quiet(window, cx),
            WindowCommand::Splits(command) => self.run_split(command, window, cx),
            WindowCommand::MoveSection(side) => self.move_section(side, window, cx),
            WindowCommand::MoveChapter(place) => self.step_chapter(place, window, cx),
            WindowCommand::StepPanel(panel, step) => self.step_panel(panel, step, window, cx),
            WindowCommand::ResetPanelWidths => {
                self.reset_panels(&SIDE_PANELS, window, cx);
            }
            WindowCommand::ShowDetails => self.show_details(window, cx),
            WindowCommand::ShowLanguages(of) => self.offer_languages(of, window, cx),
            WindowCommand::OfferCorrections => self.offer_corrections(window, cx),
            WindowCommand::AddWord(list) => self.add_word(list, cx),
            WindowCommand::ShowUnknownWords => self.offer_unknown_words(window, cx),
            WindowCommand::ShowAddedWords => self.offer_added_words(window, cx),
            WindowCommand::SaveTemplate => {
                self.project
                    .update(cx, |project, cx| project.save_template(window, cx));
            }
            WindowCommand::ApplyTemplate => {
                self.accept_typed_settings(window, cx);
                self.project
                    .update(cx, |project, cx| project.apply_template(window, cx));
            }
            WindowCommand::ShowPreferences => self.show_preferences(Topic::Appearance, window, cx),
            WindowCommand::ShowKeys => self.show_preferences(Topic::Keys, window, cx),
            WindowCommand::ShowExtensions => self.show_preferences(Topic::Extensions, window, cx),
            WindowCommand::ShowAbout => self.show_about(window, cx),
            WindowCommand::CheckForUpdates => self.check_for_updates(window, cx),
            WindowCommand::OpenWebsite => cx.open_url(WEBSITE),
            WindowCommand::Export(scope) => self.show_export(scope, window, cx),
            WindowCommand::Print => self.print(window, cx),
            WindowCommand::DuplicateChapter => {
                if let Some(path) = self.chapter_meant(window, cx) {
                    self.project.update(cx, |project, cx| {
                        project.duplicate_chapter(path, window, cx);
                    });
                }
            }
            WindowCommand::DeleteChapter => {
                if let Some(path) = self.chapter_meant(window, cx) {
                    self.ask_to_delete(&path, window, cx);
                }
            }
            WindowCommand::SwitchTheme => {
                let is_dark = Theme::of(cx).is_dark;
                self.choose_theme(
                    if is_dark {
                        LightOrDark::Light
                    } else {
                        LightOrDark::Dark
                    },
                    cx,
                );
            }
            WindowCommand::ThemeOfSystem => self.choose_theme(LightOrDark::System, cx),
            WindowCommand::Turn(switch) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.flip(switch);
                }
                self.wear_settings(cx);
                self.wear_size(window, cx);
                self.settings_follow_text(window, cx);
                match switch {
                    Switch::Vim | Switch::VimExtension => {
                        self.restart_vim(window, cx);
                        self.show_recent(cx);
                    }
                    Switch::WelcomeScreen => self.show_recent(cx),
                    Switch::TagsExtension => self.tags_follow(cx),
                    Switch::TtrpgExtension => self
                        .project
                        .update(cx, |project, cx| project.read_extensions(cx)),
                    _ => {}
                }
            }
            WindowCommand::ChoosePalette(id) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_palette(id);
                }
                self.wear_settings(cx);
            }
            WindowCommand::ChooseAccent(id) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_accent(id);
                }
                self.wear_settings(cx);
            }
            WindowCommand::MixAccent => {
                self.show_preferences(Topic::Appearance, window, cx);
                let dialog = self.dialog.as_ref().map(|dialog| &dialog.question);
                if let Some(Question::Preferences(dialog)) = dialog {
                    dialog.update(cx, |dialog, cx| dialog.mix_accent(window, cx));
                }
            }
            WindowCommand::ChooseFont => {
                self.show_preferences(Topic::Appearance, window, cx);
                let dialog = self.dialog.as_ref().map(|dialog| &dialog.question);
                if let Some(Question::Preferences(dialog)) = dialog {
                    dialog.update(cx, |dialog, cx| dialog.offer_fonts(window, cx));
                }
            }
            WindowCommand::ColorCursor(CursorColor::Own) => {
                self.show_preferences(Topic::Editing, window, cx);
                let dialog = self.dialog.as_ref().map(|dialog| &dialog.question);
                if let Some(Question::Preferences(dialog)) = dialog {
                    dialog.update(cx, |dialog, cx| dialog.mix_cursor(window, cx));
                }
            }
            WindowCommand::ColorCursor(color) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_cursor_color(color);
                }
                self.wear_settings(cx);
            }
            WindowCommand::ShapeCursor(shape) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_cursor_shape(shape);
                }
                self.wear_settings(cx);
            }
            WindowCommand::ThickenCursor(thickness) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_cursor_thickness(thickness);
                }
                self.wear_settings(cx);
            }
            WindowCommand::ChooseSize(size) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_interface_size(size);
                }
                self.wear_size(window, cx);
            }
            WindowCommand::ChooseStyle(style) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_interface_style(style);
                }
                self.wear_settings(cx);
            }
            WindowCommand::ChooseBackground(background) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_window_background(background);
                }
                self.wear_settings(cx);
            }
            WindowCommand::ChooseTransparency(transparency) => {
                if let Some(settings) = self.project.read(cx).settings() {
                    settings.set_transparency(transparency);
                }
                self.wear_settings(cx);
            }
            WindowCommand::OpenMenus => self.open_menu(MenuPlace::Bar(0), window, cx),
            WindowCommand::Choose(contents) => self.open_tool(contents, window, cx),
            WindowCommand::SwitchMoreTools => {
                self.tools.switch_more();
                cx.notify();
            }
            WindowCommand::EditStyles => self.show_styles_at_caret(window, cx),
            WindowCommand::EditBoxStyles => self.show_box_styles(window, cx),
            WindowCommand::ShowTab(tab) => self.show_settings_of(tab, window, cx),
            WindowCommand::ShowTable(place) => self.show_table_settings(place, window, cx),
            WindowCommand::AskForSize(purpose) => self.ask_for_size(purpose, window, cx),
            WindowCommand::SwitchChapters => self.switch_chapters(window, cx),
            WindowCommand::SwitchOutline => self.switch_outline(window, cx),
            WindowCommand::GoToOutline => self.go_to_outline(window, cx),
            WindowCommand::SwitchMinimap => self.switch_side_tab(SideTab::Minimap, window, cx),
            WindowCommand::SwitchLinks => self.switch_side_tab(SideTab::Links, window, cx),
            WindowCommand::GoToLinks => self.go_to_links(window, cx),
            WindowCommand::StepThroughPlaces(direction) => {
                self.step_through_places(direction, window, cx);
            }
            WindowCommand::GoToMinimap => self.go_to_minimap(window, cx),
            WindowCommand::UpdateStyle => self.update_style(self.style_at_caret(cx), window, cx),
            WindowCommand::ResetStyle => self.reset_style(self.style_at_caret(cx), cx),
            WindowCommand::SwitchSettings => self.switch_settings(window, cx),
            WindowCommand::ZoomIn => self.step_zoom(ZoomStep::In, window, cx),
            WindowCommand::ZoomOut => self.step_zoom(ZoomStep::Out, window, cx),
            WindowCommand::ActualSize => self.choose_zoom(1.0, window, cx),
            WindowCommand::FitWidth => {
                if let Some(view) = self.view(cx) {
                    let zoom = view.update(cx, |view, cx| view.fit_width_or_go_back(window, cx));
                    self.choose_zoom(zoom.0, window, cx);
                }
            }
            WindowCommand::CentrePages => {
                if let Some(view) = self.view(cx) {
                    view.update(cx, |view, cx| view.centre_pages(window, cx));
                }
            }
            WindowCommand::Minimize => window.minimize_window(),
            WindowCommand::Maximize => window.zoom_window(),
            _ => self.project.update(cx, |project, cx| {
                run_in_project(project, command, window, cx)
            }),
        }
    }

    fn choose_theme(&self, choice: LightOrDark, cx: &mut Context<Self>) {
        if let Some(settings) = self.project.read(cx).settings() {
            settings.set_light_or_dark(choice);
        }
        self.wear_settings(cx);
    }

    fn can_run_in_window(&self, command: WindowCommand, needs: Condition, cx: &App) -> bool {
        let project = self.project.read(cx);
        let chapters = project.chapters().len();
        let can_change_pages = project.can_change_look() && project.current().is_some();
        match (command, needs) {
            (WindowCommand::Search(command), _) => self.can_search(command, cx),
            (WindowCommand::SwitchPageless, _) => can_change_pages,
            (WindowCommand::SwitchFootnotes, _) => {
                can_change_pages && !project.page_setup().pageless
            }
            (WindowCommand::ResetPageSetup, _) => {
                can_change_pages && *project.page_setup() != PageSetup::default()
            }
            (WindowCommand::StepPanel(panel, step), _) => self.can_step_panel(panel, step, cx),
            (WindowCommand::ResetPanelWidths, _) => project.settings().is_some_and(|kept| {
                SIDE_PANELS
                    .into_iter()
                    .any(|panel| kept.has_own_panel_width(panel))
            }),
            (WindowCommand::MoveSection(side), _) => self.can_move_section(side, cx),
            (WindowCommand::MoveChapter(place), _) => self.can_step_chapter(place, cx),
            (WindowCommand::Splits(command), _) => {
                !self.is_start_shown(cx) && project.can_run_split(command)
            }
            (
                WindowCommand::NewChapter
                | WindowCommand::NewContents
                | WindowCommand::ImportChapters,
                _,
            ) => project.folder().is_some(),
            (
                WindowCommand::ShowLanguages(LanguageOf::Project)
                | WindowCommand::SaveTemplate
                | WindowCommand::ApplyTemplate,
                _,
            ) => project.can_change_look() && !self.is_start_shown(cx),
            (WindowCommand::Chapter(number), _) => number < chapters,
            (WindowCommand::Turn(Switch::MenuBar | Switch::Toolbar | Switch::StatusBar), _) => {
                !self.is_quiet()
            }
            (WindowCommand::ChooseBackground(background), _) => {
                background == WindowBackground::Solid
                    || !ColorScheme::chosen(project.settings()).is_high_contrast
                        && backdrops(cx).offers(background, cx)
            }
            (WindowCommand::ChooseTransparency(_), _) => {
                Theme::of(cx).window == WindowBackground::Translucent
            }
            (WindowCommand::OpenMenus, _) => !self.is_quiet() && self.is_shown(Switch::MenuBar, cx),
            (WindowCommand::SwitchMoreTools, _) => {
                self.is_toolbar_shown(cx) && self.tools.has_hidden_tools()
            }
            (
                WindowCommand::AskForSize(_)
                | WindowCommand::ShowTable(_)
                | WindowCommand::ShowCharacterStyles
                | WindowCommand::ShowBoxStyles
                | WindowCommand::ShowBoxColors,
                _,
            ) => {
                let view = self.view(cx).filter(|_| !self.is_start_shown(cx));
                view.is_some_and(|view| view.read(cx).page().meets(needs))
            }
            (
                WindowCommand::EditStyles
                | WindowCommand::EditBoxStyles
                | WindowCommand::EditBlockStyles,
                _,
            ) => project.can_change_look() && !self.is_start_shown(cx),
            (WindowCommand::UpdateStyle, _) => {
                project.can_change_look() && project.current().is_some()
            }
            (WindowCommand::ResetStyle, _) => {
                let style = self.style_at_caret(cx);
                project.can_change_look()
                    && project.current().is_some()
                    && is_changed(project, style)
            }
            (
                WindowCommand::SwitchSettings
                | WindowCommand::SwitchChapters
                | WindowCommand::SwitchOutline
                | WindowCommand::GoToOutline
                | WindowCommand::SwitchMinimap
                | WindowCommand::GoToMinimap
                | WindowCommand::SwitchLinks
                | WindowCommand::GoToLinks,
                _,
            ) => !self.is_start_shown(cx),
            (
                WindowCommand::RenameChapter
                | WindowCommand::DuplicateChapter
                | WindowCommand::DeleteChapter,
                _,
            ) => project.current().is_some() || self.side.has_target(),
            (WindowCommand::OfferCorrections, _) => self.checks_spelling(cx),
            (WindowCommand::StepThroughPlaces(direction), _) => {
                self.can_step_through_places(direction, cx)
            }
            (WindowCommand::AddWord(list), _) => {
                let has_place = list == WordList::Personal || project.can_change_look();
                has_place && self.unknown_word(cx).is_some()
            }
            (WindowCommand::ZoomIn, _) => self.worn::<Zoom>(cx).0 < LARGEST_ZOOM,
            (WindowCommand::ZoomOut, _) => self.worn::<Zoom>(cx).0 > SMALLEST_ZOOM,
            (_, Condition::HasVim) => self.offers_vim(cx),
            (WindowCommand::ShowRevisions | WindowCommand::SaveVersion, _) => {
                self.has_revisions(cx)
            }
            (WindowCommand::OfferVersions, _) => self.has_versions(cx),
            (WindowCommand::ShowTab(tab), _) => {
                !self.is_start_shown(cx) && self.offers_tab(tab, cx)
            }
            (_, Condition::HasReview) => self.offers_review(cx),
            (_, Condition::HasRevisions) => self.offers_revisions(cx),
            (_, Condition::HasTtrpg) => self.offers_ttrpg(cx),
            (_, Condition::HasTags) => self.offers_tags(cx),
            (WindowCommand::ShowExtensionBlocks, _) => {
                let view = self.view(cx).filter(|_| self.has_extension_blocks(cx));
                view.is_some_and(|view| {
                    let page = view.read(cx).page();
                    page.meets(Condition::InExtensionBlock) || page.meets(Condition::CanHoldTable)
                })
            }
            (_, Condition::HasExtensionBlocks) => self.has_extension_blocks(cx),
            (_, Condition::HasDarkPages) => self.has_dark_pages(cx),
            (_, Condition::HasPages) => {
                project.current().is_some() && !project.page_setup().pageless
            }
            (_, Condition::HasChapter) => project.current().is_some(),
            (_, Condition::HasChapters) => chapters > 0,
            _ => true,
        }
    }

    pub(super) fn has_dark_pages(&self, cx: &App) -> bool {
        let project = self.project.read(cx);
        Theme::of(cx).is_dark && project.current().is_some() && !project.page_setup().pageless
    }

    pub(super) fn style_at_caret(&self, cx: &App) -> StyleRef {
        self.view(cx)
            .map(|view| view.read(cx).page().displayed_style())
            .unwrap_or_default()
    }

    fn styles_at_caret(&self, cx: &App) -> String {
        let project = self.project.read(cx);
        let paragraph = name_of_style(project, self.style_at_caret(cx));
        let of_words = self
            .view(cx)
            .map(|view| view.read(cx).page().character_style());
        match of_words {
            Some(Shared::Every(style)) => {
                format!("{paragraph} · {}", name_of_character_style(project, style))
            }
            _ => paragraph,
        }
    }

    pub(super) fn update_style(
        &mut self,
        style: StyleRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let page = view.read(cx).page();
        if page.composed_text().is_some() {
            return;
        }
        let Some(look) = page.selected_look() else {
            return;
        };
        self.project.update(cx, |project, cx| {
            project.change_styles(
                |styles| {
                    styles.paragraphs.set_look(style, &look);
                },
                cx,
            );
        });
        view.update(cx, |view, cx| {
            view.format(window, cx, |page| page.adopt_style(style));
        });
    }

    fn reset_style(&mut self, style: StyleRef, cx: &mut Context<Self>) {
        self.project.update(cx, |project, cx| {
            project.change_styles(
                |styles| {
                    styles
                        .paragraphs
                        .set_changes(style, ParagraphChanges::default());
                },
                cx,
            );
        });
    }

    fn empty_state(&self, folder: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let labelled = |text: &str, command: &str| {
            let keys = cx.global::<Keys>().shown_for(command);
            format!("{text}  {keys}").trim_end().to_owned()
        };
        let labels = [
            labelled("New chapter", "workspace.newChapter"),
            labelled("Projects", "workspace.switchProject"),
        ];
        let commands = [WindowCommand::NewChapter, WindowCommand::ShowProjects];
        let mut buttons = Vec::new();
        for (index, label) in labels.into_iter().enumerate() {
            let command = commands[index];
            let run = cx.listener(move |main: &mut Self, _: &ClickEvent, window, cx| {
                main.run_in_window(command, window, cx);
            });
            let focus = &self.empty_buttons[index];
            buttons.push(button(("empty", index), label, focus, cx).on_click(run));
        }
        let advice = format!("Pick a chapter in {folder}, or start a new one.");
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(space(14.0))
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .child("No chapter open"),
            )
            .child(div().text_color(theme.muted).child(advice))
            .child(div().flex().gap(space(8.0)).children(buttons))
            .into_any_element()
    }

    fn content(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if self.is_start_shown(cx) {
            return self.start.clone().into_any_element();
        }
        if self.is_divided(cx) {
            return self.splits(window, cx);
        }
        if let Some(view) = self.view(cx) {
            return view.into_any_element();
        }
        let project = self.project.read(cx);
        match project.folder().map(title).filter(|_| !project.is_busy()) {
            Some(folder) => self.empty_state(&folder, cx),
            None => div().into_any_element(),
        }
    }

    fn between_panels(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let content = self.content(window, cx);
        if !theme.is_see_through() {
            return content;
        }
        let (left, right) = if self.is_start_shown(cx) {
            (0.0, 0.0)
        } else {
            (
                self.panel_width(SidePanel::Chapters, window, cx),
                self.panel_width(SidePanel::Settings, window, cx),
            )
        };
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(left))
            .right(px(right))
            .overflow_hidden()
            .bg(theme.background)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(-left))
                    .right(px(-right))
                    .child(content),
            )
            .into_any_element()
    }

    fn is_toolbar_shown(&self, cx: &App) -> bool {
        !self.is_quiet() && self.is_shown(Switch::Toolbar, cx)
    }

    pub(super) fn is_shown(&self, switch: Switch, cx: &App) -> bool {
        let settings = self.project.read(cx).settings();
        settings.is_none_or(|settings| settings.is_on(switch))
    }

    pub(super) fn is_on(&self, command: &Command, cx: &App) -> bool {
        let project = self.project.read(cx);
        let setup = project.page_setup();
        match WindowCommand::called(command.id) {
            Some(WindowCommand::Turn(Switch::WhitePages)) => !self.is_shown(Switch::WhitePages, cx),
            Some(WindowCommand::Turn(switch)) => self.is_shown(switch, cx),
            Some(WindowCommand::Search(command)) => self.is_search_option_on(command),
            Some(WindowCommand::SwitchPageless) => setup.pageless,
            Some(WindowCommand::SwitchFootnotes) => setup.note_place == NotePlace::FootOfPage,
            Some(WindowCommand::ChoosePalette(id)) => {
                ColorScheme::chosen(project.settings()).id == id
            }
            Some(WindowCommand::ChooseAccent(id)) => {
                let chosen = Accent::chosen(project.settings());
                chosen.map_or(ACCENT_OF_SCHEME, |accent| accent.id) == id
            }
            Some(WindowCommand::MixAccent) => {
                Accent::chosen(project.settings()).is_some_and(|accent| accent.id == OWN_ACCENT)
            }
            Some(WindowCommand::ShapeCursor(shape)) => {
                let chosen = project.settings().map(ComputerSettings::cursor_shape);
                chosen.unwrap_or_default() == shape
            }
            Some(WindowCommand::ThickenCursor(thickness)) => {
                let chosen = project.settings().map(ComputerSettings::cursor_thickness);
                chosen.unwrap_or_default() == thickness
            }
            Some(WindowCommand::ColorCursor(color)) => {
                let chosen = project.settings().map(ComputerSettings::cursor_color);
                chosen.unwrap_or_default() == color
            }
            Some(WindowCommand::ChooseSize(size)) => {
                let chosen = project.settings().map(ComputerSettings::interface_size);
                chosen.unwrap_or_default() == size
            }
            Some(WindowCommand::ChooseStyle(style)) => {
                let chosen = project.settings().map(ComputerSettings::interface_style);
                chosen.unwrap_or_default() == style
            }
            Some(WindowCommand::ChooseBackground(background)) => Theme::of(cx).window == background,
            Some(WindowCommand::ChooseTransparency(transparency)) => {
                let chosen = project.settings().map(ComputerSettings::transparency);
                chosen.unwrap_or_default() == transparency
            }
            Some(WindowCommand::ShowBoxStyles) => self
                .view(cx)
                .is_some_and(|view| view.read(cx).page().meets(Condition::InBox)),
            Some(WindowCommand::ShowExtensionBlocks) => self
                .view(cx)
                .is_some_and(|view| view.read(cx).page().block_type().is_some()),
            Some(WindowCommand::SwitchTheme) => Theme::of(cx).is_dark,
            Some(WindowCommand::ThemeOfSystem) => project
                .settings()
                .is_none_or(|settings| settings.light_or_dark() == LightOrDark::System),
            Some(WindowCommand::SwitchMoreTools) => self.tools.shows_more(),
            Some(WindowCommand::SwitchSettings) => self.settings.is_some(),
            Some(WindowCommand::ShowTab(tab)) => self.shows_settings_of(tab),
            Some(WindowCommand::ShowTable(TablePlace::Size)) => self.shows_table_settings(),
            Some(WindowCommand::SwitchQuiet) => self.is_quiet(),
            Some(WindowCommand::SwitchChapters) => self.side.shows_chapters(),
            Some(WindowCommand::SwitchOutline) => self.side.shows_outline(),
            Some(WindowCommand::SwitchMinimap) => self.side.shows(SideTab::Minimap),
            Some(WindowCommand::SwitchLinks) => self.side.shows(SideTab::Links),
            Some(_) => false,
            None => EditorCommand::called(command.id)
                .zip(self.view(cx))
                .is_some_and(|(command, view)| match command {
                    EditorCommand::Change(ChangeCommand::Track) => {
                        view.read(cx).page().tracks_changes()
                    }
                    EditorCommand::Change(ChangeCommand::Show) => {
                        view.read(cx).page().shows_accepted()
                    }
                    EditorCommand::Box(command) => view.read(cx).page().is_on_in_box(command),
                    EditorCommand::Contents(ContentsCommand::PageNumbers) => {
                        let values = view.read(cx).page().contents_values();
                        values.is_some_and(|values| values.page_numbers)
                    }
                    EditorCommand::Contents(ContentsCommand::ChapterTitles) => {
                        let values = view.read(cx).page().contents_values();
                        values.is_some_and(|values| values.chapter_titles)
                    }
                    EditorCommand::Contents(ContentsCommand::Project) => {
                        let values = view.read(cx).page().contents_values();
                        values.is_some_and(|values| values.of_project)
                    }
                    EditorCommand::Image(command) => view.read(cx).page().is_on_on_image(command),
                    EditorCommand::List(command) => view.read(cx).page().is_on_in_list(command),
                    EditorCommand::Table(command) => view.read(cx).page().is_on_in_table(command),
                    _ => self.tools.formatting(view.read(cx)).is_on(command),
                }),
        }
    }

    fn press_side_button(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let command = Command::find(id).filter(|command| self.can_run(command, cx));
        if let Some(command) = command.filter(|_| self.dialog.is_none()) {
            self.run_command(command, window, cx);
        }
    }

    fn run_asked(&mut self, asked: &Run, window: &mut Window, cx: &mut Context<Self>) {
        let command = LocalCommand::find(&asked.command);
        if let Some(command) = command.filter(|command| self.can_run(command, cx)) {
            self.run_command(command, window, cx);
        }
    }

    fn status(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let project = self.project.read(cx);
        let is_wanted = self.is_shown(Switch::StatusBar, cx) && !self.is_quiet();
        let chapter = project.current().filter(|_| is_wanted)?.clone();
        let words = self.words.read(cx).text();
        let of_chapter = self.view(cx).and_then(|view| {
            let language = view.read(cx).page().document().language();
            language.map(ToOwned::to_owned)
        });
        let of_project = || project.can_change_look().then(|| project.language(cx));
        let language = of_chapter.or_else(of_project);
        let exporting = project.export_status();
        let has_room = room_in(window).width > px(ROOM_FOR_LANGUAGE);
        (!self.is_start_shown(cx)).then(|| {
            let told = Told {
                vim: self.vim_status(cx),
                styles: self.styles_at_caret(cx),
                extensions: self.extensions.read(cx).statuses(),
                words,
                language: language.filter(|_| has_room),
                exporting,
            };
            status_bar(&chapter, told, cx).into_any_element()
        })
    }
}

fn run_in_project(
    project: &mut Project,
    command: WindowCommand,
    window: &mut Window,
    cx: &mut Context<Project>,
) {
    match command {
        WindowCommand::Quit => {
            project.finish(window, cx);
            OpenProjects::finish_others(cx.entity_id(), cx);
        }
        WindowCommand::OpenFolder => project.choose_folder(window, cx),
        WindowCommand::OpenProjectFile => project.choose_project_file(window, cx),
        WindowCommand::OpenSample => project.open_sample(window, cx),
        WindowCommand::ImportProject => {
            let _ = project.choose_files_for_new_project("", window, cx);
        }
        WindowCommand::ImportVault => {
            let _ = project.choose_vault("", window, cx);
        }
        WindowCommand::NewChapter => project.create_chapter(window, cx),
        WindowCommand::NewContents => project.create_contents(window, cx),
        WindowCommand::ImportChapters => project.choose_chapters_to_import(window, cx),
        WindowCommand::CloseChapter => project.close_current(window, cx),
        WindowCommand::NextChapter => project.step(true, window, cx),
        WindowCommand::PreviousChapter => project.step(false, window, cx),
        WindowCommand::Chapter(number) => project.open_number(number, window, cx),
        WindowCommand::LastChapter => project.open_number(usize::MAX, window, cx),
        WindowCommand::SaveNow => project.save_now(cx),
        WindowCommand::SaveCopy => project.save_copy(window, cx),
        WindowCommand::SwitchPageless => {
            project.change_page_setup(|setup| setup.pageless = !setup.pageless, cx);
        }
        WindowCommand::SwitchFootnotes => project.change_page_setup(
            |setup| {
                setup.note_place = match setup.note_place {
                    NotePlace::EndOfChapter => NotePlace::FootOfPage,
                    NotePlace::FootOfPage => NotePlace::EndOfChapter,
                }
            },
            cx,
        ),
        WindowCommand::ResetPageSetup => {
            project.change_page_setup(|setup| *setup = PageSetup::default(), cx);
        }
        _ => {}
    }
}

fn is_changed(project: &Project, style: StyleRef) -> bool {
    let changes = project.styles().paragraphs.changes(style);
    changes.is_some_and(|changes| !changes.is_empty())
}

fn is_in_text_field(window: &Window) -> bool {
    let places = window.context_stack();
    places.iter().any(|place| place.contains(TEXT_FIELD))
}

impl CommandHost for MainWindow {
    fn key_focus(&self, window: &Window, cx: &App) -> Focus {
        if self.dialog.is_some() || self.menu.is_some() || self.tools.is_open() {
            Focus::Dialog
        } else if self.is_text_focused(window, cx) {
            Focus::Document
        } else if self.is_find_bar_focused(window, cx) {
            Focus::FindBar
        } else if self.is_writing_comment(window, cx) {
            Focus::Comment
        } else if is_in_text_field(window) {
            Focus::TextField
        } else {
            Focus::Panel
        }
    }

    fn can_run(&self, command: &Command, cx: &App) -> bool {
        match WindowCommand::called(command.id) {
            Some(known) => self.can_run_in_window(known, command.needs, cx),
            None => {
                let is_for_the_outline =
                    command.needs == Condition::CanMoveParagraph && self.side.means_a_heading();
                let view = self.view(cx).filter(|_| !self.is_start_shown(cx));
                !is_for_the_outline && view.is_some_and(|view| view.read(cx).can_run(command, cx))
            }
        }
    }

    fn run_own_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.run_own(id, window, cx)
    }

    fn note_command(&mut self, id: &str) {
        self.vim.note_command(id);
    }

    fn press_in_vim(
        &mut self,
        press: &KeyPress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_escape = press.key == Key::Named(Named::Escape);
        let closes_looks = is_escape
            && self
                .view(cx)
                .is_some_and(|view| view.update(cx, |view, cx| view.close_paste_looks(window, cx)));
        closes_looks
            || (is_escape
                && self
                    .view(cx)
                    .is_some_and(|view| view.update(cx, |view, cx| view.leave_accepted_view(cx))))
            || (is_escape && self.leave_footnote_in_vim(window, cx))
            || self.feed_vim(press, window, cx)
    }

    fn run_command(
        &mut self,
        command: &'static Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (WindowCommand::called(command.id), self.view(cx)) {
            (Some(known), _) => self.run_in_window(known, window, cx),
            (None, Some(view)) => {
                view.update(cx, |view, cx| view.run_command(command, window, cx));
            }
            (None, None) => {}
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        if self.worn_background != theme.window {
            self.worn_background = theme.window;
            window.set_background_appearance(backdrop_of(theme.window));
        }
        let is_toolbar_shown = self.is_toolbar_shown(cx);
        let tools = is_toolbar_shown.then(|| self.toolbar(window, cx)).flatten();
        let keys = cx.global::<Keys>().shown_for(SHOW_COMMANDS);
        let has_room_for_keys = room_in(window).width >= px(ROOM_FOR_KEYS_IN_THE_BAR);
        let commands_text = if has_room_for_keys {
            format!("Commands  {keys}")
        } else {
            "Commands".to_owned()
        };
        let commands = div()
            .id("commands")
            .debug_selector(|| "commands".into())
            .role(Role::Button)
            .aria_label("Commands")
            .aria_keyshortcuts(keys.clone())
            .occlude()
            .flex_none()
            .mr(px(8.0))
            .px(px(8.0))
            .rounded(theme.radius)
            .text_size(small_font_size())
            .text_color(theme.muted)
            .hover(|style| style.bg(theme.hover))
            .child(commands_text)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|main, _, window, cx| main.show_palette(COMMANDS, window, cx)));
        let menus = self.menu_titles(window, cx);
        let has_own_bar = has_own_title_bar(window, cx);
        let is_bar_shown = !self.is_quiet() && (has_own_bar || self.is_shown(Switch::MenuBar, cx));
        let title = if has_own_bar {
            centred_title(self.title(cx), cx)
        } else {
            div().flex_1().into_any_element()
        };
        let update = self.updating.as_ref().map(Updating::notice);
        let bar = TitleBar::new()
            .bg(theme.bar_fill())
            .h(px(row_height(TITLE_BAR_HEIGHT)))
            .window_controls(has_own_bar)
            .on_close_window(cx.listener(|main, _, window, cx| {
                main.may_close(window, cx);
            }))
            .child(menus)
            .child(title)
            .children(update.clone())
            .child(commands);
        let dialog = self.dialog.as_ref().map(|dialog| match &dialog.question {
            Question::Problem(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Name(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Details(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Palette(palette) => palette.clone().into_any_element(),
            Question::Styles(styles) => shaded(styles.clone()).into_any_element(),
            Question::BlockStyles(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Revisions(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Preferences(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Community(warning) => shaded(warning.clone()).into_any_element(),
            Question::About(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Export(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Vault(dialog) => shaded(dialog.clone()).into_any_element(),
            Question::Update(cover) => cover.clone().into_any_element(),
            Question::Size(picker) => picker.clone().into_any_element(),
            Question::Label(label) => label.clone().into_any_element(),
            Question::Search(search) => search.clone().into_any_element(),
        });
        let side_width = self.panel_width(SidePanel::Chapters, window, cx);
        let messages = div()
            .absolute()
            .bottom(px(16.0))
            .left(px(16.0 + side_width))
            .max_w(px(560.0))
            .flex()
            .flex_col()
            .items_start()
            .gap(space(8.0))
            .children(update.filter(|_| !is_bar_shown))
            .children(self.review_offer(cx))
            .child(self.messages.clone())
            .children(self.quiet_status(cx));
        let room = in_units(room_in(window).width);
        let find_bar = (!self.is_divided(cx))
            .then(|| self.find_bar(room, window, cx))
            .flatten();
        let content = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.between_panels(window, cx))
            .children(
                (!is_toolbar_shown)
                    .then(|| self.loose_tool(side_width))
                    .flatten(),
            )
            .child(messages)
            .children(self.sidebar(side_width, window, cx))
            .children(self.settings_panel(window, cx))
            .children(self.panel_grips(window, cx))
            .children(find_bar)
            .children(self.key_hints(window, cx));
        div()
            .id("window")
            .key_context(KEYS)
            .on_action(cx.listener(Self::run_asked))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|main, _, window, cx| main.press_side_button(BACK, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|main, _, window, cx| main.press_side_button(FORWARD, window, cx)),
            )
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.behind_bars())
            .text_size(font_size())
            .text_color(theme.text)
            .children(is_bar_shown.then_some(bar))
            .children(tools)
            .child(content)
            .children(self.status(window, cx))
            .children(self.chapter_menu())
            .children(self.heading_menu())
            .children(self.text_menu())
            .children(self.text_tip(cx))
            .children(dialog)
    }
}
