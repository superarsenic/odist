#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use scribe_pdf::{
    Cancel, Details, Document, ExportError, Exported, Filled, Page, PageSize, PdfError, Progress,
    export,
};
use scribe_scene::{Frame, Rectangle};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const OLD: &[u8] = b"the old file";

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("scribe-pdf-export-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn with_old_file() -> (Self, PathBuf) {
        let folder = Self::new();
        let file = folder.0.join("book.pdf");
        fs::write(&file, OLD).unwrap();
        (folder, file)
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn add_empty_page(document: &mut Document) -> Result<(), ExportError> {
    let frame = Frame::new(1.0);
    document.add_page(&Page {
        frame: &frame,
        area: Rectangle::new(0.0, 0.0, 100.0, 100.0),
        size: PageSize {
            width: 75.0,
            height: 75.0,
        },
        photos: &[],
        links: &[],
    })?;
    Ok(())
}

fn export_pages(
    file: &Path,
    pages: usize,
    cancel: &Cancel,
    progress: impl FnMut(Progress),
) -> Result<Exported, ExportError> {
    export(file, &Details::default(), cancel, progress, |document| {
        add_empty_page(document)?;
        Ok(if document.page_count() == pages {
            Filled::Completely
        } else {
            Filled::Partly
        })
    })
}

fn is_unwritable(result: &Result<Exported, ExportError>) -> bool {
    matches!(result, Err(ExportError::File { .. }))
}

#[test]
fn an_export_replaces_the_old_file_and_tells_how_far_it_is() {
    let (folder, file) = Folder::with_old_file();
    let mut steps = Vec::new();
    let exported = export_pages(&file, 3, &Cancel::default(), |step| steps.push(step)).unwrap();
    let written = fs::read(&file).unwrap();
    assert!(written.starts_with(b"%PDF-") && written.ends_with(b"%%EOF"));
    assert_eq!((exported.pages, exported.size), (3, written.len()));
    assert_eq!(
        steps,
        [
            Progress::Pages(1),
            Progress::Pages(2),
            Progress::Pages(3),
            Progress::Assembling,
            Progress::Saving,
        ]
    );
    assert_eq!(folder.names(), ["book.pdf"]);
}

#[test]
fn a_new_file_is_written_where_there_was_none() {
    let folder = Folder::new();
    let file = folder.0.join("new.pdf");
    export_pages(&file, 1, &Cancel::default(), |_| {}).unwrap();
    assert_eq!(folder.names(), ["new.pdf"]);
}

#[test]
fn a_cancelled_export_leaves_the_old_file_whenever_it_is_cancelled() {
    for last in [Progress::Pages(2), Progress::Assembling, Progress::Saving] {
        let (folder, file) = Folder::with_old_file();
        let cancel = Cancel::default();
        let mut steps = Vec::new();
        let result = export_pages(&file, 5, &cancel, |step| {
            steps.push(step);
            if step == last {
                cancel.cancel();
            }
        });
        assert!(matches!(result, Err(ExportError::Cancelled)));
        assert_eq!(steps.last(), Some(&last));
        assert_eq!(fs::read(&file).unwrap(), OLD);
        assert_eq!(folder.names(), ["book.pdf"]);
    }
}

#[test]
fn a_failed_export_leaves_the_old_file() {
    #[derive(Debug)]
    enum Failure {
        Chapter,
        Export(ExportError),
    }
    impl From<ExportError> for Failure {
        fn from(error: ExportError) -> Self {
            Self::Export(error)
        }
    }
    let (folder, file) = Folder::with_old_file();
    let start = |fill: fn(&mut Document) -> Result<Filled, Failure>| {
        export(&file, &Details::default(), &Cancel::default(), |_| {}, fill)
    };
    let unread = start(|document| {
        add_empty_page(document)?;
        Err(Failure::Chapter)
    });
    assert!(matches!(unread, Err(Failure::Chapter)));
    let empty = start(|_| Ok(Filled::Completely));
    assert!(matches!(
        empty,
        Err(Failure::Export(ExportError::Pdf(PdfError::NoPages)))
    ));
    assert_eq!(fs::read(&file).unwrap(), OLD);
    assert_eq!(folder.names(), ["book.pdf"]);
}

#[test]
fn places_that_cannot_be_written_are_refused_before_any_page_is_made() {
    let (folder, file) = Folder::with_old_file();
    let places = [
        folder.0.clone(),
        folder.0.join("missing").join("a.pdf"),
        file.join("a.pdf"),
        PathBuf::new(),
        PathBuf::from("/"),
    ];
    for place in places {
        let result = export_pages(&place, 1, &Cancel::default(), |_| panic!("a page was made"));
        assert!(is_unwritable(&result), "{} {result:?}", place.display());
    }
    assert_eq!(folder.names(), ["book.pdf"]);
}

#[test]
fn a_write_protected_file_is_kept() {
    let (folder, file) = Folder::with_old_file();
    let writable = fs::metadata(&file).unwrap().permissions();
    let mut protected = writable.clone();
    protected.set_readonly(true);
    fs::set_permissions(&file, protected).unwrap();
    let result = export_pages(&file, 1, &Cancel::default(), |_| {});
    fs::set_permissions(&file, writable).unwrap();
    assert!(is_unwritable(&result));
    assert_eq!(fs::read(&file).unwrap(), OLD);
    assert_eq!(folder.names(), ["book.pdf"]);
}

#[test]
fn what_another_export_left_behind_is_not_touched() {
    let (folder, file) = Folder::with_old_file();
    let left = format!(".scribe-{}-0.pdf.part", std::process::id());
    fs::write(folder.0.join(&left), OLD).unwrap();
    export_pages(&file, 1, &Cancel::default(), |_| {}).unwrap();
    assert_eq!(folder.names(), [left.clone(), "book.pdf".to_owned()]);
    assert_eq!(fs::read(folder.0.join(left)).unwrap(), OLD);
}

#[cfg(windows)]
fn held(file: &Path, sharing: u32) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    let mut options = fs::OpenOptions::new();
    options.read(true).share_mode(sharing).open(file).unwrap()
}

#[cfg(windows)]
#[test]
fn a_file_that_another_program_holds_is_kept_and_told_apart() {
    let (folder, file) = Folder::with_old_file();
    let early = held(&file, 1);
    let result = export_pages(&file, 1, &Cancel::default(), |_| panic!("a page was made"));
    assert!(matches!(&result, Err(ExportError::InUse { file: named }) if *named == file));
    drop(early);

    let mut late = None;
    let result = export_pages(&file, 1, &Cancel::default(), |step| {
        if step == Progress::Saving {
            late = Some(held(&file, 1));
        }
    });
    assert!(
        matches!(result, Err(ExportError::InUse { .. })),
        "{result:?}"
    );
    drop(late);
    assert_eq!(fs::read(&file).unwrap(), OLD);
    assert_eq!(folder.names(), ["book.pdf"]);
}

#[cfg(windows)]
#[test]
fn a_file_that_is_held_for_a_moment_is_replaced() {
    let (folder, file) = Folder::with_old_file();
    let mut release = None;
    export_pages(&file, 1, &Cancel::default(), |step| {
        if step == Progress::Saving {
            let held = held(&file, 1);
            release = Some(std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(60));
                drop(held);
            }));
        }
    })
    .unwrap();
    release.unwrap().join().unwrap();
    assert!(fs::read(&file).unwrap().starts_with(b"%PDF-"));
    assert_eq!(folder.names(), ["book.pdf"]);
}

#[cfg(windows)]
#[test]
fn a_reader_that_allows_replacing_does_not_stop_the_export() {
    let (_folder, file) = Folder::with_old_file();
    let reader = held(&file, 7);
    export_pages(&file, 1, &Cancel::default(), |_| {}).unwrap();
    drop(reader);
    assert!(fs::read(&file).unwrap().starts_with(b"%PDF-"));
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_stays_a_link_and_permissions_are_kept() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (folder, file) = Folder::with_old_file();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    let link = folder.0.join("link.pdf");
    symlink(&file, &link).unwrap();
    export_pages(&link, 1, &Cancel::default(), |_| {}).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert!(fs::read(&file).unwrap().starts_with(b"%PDF-"));
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o640
    );
}
