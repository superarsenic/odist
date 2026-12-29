use crate::ProjectPath;
use odist_interchange::portable_name;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use thiserror::Error;

const NAMELESS_PROJECT: &str = "Project";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Pdf,
    Word,
    OpenDocument,
    Markdown,
    Text,
    Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfficeKind {
    Word,
    OpenDocument,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportScope {
    Chapter,
    Project,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfPlan {
    pub chapters: Vec<ProjectPath>,
    pub title: String,
    pub project: String,
    pub with_outline: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileExport {
    pub chapter: ProjectPath,
    pub format: Format,
    pub file: PathBuf,
    pub root: PathBuf,
    pub image_folder: Option<String>,
    pub with_tags: bool,
    pub for_obsidian: bool,
    pub may_replace: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportTarget {
    Pdf {
        file: PathBuf,
        plan: PdfPlan,
    },
    Office {
        file: PathBuf,
        kind: OfficeKind,
        plan: PdfPlan,
    },
    Files(Vec<FileExport>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CannotExport {
    #[error("no chapter is chosen")]
    NothingChosen,
    #[error("the file name must end in .{}", .0.extension())]
    OtherExtension(Format),
}

#[derive(Clone, Debug)]
pub struct ExportPlan {
    project: PathBuf,
    chapters: Vec<ProjectPath>,
    included: BTreeSet<ProjectPath>,
    with_pictures: BTreeSet<ProjectPath>,
    shown: Option<ProjectPath>,
    last_folder: Option<PathBuf>,
    pub format: Format,
    pub with_outline: bool,
    pub with_images: bool,
    pub with_tags: bool,
    pub for_obsidian: bool,
}

impl Format {
    pub const ALL: [Self; 6] = [
        Self::Pdf,
        Self::Word,
        Self::OpenDocument,
        Self::Markdown,
        Self::Text,
        Self::Json,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Word => "docx",
            Self::OpenDocument => "odt",
            Self::Markdown => "md",
            Self::Text => "txt",
            Self::Json => "json",
        }
    }

    pub fn of_file(file: &Path) -> Option<Self> {
        let extension = file.extension()?.to_str()?;
        Self::ALL
            .into_iter()
            .find(|format| extension.eq_ignore_ascii_case(format.extension()))
    }

    pub const fn holds_a_whole_book(self) -> bool {
        matches!(self, Self::Pdf | Self::Word | Self::OpenDocument)
    }

    pub const fn keeps_changes(self) -> bool {
        matches!(self, Self::Word | Self::OpenDocument)
    }

    fn folder_name(self, name: &str) -> String {
        let kind = match self {
            Self::Pdf => "PDF",
            Self::Word => "Word",
            Self::OpenDocument => "LibreOffice",
            Self::Markdown => "Markdown",
            Self::Text => "text",
            Self::Json => "JSON",
        };
        format!("{name} {kind}")
    }
}

pub fn image_folder_for(title: &str) -> String {
    format!("{title}-images")
}

impl Default for ExportPlan {
    fn default() -> Self {
        Self {
            project: PathBuf::new(),
            chapters: Vec::new(),
            included: BTreeSet::new(),
            with_pictures: BTreeSet::new(),
            shown: None,
            last_folder: None,
            format: Format::default(),
            with_outline: true,
            with_images: true,
            with_tags: false,
            for_obsidian: false,
        }
    }
}

impl ExportPlan {
    pub fn begin(
        &mut self,
        project: &Path,
        chapters: Vec<ProjectPath>,
        current: Option<&ProjectPath>,
        scope: ExportScope,
    ) {
        project.clone_into(&mut self.project);
        self.chapters = chapters;
        self.with_pictures.clear();
        self.shown = current.or(self.chapters.first()).cloned();
        if let Some(shown) = self.shown.clone().filter(|shown| !self.has(shown)) {
            self.chapters.push(shown);
        }
        match scope {
            ExportScope::Chapter => self.included = self.shown.iter().cloned().collect(),
            ExportScope::Project => self.include_all(),
        }
    }

    fn has(&self, chapter: &ProjectPath) -> bool {
        self.chapters.contains(chapter)
    }

    pub fn chapters(&self) -> impl Iterator<Item = (&ProjectPath, bool)> {
        self.chapters
            .iter()
            .map(|chapter| (chapter, self.included.contains(chapter)))
    }

    pub fn included(&self) -> impl Iterator<Item = &ProjectPath> {
        self.chapters()
            .filter_map(|(chapter, is_included)| is_included.then_some(chapter))
    }

    pub fn included_count(&self) -> usize {
        self.included.len()
    }

    pub fn include(&mut self, chapter: &ProjectPath, is_included: bool) {
        if !is_included {
            self.included.remove(chapter);
        } else if self.has(chapter) {
            self.included.insert(chapter.clone());
        }
    }

    pub fn include_all(&mut self) {
        self.included = self.chapters.iter().cloned().collect();
    }

    pub fn include_only_shown(&mut self) {
        if let Some(shown) = &self.shown {
            self.included = BTreeSet::from([shown.clone()]);
        }
    }

    pub fn shown(&self) -> Option<&ProjectPath> {
        self.shown.as_ref()
    }

    pub fn show(&mut self, chapter: &ProjectPath) {
        if self.has(chapter) {
            self.shown = Some(chapter.clone());
        }
    }

    pub fn only_chapter(&self) -> Option<&ProjectPath> {
        self.included.first().filter(|_| self.included_count() == 1)
    }

    pub fn set_has_pictures(&mut self, chapter: &ProjectPath, has_pictures: bool) {
        if has_pictures {
            self.with_pictures.insert(chapter.clone());
        } else {
            self.with_pictures.remove(chapter);
        }
    }

    pub fn makes_several_files(&self) -> bool {
        let makes_image_files = || {
            let only = self.only_chapter();
            self.format == Format::Markdown
                && self.with_images
                && only.is_some_and(|only| self.with_pictures.contains(only))
        };
        !self.format.holds_a_whole_book() && (self.included_count() > 1 || makes_image_files())
    }

    pub fn project_name(&self) -> String {
        let name = self.project.file_name();
        name.map_or_else(
            || NAMELESS_PROJECT.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub fn name(&self) -> String {
        self.only_chapter()
            .map_or_else(|| self.project_name(), |only| only.title().to_owned())
    }

    pub fn folder_name(&self) -> String {
        portable_name(&self.format.folder_name(&self.name()))
    }

    pub fn file_name(&self) -> String {
        portable_name(&format!("{}.{}", self.name(), self.format.extension()))
    }

    pub fn suggested_folder(&self) -> PathBuf {
        let last = self.last_folder.as_ref().filter(|folder| folder.is_dir());
        let usual = if self.makes_several_files() {
            self.project.parent().unwrap_or(&self.project)
        } else {
            &self.project
        };
        last.map_or(usual, PathBuf::as_path).to_owned()
    }

    pub fn target(
        &mut self,
        place: &Path,
        confirmed: &[PathBuf],
    ) -> Result<ExportTarget, CannotExport> {
        if self.included.is_empty() {
            return Err(CannotExport::NothingChosen);
        }
        if self.makes_several_files() {
            self.last_folder = Some(place.to_owned());
            let folder = place.join(self.folder_name());
            let mut files = self.files_in(place);
            for export in &mut files {
                export.may_replace = confirmed
                    .iter()
                    .any(|file| folder.join(file) == export.file);
            }
            return Ok(ExportTarget::Files(files));
        }
        if Format::of_file(place) != Some(self.format) {
            return Err(CannotExport::OtherExtension(self.format));
        }
        self.last_folder = place.parent().map(Path::to_owned);
        let file = place.to_owned();
        match self.format {
            Format::Pdf => {
                let plan = self.pdf_plan();
                return Ok(ExportTarget::Pdf { file, plan });
            }
            Format::Word => return Ok(self.office(file, OfficeKind::Word)),
            Format::OpenDocument => return Ok(self.office(file, OfficeKind::OpenDocument)),
            Format::Markdown | Format::Text | Format::Json => {}
        }
        let only = self.included().next().cloned().into_iter();
        let files = only.map(|chapter| FileExport {
            may_replace: true,
            ..self.file_export(chapter, file.clone(), file.parent().unwrap_or(&file))
        });
        Ok(ExportTarget::Files(files.collect()))
    }

    fn office(&self, file: PathBuf, kind: OfficeKind) -> ExportTarget {
        let plan = self.pdf_plan();
        ExportTarget::Office { file, kind, plan }
    }

    pub fn pdf_plan(&self) -> PdfPlan {
        PdfPlan {
            chapters: self.included().cloned().collect(),
            title: self.name(),
            project: self.project_name(),
            with_outline: self.with_outline,
        }
    }

    pub fn files_to_replace(&self, place: &Path) -> Vec<PathBuf> {
        let folder = place.join(self.folder_name());
        let files = self.files_in(place).into_iter().map(|export| export.file);
        files
            .filter(|file| file.exists())
            .map(|file| file.strip_prefix(&folder).unwrap_or(&file).to_owned())
            .collect()
    }

    fn files_in(&self, place: &Path) -> Vec<FileExport> {
        let folder = place.join(self.folder_name());
        let is_alone = self.included_count() == 1;
        let mut taken = BTreeSet::new();
        let mut files = Vec::new();
        for chapter in self.included() {
            let inside = chapter.folder().filter(|_| !is_alone);
            let mut target = folder.clone();
            target.extend(
                inside
                    .into_iter()
                    .flat_map(|inside| inside.split('/').map(portable_name)),
            );
            let mut numbered = (1..).map(|number: u32| {
                let number = match number {
                    1 => String::new(),
                    number => format!(" {number}"),
                };
                let extension = self.format.extension();
                target.join(portable_name(&format!(
                    "{}{number}.{extension}",
                    chapter.title()
                )))
            });
            let without_case = |file: &Path| file.to_string_lossy().to_lowercase();
            if let Some(file) = numbered.find(|file| taken.insert(without_case(file))) {
                files.push(self.file_export(chapter.clone(), file, &folder));
            }
        }
        files
    }

    fn file_export(&self, chapter: ProjectPath, file: PathBuf, root: &Path) -> FileExport {
        let title = file.file_stem().map(|name| name.to_string_lossy());
        let has_images = self.format == Format::Markdown && self.with_images;
        FileExport {
            image_folder: title
                .filter(|_| has_images)
                .map(|title| image_folder_for(&title)),
            format: self.format,
            with_tags: self.with_tags,
            for_obsidian: self.format == Format::Markdown && self.for_obsidian,
            root: root.to_owned(),
            may_replace: false,
            chapter,
            file,
        }
    }
}
