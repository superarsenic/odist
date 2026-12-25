#![forbid(unsafe_code)]

mod chapters;
mod contents;
mod export_plan;
mod export_text;
mod file_export;
mod panes;
mod panes_json;
mod pdf_export;
mod pictures;
mod project_path;
mod project_place;
mod sample_project;

pub use chapters::chapters_in;
pub use contents::{ChapterContents, MissingPicture};
pub use export_plan::{
    CannotExport, ExportPlan, ExportScope, ExportTarget, FileExport, Format, PdfPlan,
    image_folder_for,
};
pub use export_text::{preview_of, text_of};
pub use file_export::{ExportStopped, FileProblem, WrittenFiles, write_files};
pub use panes::{
    Area, Direction, Divider, LARGEST_PANE_COUNT, Pane, PaneId, Panes, SMALLEST_SHARE,
    SplitDirection,
};
pub use pdf_export::{PdfExport, PdfExportError, PdfLook, WrittenPdf, export_pdf};
pub use pictures::decoded;
pub use project_path::ProjectPath;
pub use project_place::ProjectPlace;
pub use sample_project::{SampleError, SampleProject, write_sample_project};
