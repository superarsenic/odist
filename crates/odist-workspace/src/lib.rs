#![forbid(unsafe_code)]

mod chapter_import;
mod chapter_order;
mod chapter_outline;
mod chapter_tree;
mod chapters;
mod computer_settings;
mod contents;
mod export_plan;
mod export_text;
mod extensions;
mod file_export;
mod gradient;
mod known_projects;
mod languages;
mod listed_chapters;
mod measured_chapter;
mod office_export;
mod panes;
mod panes_json;
mod pdf_export;
mod pictures;
mod preferences;
mod preferences_file;
mod project_path;
mod project_place;
mod project_template;
mod recent_commands;
mod sample_project;
mod staging;
mod vault_files;
mod vault_import;
mod vault_report;

pub use chapter_import::{ChapterNotImported, ImportProblem, ImportedChapter, import_chapter};
pub use chapter_order::{ChapterOrder, Place, neighbour_around};
pub use chapter_outline::{ChapterOutline, ListedHeading};
pub use chapter_tree::{ChapterRow, chapter_rows, folders_around};
pub use chapters::chapters_in;
pub use computer_settings::{ChangedElsewhere, ComputerSettings, PreferencesNotice};
pub use contents::{ChapterContents, MissingPicture};
pub use export_plan::{
    CannotExport, ExportPlan, ExportScope, ExportTarget, FileExport, Format, OfficeKind, PdfPlan,
    image_folder_for,
};
pub use export_text::{as_exported, preview_of, text_of};
pub use extensions::{
    EXTENSION_ENDING, ExtensionPackage, ExtensionProblem, INCLUDED_EXTENSIONS, IncludedExtension,
    InstalledExtension, InstalledExtensions, MAX_EXTENSION_BYTES, ttrpg_blocks,
};
pub use file_export::{ExportStopped, FileProblem, WrittenFiles, write_files};
pub use languages::{KnownLanguage, NO_LANGUAGE, known_languages, language_name};
pub use listed_chapters::listed_alone;
pub use measured_chapter::{PagesOfChapter, UnmeasuredChapter};
pub use odist_pdf::{Cancel, Date, Progress};
pub use office_export::{OfficeExportError, OfficeLook, export_office};
pub use panes::{
    Area, Direction, Divider, LARGEST_PANE_COUNT, Pane, PaneId, Panes, Resize, SMALLEST_SHARE,
    SplitDirection,
};
pub use pdf_export::{PRINTED_PALETTE, PdfExport, PdfExportError, PdfLook, WrittenPdf, export_pdf};
pub use pictures::{ImportedPicture, decoded, imported_picture, picture_of_pixels};
pub use preferences::{
    CursorColor, CursorShape, CursorThickness, InterfaceSize, InterfaceStyle, LARGEST_ZOOM,
    LightOrDark, SMALLEST_ZOOM, SidePanel, Switch, Transparency, USUAL_PANEL_WIDTH, WIDEST_PANEL,
    WindowBackground, larger_zoom, smaller_zoom,
};
pub use preferences_file::{PreferencesFile, PreferencesFileError};
pub use project_path::ProjectPath;
pub use project_place::ProjectPlace;
pub use project_template::{ProjectTemplate, TEMPLATE_ENDING, TemplateError};
pub use sample_project::{SampleError, SampleProject, Spelling, write_sample_project};
pub use staging::remove_unfinished_imports;
pub use vault_import::{ImportedVault, VaultProblem, VaultStep, import_vault};
