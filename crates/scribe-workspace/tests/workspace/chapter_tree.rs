use crate::path;
use proptest::prelude::*;
use scribe_workspace::{ChapterRow, ProjectPath, chapter_rows, folders_around};
use std::collections::BTreeSet;

fn listed(paths: &[&str]) -> Vec<ProjectPath> {
    paths.iter().map(|text| path(text)).collect()
}

fn shown(chapters: &[ProjectPath], open: &[&str]) -> Vec<String> {
    chapter_rows(chapters, |folder| open.contains(&folder))
        .iter()
        .map(|row| format!("{}{}", "  ".repeat(row.depth()), row.name()))
        .collect()
}

#[test]
fn folders_hide_what_is_inside_until_they_are_opened() {
    let chapters = listed(&[
        "a.scribe",
        "part/b.scribe",
        "part/deep/c.scribe",
        "z.scribe",
    ]);
    assert_eq!(shown(&chapters, &[]), ["a", "part", "z"]);
    assert_eq!(
        shown(&chapters, &["part"]),
        ["a", "part", "  b", "  deep", "z"]
    );
    assert_eq!(shown(&chapters, &["part/deep"]), ["a", "part", "z"]);
    assert_eq!(
        shown(&chapters, &["part", "part/deep"]),
        ["a", "part", "  b", "  deep", "    c", "z"]
    );
}

#[test]
fn folders_with_the_same_name_or_beginning_are_told_apart() {
    let chapters = listed(&["a/x/1.scribe", "ab/x/2.scribe"]);
    assert_eq!(
        shown(&chapters, &["a", "ab", "ab/x"]),
        ["a", "  x", "ab", "  x", "    2"]
    );
}

fn projects() -> impl Strategy<Value = Vec<ProjectPath>> {
    let folders = prop::collection::vec("[ab]", 0..4);
    let chapter = (folders, "[a-c]").prop_map(|(mut parts, name)| {
        parts.push(format!("{name}.scribe"));
        path(&parts.join("/"))
    });
    prop::collection::btree_set(chapter, 0..12).prop_map(|chapters| {
        let mut chapters: Vec<ProjectPath> = chapters.into_iter().collect();
        chapters.sort_by_key(|chapter| {
            let folders = folders_around(chapter).map(|folder| (0, folder.to_owned()));
            let last = (1, chapter.as_str().to_owned());
            folders.chain([last]).collect::<Vec<_>>()
        });
        chapters
    })
}

proptest! {
    #[test]
    fn open_folders_show_every_chapter_in_order_and_every_folder_once(chapters in projects()) {
        let rows = chapter_rows(&chapters, |_| true);
        let shown: Vec<&ProjectPath> = rows
            .iter()
            .filter_map(|row| match row {
                ChapterRow::Chapter { path, .. } => Some(*path),
                ChapterRow::Folder { .. } => None,
            })
            .collect();
        prop_assert_eq!(shown, chapters.iter().collect::<Vec<_>>());
        let folders: BTreeSet<&str> = chapters.iter().flat_map(folders_around).collect();
        prop_assert_eq!(rows.len(), chapters.len() + folders.len());
    }

    #[test]
    fn a_chapter_shows_when_all_folders_around_it_are_open(
        chapters in projects(),
        open in prop::collection::btree_set("[ab](/[ab]){0,2}", 0..6),
    ) {
        let rows = chapter_rows(&chapters, |folder| open.contains(folder));
        for chapter in &chapters {
            let is_shown = rows.iter().any(|row| row.path() == chapter.as_str());
            prop_assert_eq!(is_shown, folders_around(chapter).all(|folder| open.contains(folder)));
        }
    }
}
