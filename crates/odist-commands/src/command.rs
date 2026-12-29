use crate::list::COMMANDS;

const PROJECT_PREFIXES: [&str; 5] = [
    "extension.",
    "editor.style.apply.",
    "editor.character.apply.",
    "editor.callout.apply.",
    "editor.extensionBlock.apply.",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Application,
    Document,
    Edit,
    Navigation,
    Window,
    View,
    Editor,
    Style,
    Format,
    Paragraph,
    Box,
    Footnote,
    Image,
    Insert,
    List,
    Table,
    CharacterStyle,
    Extensions,
    Chapters,
    Projects,
}

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Self::Application => "Application",
            Self::Document => "Document",
            Self::Edit => "Edit",
            Self::Navigation => "Navigation",
            Self::Window => "Window",
            Self::View => "View",
            Self::Editor => "Editor",
            Self::Style => "Style",
            Self::Format => "Format",
            Self::Paragraph => "Paragraph",
            Self::Box => "Box",
            Self::Footnote => "Footnote",
            Self::Image => "Image",
            Self::Insert => "Insert",
            Self::List => "List",
            Self::Table => "Table",
            Self::CharacterStyle => "Character style",
            Self::Extensions => "Extensions",
            Self::Chapters => "Chapters",
            Self::Projects => "Projects",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    Always,
    HasChapter,
    CanUndo,
    CanRedo,
    HasSelection,
    CanType,
    HasSearchPattern,
    OnLink,
    ShowsBars,
    HasDarkPages,
    CanZoomIn,
    CanZoomOut,
    HasPages,
    HasChangedPageSetup,
    HasSidebar,
    HasSettingsPanel,
    HasOwnPanelWidths,
    HasRoomForSplit,
    HasSplits,
    HasSplitLeft,
    HasSplitRight,
    HasSplitAbove,
    HasSplitBelow,
    HasSplitsSideBySide,
    HasSplitsAboveEachOther,
    HasStyle,
    HasChangedStyle,
    CanHoldBox,
    HasBoxStyle,
    InBox,
    CanHoldFootnote,
    CanFollowFootnote,
    OnBlockImage,
    OnImage,
    OnInlineImage,
    CanHoldLink,
    CanHoldBreak,
    HasBreak,
    OnTask,
    CanIndentListItem,
    CanOutdentListItem,
    OnNumberedItem,
    CanTypeInList,
    CanHoldTable,
    CanNestTable,
    CanBecomeTable,
    InTable,
    CanMergeCells,
    CanSplitCell,
    CanSortRows,
    CanHoldFormula,
    HasTable,
    CanSplitTable,
    CanJoinTables,
    HasCharacterStyle,
    CanMoveParagraph,
    CanMoveSectionUp,
    CanMoveSectionDown,
    CanMoveChapterUp,
    CanMoveChapterDown,
    HasChapters,
    HasNumberedChapter,
    HasVim,
    HasRevisions,
    HasTtrpg,
    HasTags,
    OnOfferedTag,
    HasReview,
    HasComments,
    OnComment,
    OnUnknownWord,
    HasChanges,
    OnChange,
    OnContents,
    OnContentsOfProject,
    HasExtensionBlocks,
    InExtensionBlock,
}

impl Condition {
    pub const fn is_typing(self) -> bool {
        matches!(self, Self::CanType | Self::CanTypeInList)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub category: Category,
    pub needs: Condition,
    pub shortcuts: &'static [&'static str],
    pub leader: &'static str,
}

impl Command {
    pub fn find(id: &str) -> Option<&'static Self> {
        COMMANDS.iter().find(|command| command.id == id)
    }
}

pub fn belongs_to_project(id: &str) -> bool {
    PROJECT_PREFIXES
        .iter()
        .any(|prefix| id.len() > prefix.len() && id.starts_with(prefix))
}
