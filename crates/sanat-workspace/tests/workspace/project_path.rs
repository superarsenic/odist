use crate::path;
use sanat_workspace::ProjectPath;
use std::path::Path;

#[test]
fn a_chapter_is_named_by_its_place_in_the_project() {
    let project = Path::new("books").join("novel");
    let file = project.join("part one").join("1. the start.sana");
    let chapter = ProjectPath::of(&project, &file).unwrap();
    assert_eq!(chapter.as_str(), "part one/1. the start.sana");
    assert_eq!(chapter.title(), "1. the start");
    assert_eq!(chapter.folder(), Some("part one"));
    assert_eq!(chapter.inside(&project), file);
    assert_eq!(path("end.sana").folder(), None);
}

#[test]
fn paths_that_lead_out_of_the_project_are_refused() {
    for text in ["", ".", "..", "../a.sana", "part/../../a", "/etc/a.sana"] {
        assert_eq!(ProjectPath::new(text), None, "{text}");
    }
    let project = Path::new("books");
    for file in ["books", "other/a.sana", "books/../a.sana"] {
        assert_eq!(ProjectPath::of(project, Path::new(file)), None, "{file}");
    }
    assert_eq!(path("part//a.sana"), path("part/a.sana"));
}

#[cfg(windows)]
#[test]
fn a_windows_path_has_forward_slashes_and_no_drive() {
    assert_eq!(path("part\\a.sana").as_str(), "part/a.sana");
    for text in ["C:\\a.sana", "C:a.sana", "\\a.sana", "\\\\server\\share\\a"] {
        assert_eq!(ProjectPath::new(text), None, "{text}");
    }
}

#[test]
fn a_renamed_chapter_or_folder_changes_the_paths_in_it() {
    let renamed = |chapter: &str, from: &str, to: &str| {
        let chapter = path(chapter).after_renaming(&path(from), &path(to));
        chapter.to_string()
    };
    assert_eq!(renamed("a.sana", "a.sana", "b.sana"), "b.sana");
    assert_eq!(renamed("one/a.sana", "one", "two/one"), "two/one/a.sana");
    assert_eq!(renamed("ones/a.sana", "one", "two"), "ones/a.sana");
}
