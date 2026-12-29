use crate::{ChapterContents, FileExport, Format, ProjectPath, as_exported};
use odist_core::{ChapterHeadings, Document, Headings, Id, StyleSheet};
use odist_interchange::{Listed, markdown_anchors};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

struct ListedChapter {
    file: PathBuf,
    headings: ChapterHeadings,
    anchors: HashMap<Id, String>,
}

pub struct ListedChapters(Vec<ListedChapter>);

impl ListedChapters {
    pub fn read<R>(exports: &[FileExport], sheet: &StyleSheet, read: &mut R) -> Self
    where
        R: FnMut(&ProjectPath) -> Result<ChapterContents, String>,
    {
        let lists = |format| matches!(format, Format::Markdown | Format::Text);
        let exports = exports.iter().filter(|export| lists(export.format));
        let chapters = exports.filter_map(|export| {
            let document = read(&export.chapter).ok()?.document;
            let document = as_exported(export.format, document, export.with_tags);
            let name = export.chapter.title().into();
            Some(ListedChapter {
                file: export.file.clone(),
                headings: ChapterHeadings::of(&document, name, sheet.resolved()),
                anchors: markdown_anchors(&document, sheet),
            })
        });
        Self(chapters.collect())
    }

    pub fn listed_in(&self, document: &Document, sheet: &StyleSheet, file: &Path) -> Listed {
        let headings: Vec<_> = self.0.iter().map(|one| one.headings.clone()).collect();
        let mut addresses = HashMap::new();
        for chapter in &self.0 {
            let listed = &chapter.headings;
            let entries = listed.title.iter().chain(listed.entries.iter());
            for entry in entries {
                let anchor = chapter.anchors.get(&entry.heading);
                let anchor = anchor.map(|anchor| format!("#{anchor}"));
                let address = if chapter.file == file {
                    anchor
                } else {
                    let path = beside(file, &chapter.file);
                    path.map(|path| path + &anchor.unwrap_or_default())
                };
                if let Some(address) = address {
                    addresses.insert((entry.document, entry.heading), address);
                }
            }
        }
        Listed {
            headings: Arc::new(Headings::of(document, sheet.resolved(), &headings)),
            addresses,
        }
    }
}

fn beside(from: &Path, to: &Path) -> Option<String> {
    let folder: Vec<Component> = from.parent()?.components().collect();
    let target: Vec<Component> = to.components().collect();
    let pairs = folder.iter().zip(&target);
    let shared = pairs.take_while(|(one, other)| one == other).count();
    let up = folder.iter().skip(shared).map(|_| "..".to_owned());
    let down = target.iter().skip(shared);
    let down = down.map(|part| part.as_os_str().to_string_lossy().into_owned());
    Some(up.chain(down).collect::<Vec<_>>().join("/"))
}

#[cfg(test)]
mod tests {
    use super::beside;
    use std::path::Path;

    #[test]
    fn a_file_is_reached_from_the_folder_of_another() {
        let from = |from, to| beside(Path::new(from), Path::new(to));
        assert_eq!(from("out/a.md", "out/b.md").as_deref(), Some("b.md"));
        assert_eq!(
            from("out/a.md", "out/part/b.md").as_deref(),
            Some("part/b.md")
        );
        assert_eq!(from("out/one/a.md", "out/b.md").as_deref(), Some("../b.md"));
    }
}
