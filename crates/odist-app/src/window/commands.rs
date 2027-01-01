use super::languages::LanguageOf;
use super::panel_widths::PanelStep;
use super::search::SearchCommand;
use super::size_picker::SizeFor;
use super::spelling::WordList;
use crate::files::SplitCommand;
use odist_commands::{Contents, SettingsTab};
use odist_core::edit::Side;
use odist_vim::Direction as Way;
use odist_workspace::{
    CursorColor, CursorShape, CursorThickness, Direction, ExportScope, InterfaceSize,
    InterfaceStyle, Place, Resize, SidePanel, SplitDirection, Switch, Transparency,
    WindowBackground,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TablePlace {
    Size,
    Style,
    Borders,
    Formula,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCommand {
    Quit,
    ShowCommands,
    FindInProject,
    ShowHeadings,
    ShowChapters,
    ShowCharacterStyles,
    ShowBoxStyles,
    ShowBoxColors,
    ShowExtensionBlocks,
    EditBlockStyles,
    ShowStart,
    ShowProjects,
    EditKeys,
    EditMappings,
    CreateProject,
    OpenFolder,
    OpenProjectFile,
    OpenSample,
    ImportProject,
    ImportVault,
    NewChapter,
    NewContents,
    ImportChapters,
    RenameChapter,
    DuplicateChapter,
    ShowDetails,
    ShowLanguages(LanguageOf),
    OfferCorrections,
    AddWord(WordList),
    ShowAddedWords,
    ShowUnknownWords,
    SaveTemplate,
    ApplyTemplate,
    ShowPreferences,
    ExportPreferences,
    ImportPreferences,
    ShowAbout,
    ShowExtensions,
    ShowKeys,
    CheckForUpdates,
    OpenWebsite,
    Export(ExportScope),
    Print,
    MoveSection(Side),
    MoveChapter(Place),
    Splits(SplitCommand),
    DeleteChapter,
    CloseChapter,
    NextChapter,
    PreviousChapter,
    Chapter(usize),
    LastChapter,
    SaveNow,
    SaveCopy,
    SwitchTheme,
    ThemeOfSystem,
    ChoosePalette(&'static str),
    ChooseAccent(&'static str),
    MixAccent,
    ChooseSize(InterfaceSize),
    ChooseFont,
    ShapeCursor(CursorShape),
    ThickenCursor(CursorThickness),
    ColorCursor(CursorColor),
    ChooseStyle(InterfaceStyle),
    ChooseBackground(WindowBackground),
    ChooseTransparency(Transparency),
    Turn(Switch),
    Search(SearchCommand),
    OpenMenus,
    Choose(Contents),
    SwitchMoreTools,
    SwitchSettings,
    SwitchChapters,
    SwitchOutline,
    SwitchMinimap,
    SwitchLinks,
    SwitchQuiet,
    GoToOutline,
    GoToMinimap,
    GoToLinks,
    StepThroughPlaces(Way),
    StepPanel(SidePanel, PanelStep),
    ResetPanelWidths,
    CreateRevision,
    ShowRevisions,
    SaveVersion,
    OfferVersions,
    EditStyles,
    EditBoxStyles,
    AskForSize(SizeFor),
    ShowTable(TablePlace),
    ShowTab(SettingsTab),
    UpdateStyle,
    ResetStyle,
    SwitchPageless,
    SwitchFootnotes,
    ResetPageSetup,
    ZoomIn,
    ZoomOut,
    ActualSize,
    FitWidth,
    CentrePages,
    Minimize,
    Maximize,
}

const COMMANDS: [(&str, WindowCommand); 226] = [
    ("palette.commands", WindowCommand::ShowCommands),
    ("editor.findInProject", WindowCommand::FindInProject),
    ("palette.headings", WindowCommand::ShowHeadings),
    ("palette.navigate", WindowCommand::ShowChapters),
    (
        "editor.character.choose",
        WindowCommand::ShowCharacterStyles,
    ),
    ("editor.callout.choose", WindowCommand::ShowBoxStyles),
    ("editor.callout.color", WindowCommand::ShowBoxColors),
    (
        "editor.extensionBlock.styles",
        WindowCommand::EditBlockStyles,
    ),
    (
        "editor.extensionBlock.insert",
        WindowCommand::ShowExtensionBlocks,
    ),
    ("app.quit", WindowCommand::Quit),
    ("app.welcome", WindowCommand::ShowStart),
    ("app.preferences", WindowCommand::ShowPreferences),
    ("app.preferences.export", WindowCommand::ExportPreferences),
    ("app.preferences.import", WindowCommand::ImportPreferences),
    ("app.about", WindowCommand::ShowAbout),
    ("app.extensions", WindowCommand::ShowExtensions),
    ("app.checkForUpdates", WindowCommand::CheckForUpdates),
    ("app.website", WindowCommand::OpenWebsite),
    ("app.keyBindings", WindowCommand::ShowKeys),
    ("app.keyBindings.file", WindowCommand::EditKeys),
    ("app.vimMappings", WindowCommand::EditMappings),
    ("workspace.switchProject", WindowCommand::ShowProjects),
    ("workspace.createProject", WindowCommand::CreateProject),
    ("workspace.openFolder", WindowCommand::OpenFolder),
    ("workspace.openProjectFile", WindowCommand::OpenProjectFile),
    ("workspace.importProject", WindowCommand::ImportProject),
    ("workspace.importVault", WindowCommand::ImportVault),
    ("workspace.openSample", WindowCommand::OpenSample),
    ("workspace.newChapter", WindowCommand::NewChapter),
    ("workspace.newContents", WindowCommand::NewContents),
    ("workspace.importChapter", WindowCommand::ImportChapters),
    (
        "workspace.exportChapter",
        WindowCommand::Export(ExportScope::Chapter),
    ),
    (
        "workspace.exportProject",
        WindowCommand::Export(ExportScope::Project),
    ),
    ("workspace.print", WindowCommand::Print),
    ("workspace.renameChapter", WindowCommand::RenameChapter),
    (
        "workspace.moveChapterUp",
        WindowCommand::MoveChapter(Place::Before),
    ),
    (
        "workspace.moveChapterDown",
        WindowCommand::MoveChapter(Place::After),
    ),
    (
        "workspace.duplicateChapter",
        WindowCommand::DuplicateChapter,
    ),
    (
        "workspace.language",
        WindowCommand::ShowLanguages(LanguageOf::Project),
    ),
    (
        "editor.language.chapter",
        WindowCommand::ShowLanguages(LanguageOf::Chapter),
    ),
    (
        "editor.language.text",
        WindowCommand::ShowLanguages(LanguageOf::Text),
    ),
    ("editor.spelling.suggest", WindowCommand::OfferCorrections),
    (
        "editor.spelling.addToProject",
        WindowCommand::AddWord(WordList::Project),
    ),
    (
        "editor.spelling.addToPersonal",
        WindowCommand::AddWord(WordList::Personal),
    ),
    ("editor.spelling.list", WindowCommand::ShowUnknownWords),
    ("editor.spelling.words", WindowCommand::ShowAddedWords),
    ("workspace.saveTemplate", WindowCommand::SaveTemplate),
    ("workspace.applyTemplate", WindowCommand::ApplyTemplate),
    ("workspace.chapterDetails", WindowCommand::ShowDetails),
    (
        "editor.section.moveUp",
        WindowCommand::MoveSection(Side::Before),
    ),
    (
        "editor.section.moveDown",
        WindowCommand::MoveSection(Side::After),
    ),
    (
        "view.split.right",
        WindowCommand::Splits(SplitCommand::Split(SplitDirection::Right)),
    ),
    (
        "view.split.down",
        WindowCommand::Splits(SplitCommand::Split(SplitDirection::Down)),
    ),
    ("view.split.next", WindowCommand::Splits(SplitCommand::Next)),
    (
        "view.split.previous",
        WindowCommand::Splits(SplitCommand::Previous),
    ),
    (
        "view.split.focusLeft",
        WindowCommand::Splits(SplitCommand::Focus(Direction::Left)),
    ),
    (
        "view.split.focusRight",
        WindowCommand::Splits(SplitCommand::Focus(Direction::Right)),
    ),
    (
        "view.split.focusUp",
        WindowCommand::Splits(SplitCommand::Focus(Direction::Up)),
    ),
    (
        "view.split.focusDown",
        WindowCommand::Splits(SplitCommand::Focus(Direction::Down)),
    ),
    (
        "view.split.wider",
        WindowCommand::Splits(SplitCommand::Resize(Resize::Wider)),
    ),
    (
        "view.split.narrower",
        WindowCommand::Splits(SplitCommand::Resize(Resize::Narrower)),
    ),
    (
        "view.split.taller",
        WindowCommand::Splits(SplitCommand::Resize(Resize::Taller)),
    ),
    (
        "view.split.shorter",
        WindowCommand::Splits(SplitCommand::Resize(Resize::Shorter)),
    ),
    (
        "view.split.equalize",
        WindowCommand::Splits(SplitCommand::Equalize),
    ),
    (
        "view.split.close",
        WindowCommand::Splits(SplitCommand::Close),
    ),
    (
        "view.split.only",
        WindowCommand::Splits(SplitCommand::CloseOthers),
    ),
    ("workspace.deleteChapter", WindowCommand::DeleteChapter),
    ("workspace.closeChapter", WindowCommand::CloseChapter),
    ("workspace.nextChapter", WindowCommand::NextChapter),
    ("workspace.previousChapter", WindowCommand::PreviousChapter),
    ("workspace.chapter1", WindowCommand::Chapter(0)),
    ("workspace.chapter2", WindowCommand::Chapter(1)),
    ("workspace.chapter3", WindowCommand::Chapter(2)),
    ("workspace.chapter4", WindowCommand::Chapter(3)),
    ("workspace.chapter5", WindowCommand::Chapter(4)),
    ("workspace.chapter6", WindowCommand::Chapter(5)),
    ("workspace.chapter7", WindowCommand::Chapter(6)),
    ("workspace.chapter8", WindowCommand::Chapter(7)),
    ("workspace.lastChapter", WindowCommand::LastChapter),
    ("document.checkpoint", WindowCommand::SaveNow),
    ("document.saveCopy", WindowCommand::SaveCopy),
    ("view.sidebar.toggle", WindowCommand::SwitchChapters),
    (
        "view.sidebar.wider",
        WindowCommand::StepPanel(SidePanel::Chapters, PanelStep::Wider),
    ),
    (
        "view.sidebar.narrower",
        WindowCommand::StepPanel(SidePanel::Chapters, PanelStep::Narrower),
    ),
    (
        "view.pageSetup.wider",
        WindowCommand::StepPanel(SidePanel::Settings, PanelStep::Wider),
    ),
    (
        "view.pageSetup.narrower",
        WindowCommand::StepPanel(SidePanel::Settings, PanelStep::Narrower),
    ),
    ("view.panels.resetWidths", WindowCommand::ResetPanelWidths),
    ("view.outline.toggle", WindowCommand::SwitchOutline),
    ("view.outline.focus", WindowCommand::GoToOutline),
    ("view.minimap.toggle", WindowCommand::SwitchMinimap),
    ("view.minimap.focus", WindowCommand::GoToMinimap),
    ("view.links.toggle", WindowCommand::SwitchLinks),
    ("view.links.focus", WindowCommand::GoToLinks),
    (
        "editor.place.back",
        WindowCommand::StepThroughPlaces(Way::Backward),
    ),
    (
        "editor.place.forward",
        WindowCommand::StepThroughPlaces(Way::Forward),
    ),
    ("view.theme.toggle", WindowCommand::SwitchTheme),
    ("view.theme.system", WindowCommand::ThemeOfSystem),
    (
        "view.palette.oxocarbon",
        WindowCommand::ChoosePalette("oxocarbon"),
    ),
    (
        "view.palette.naysayer",
        WindowCommand::ChoosePalette("naysayer"),
    ),
    ("view.palette.vague", WindowCommand::ChoosePalette("vague")),
    (
        "view.palette.catppuccin",
        WindowCommand::ChoosePalette("catppuccin"),
    ),
    (
        "view.palette.everforest",
        WindowCommand::ChoosePalette("everforest"),
    ),
    (
        "view.palette.kanagawa",
        WindowCommand::ChoosePalette("kanagawa"),
    ),
    (
        "view.palette.contrast",
        WindowCommand::ChoosePalette("contrast"),
    ),
    (
        "view.palette.warmcontrast",
        WindowCommand::ChoosePalette("warmcontrast"),
    ),
    ("view.accent.scheme", WindowCommand::ChooseAccent("scheme")),
    ("view.accent.blue", WindowCommand::ChooseAccent("blue")),
    ("view.accent.teal", WindowCommand::ChooseAccent("teal")),
    ("view.accent.green", WindowCommand::ChooseAccent("green")),
    ("view.accent.yellow", WindowCommand::ChooseAccent("yellow")),
    ("view.accent.orange", WindowCommand::ChooseAccent("orange")),
    ("view.accent.red", WindowCommand::ChooseAccent("red")),
    ("view.accent.pink", WindowCommand::ChooseAccent("pink")),
    ("view.accent.purple", WindowCommand::ChooseAccent("purple")),
    ("view.accent.own", WindowCommand::MixAccent),
    (
        "view.cursor.line",
        WindowCommand::ShapeCursor(CursorShape::Line),
    ),
    (
        "view.cursor.block",
        WindowCommand::ShapeCursor(CursorShape::Block),
    ),
    (
        "view.cursor.underline",
        WindowCommand::ShapeCursor(CursorShape::Underline),
    ),
    (
        "view.cursor.thin",
        WindowCommand::ThickenCursor(CursorThickness::Thin),
    ),
    (
        "view.cursor.normal",
        WindowCommand::ThickenCursor(CursorThickness::Normal),
    ),
    (
        "view.cursor.thick",
        WindowCommand::ThickenCursor(CursorThickness::Thick),
    ),
    (
        "view.cursor.accent",
        WindowCommand::ColorCursor(CursorColor::Accent),
    ),
    (
        "view.cursor.text",
        WindowCommand::ColorCursor(CursorColor::Text),
    ),
    (
        "view.cursor.own",
        WindowCommand::ColorCursor(CursorColor::Own),
    ),
    (
        "view.cursorBlinks.toggle",
        WindowCommand::Turn(Switch::CursorBlinks),
    ),
    ("view.interfaceFont", WindowCommand::ChooseFont),
    (
        "view.interfaceSize.small",
        WindowCommand::ChooseSize(InterfaceSize::Small),
    ),
    (
        "view.interfaceSize.normal",
        WindowCommand::ChooseSize(InterfaceSize::Normal),
    ),
    (
        "view.interfaceSize.large",
        WindowCommand::ChooseSize(InterfaceSize::Large),
    ),
    (
        "view.interfaceSize.veryLarge",
        WindowCommand::ChooseSize(InterfaceSize::VeryLarge),
    ),
    (
        "view.interfaceSize.largest",
        WindowCommand::ChooseSize(InterfaceSize::Largest),
    ),
    (
        "view.interfaceStyle.standard",
        WindowCommand::ChooseStyle(InterfaceStyle::Standard),
    ),
    (
        "view.interfaceStyle.blocky",
        WindowCommand::ChooseStyle(InterfaceStyle::Blocky),
    ),
    (
        "view.interfaceStyle.round",
        WindowCommand::ChooseStyle(InterfaceStyle::Round),
    ),
    (
        "view.background.solid",
        WindowCommand::ChooseBackground(WindowBackground::Solid),
    ),
    (
        "view.background.tinted",
        WindowCommand::ChooseBackground(WindowBackground::Tinted),
    ),
    (
        "view.background.translucent",
        WindowCommand::ChooseBackground(WindowBackground::Translucent),
    ),
    (
        "view.transparency.low",
        WindowCommand::ChooseTransparency(Transparency::Low),
    ),
    (
        "view.transparency.medium",
        WindowCommand::ChooseTransparency(Transparency::Medium),
    ),
    (
        "view.transparency.high",
        WindowCommand::ChooseTransparency(Transparency::High),
    ),
    (
        "view.transparency.highest",
        WindowCommand::ChooseTransparency(Transparency::Highest),
    ),
    ("view.compact.toggle", WindowCommand::Turn(Switch::Compact)),
    ("view.toolbar.toggle", WindowCommand::Turn(Switch::Toolbar)),
    ("view.palette.odist", WindowCommand::ChoosePalette("odist")),
    (
        "view.palette.steelblue",
        WindowCommand::ChoosePalette("steelblue"),
    ),
    (
        "view.palette.sapphire",
        WindowCommand::ChoosePalette("sapphire"),
    ),
    (
        "view.strongBorders.toggle",
        WindowCommand::Turn(Switch::StrongBorders),
    ),
    (
        "view.metallicColors.toggle",
        WindowCommand::Turn(Switch::MetallicColors),
    ),
    ("view.palette.nord", WindowCommand::ChoosePalette("nord")),
    (
        "view.palette.solarized",
        WindowCommand::ChoosePalette("solarized"),
    ),
    (
        "view.palette.gruvbox",
        WindowCommand::ChoosePalette("gruvbox"),
    ),
    (
        "view.palette.rosepine",
        WindowCommand::ChoosePalette("rosepine"),
    ),
    (
        "view.whitePages.toggle",
        WindowCommand::Turn(Switch::WhitePages),
    ),
    ("editor.find", WindowCommand::Search(SearchCommand::Find)),
    (
        "editor.replace",
        WindowCommand::Search(SearchCommand::Replace),
    ),
    (
        "editor.findNext",
        WindowCommand::Search(SearchCommand::Next),
    ),
    (
        "editor.findPrevious",
        WindowCommand::Search(SearchCommand::Previous),
    ),
    (
        "editor.find.matchCase",
        WindowCommand::Search(SearchCommand::SwitchMatchCase),
    ),
    (
        "editor.find.wholeWord",
        WindowCommand::Search(SearchCommand::SwitchWholeWord),
    ),
    (
        "editor.find.expression",
        WindowCommand::Search(SearchCommand::SwitchExpression),
    ),
    (
        "editor.find.replaceMatch",
        WindowCommand::Search(SearchCommand::ReplaceMatch),
    ),
    (
        "editor.find.replaceAll",
        WindowCommand::Search(SearchCommand::ReplaceAll),
    ),
    (
        "editor.find.close",
        WindowCommand::Search(SearchCommand::Close),
    ),
    (
        "editor.table.insertSized",
        WindowCommand::AskForSize(SizeFor::NewTable),
    ),
    (
        "editor.table.divide",
        WindowCommand::AskForSize(SizeFor::DividedCell),
    ),
    (
        "editor.table.properties",
        WindowCommand::ShowTable(TablePlace::Size),
    ),
    (
        "editor.table.styles",
        WindowCommand::ShowTable(TablePlace::Style),
    ),
    (
        "editor.table.look",
        WindowCommand::ShowTable(TablePlace::Borders),
    ),
    (
        "editor.table.formula",
        WindowCommand::ShowTable(TablePlace::Formula),
    ),
    (
        "view.tableSettings.automatic",
        WindowCommand::Turn(Switch::TableSettingsInTables),
    ),
    ("view.distractionFree.toggle", WindowCommand::SwitchQuiet),
    ("editor.vim.toggle", WindowCommand::Turn(Switch::Vim)),
    (
        "app.extensions.vim",
        WindowCommand::Turn(Switch::VimExtension),
    ),
    (
        "app.extensions.review",
        WindowCommand::Turn(Switch::ReviewExtension),
    ),
    (
        "app.extensions.revisions",
        WindowCommand::Turn(Switch::RevisionsExtension),
    ),
    (
        "app.extensions.ttrpg",
        WindowCommand::Turn(Switch::TtrpgExtension),
    ),
    (
        "app.extensions.tags",
        WindowCommand::Turn(Switch::TagsExtension),
    ),
    ("editor.tag.list", WindowCommand::ShowTab(SettingsTab::Tags)),
    (
        "editor.extensionBlock.list",
        WindowCommand::ShowTab(SettingsTab::Ttrpg),
    ),
    (
        "view.spelling.toggle",
        WindowCommand::Turn(Switch::Spelling),
    ),
    (
        "view.comments.toggle",
        WindowCommand::Turn(Switch::Comments),
    ),
    (
        "view.resolvedComments.toggle",
        WindowCommand::Turn(Switch::ResolvedComments),
    ),
    (
        "editor.revision.list",
        WindowCommand::ShowTab(SettingsTab::Revisions),
    ),
    (
        "editor.comment.list",
        WindowCommand::ShowTab(SettingsTab::Comments),
    ),
    (
        "editor.image.properties",
        WindowCommand::ShowTab(SettingsTab::Image),
    ),
    (
        "editor.contents.properties",
        WindowCommand::ShowTab(SettingsTab::Contents),
    ),
    (
        "editor.callout.properties",
        WindowCommand::ShowTab(SettingsTab::Box),
    ),
    ("editor.revision.create", WindowCommand::CreateRevision),
    ("editor.revision.show", WindowCommand::ShowRevisions),
    ("editor.version.save", WindowCommand::SaveVersion),
    ("editor.version.switch", WindowCommand::OfferVersions),
    (
        "view.vimDisplayLines.toggle",
        WindowCommand::Turn(Switch::VimDisplayLines),
    ),
    (
        "view.whichKey.toggle",
        WindowCommand::Turn(Switch::VimKeyHints),
    ),
    (
        "view.lineNumbers.toggle",
        WindowCommand::Turn(Switch::LineNumbers),
    ),
    (
        "view.relativeLineNumbers.toggle",
        WindowCommand::Turn(Switch::RelativeLineNumbers),
    ),
    (
        "view.paragraphBars.toggle",
        WindowCommand::Turn(Switch::ParagraphBars),
    ),
    (
        "view.tableGuides.toggle",
        WindowCommand::Turn(Switch::TableGuides),
    ),
    (
        "view.statusBar.toggle",
        WindowCommand::Turn(Switch::StatusBar),
    ),
    (
        "view.panelFollowsCursor.toggle",
        WindowCommand::Turn(Switch::PanelFollowsCursor),
    ),
    (
        "editor.pasteKeepsLook.toggle",
        WindowCommand::Turn(Switch::PasteKeepsLook),
    ),
    (
        "editor.markdownShortcuts.toggle",
        WindowCommand::Turn(Switch::MarkdownShortcuts),
    ),
    ("view.menuBar.toggle", WindowCommand::Turn(Switch::MenuBar)),
    ("view.menuBar.focus", WindowCommand::OpenMenus),
    ("view.moreTools.toggle", WindowCommand::SwitchMoreTools),
    (
        "editor.style.choose",
        WindowCommand::Choose(Contents::ParagraphStyles),
    ),
    ("editor.styles.edit", WindowCommand::EditStyles),
    ("editor.callout.styles", WindowCommand::EditBoxStyles),
    ("editor.style.update", WindowCommand::UpdateStyle),
    ("editor.style.reset", WindowCommand::ResetStyle),
    ("editor.format.font", WindowCommand::Choose(Contents::Fonts)),
    (
        "editor.format.size",
        WindowCommand::Choose(Contents::TextSizes),
    ),
    (
        "editor.format.color.choose",
        WindowCommand::Choose(Contents::TextColors),
    ),
    (
        "editor.format.highlight.choose",
        WindowCommand::Choose(Contents::Highlights),
    ),
    ("view.pageless.toggle", WindowCommand::SwitchPageless),
    (
        "view.facingPages.toggle",
        WindowCommand::Turn(Switch::FacingPages),
    ),
    (
        "view.firstPageAlone.toggle",
        WindowCommand::Turn(Switch::FirstPageAlone),
    ),
    (
        "view.footnotesOnPages.toggle",
        WindowCommand::SwitchFootnotes,
    ),
    ("view.pageSetup.toggle", WindowCommand::SwitchSettings),
    ("view.pageSetup.reset", WindowCommand::ResetPageSetup),
    ("view.zoomIn", WindowCommand::ZoomIn),
    ("view.zoomOut", WindowCommand::ZoomOut),
    ("view.zoomReset", WindowCommand::ActualSize),
    ("view.zoomFitWidth", WindowCommand::FitWidth),
    ("view.centerPages", WindowCommand::CentrePages),
    ("window.minimize", WindowCommand::Minimize),
    ("window.toggleMaximized", WindowCommand::Maximize),
];

impl WindowCommand {
    pub fn called(id: &str) -> Option<Self> {
        let mut commands = COMMANDS.iter();
        commands
            .find(|(known, _)| *known == id)
            .map(|(_, command)| *command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::EditorCommand;
    use crate::theme::{ACCENTS, PALETTES};
    use odist_commands::{Command, LocalCommand, Place};

    #[test]
    fn every_command_of_the_window_is_in_the_list_of_commands() {
        for (id, _) in COMMANDS {
            assert!(
                Command::find(id).or(LocalCommand::find(id)).is_some(),
                "{id}"
            );
        }
        for palette in &PALETTES {
            let command = WindowCommand::called(&format!("view.palette.{}", palette.id));
            assert_eq!(command, Some(WindowCommand::ChoosePalette(palette.id)));
        }
        for accent in &ACCENTS {
            let command = WindowCommand::called(&format!("view.accent.{}", accent.id));
            assert_eq!(command, Some(WindowCommand::ChooseAccent(accent.id)));
        }
        for command in LocalCommand::in_place(Place::Window) {
            assert!(WindowCommand::called(command.id).is_some());
        }
    }

    #[test]
    fn every_command_does_something() {
        let is_known =
            |id| WindowCommand::called(id).is_some() || EditorCommand::called(id).is_some();
        for command in odist_commands::COMMANDS {
            assert!(is_known(command.id), "{}", command.id);
        }
    }
}
