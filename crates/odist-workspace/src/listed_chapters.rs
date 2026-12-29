use crate::{ChapterContents, FileExport, Format, ProjectPath, ProjectPlace, as_exported};
use odist_core::{ChapterHeadings, Document, Headings, Id, StyleSheet};
use odist_interchange::{Goal, GoalHeading, Listed, headings_to_link};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

struct ListedChapter {
    file: PathBuf,
    note: String,
    headings: ChapterHeadings,
    linked: HashMap<Id, GoalHeading>,
}

impl ListedChapter {
    fn goal(&self, paragraph: Option<Id>, from: &Path) -> Option<Goal> {
        let heading = paragraph.and_then(|paragraph| self.linked.get(&paragraph));
        Some(Goal {
            path: beside(from, &self.file)?,
            note: self.note.clone(),
            is_own: self.file == from,
            heading: heading.cloned(),
        })
    }
}

pub struct ListedChapters(Vec<ListedChapter>);

impl ListedChapters {
    pub fn read<R>(exports: &[FileExport], sheet: &StyleSheet, read: &mut R) -> Self
    where
        R: FnMut(&ProjectPath) -> Result<ChapterContents, String>,
    {
        let lists = |format| matches!(format, Format::Markdown | Format::Text);
        let exports = exports.iter().filter(|export| lists(export.format));
        let mut names: HashMap<String, usize> = HashMap::new();
        for export in exports.clone() {
            *names.entry(without_case(&export.file)).or_default() += 1;
        }
        let chapters = exports.filter_map(|export| {
            let document = read(&export.chapter).ok()?.document;
            let document = as_exported(export.format, document, export.with_tags);
            let name = export.chapter.title().into();
            let is_shared = names
                .get(&without_case(&export.file))
                .is_some_and(|count| *count > 1);
            let inside = export.file.strip_prefix(&export.root);
            let inside = inside.ok().filter(|_| is_shared);
            Some(ListedChapter {
                file: export.file.clone(),
                note: inside.map_or_else(|| name_of(&export.file), path_of),
                headings: ChapterHeadings::of(&document, name, sheet.resolved()),
                linked: headings_to_link(&document, sheet),
            })
        });
        Self(chapters.collect())
    }

    pub fn listed_in(&self, document: &Document, sheet: &StyleSheet, file: &Path) -> Listed {
        let headings: Vec<_> = self.0.iter().map(|one| one.headings.clone()).collect();
        let mut goals = HashMap::new();
        for chapter in &self.0 {
            let listed = &chapter.headings;
            let entries = listed.title.iter().chain(listed.entries.iter());
            for entry in entries {
                let goal = chapter.goal(Some(entry.heading), file);
                let leads_somewhere = |goal: &Goal| !goal.is_own || goal.heading.is_some();
                if let Some(goal) = goal.filter(leads_somewhere) {
                    goals.insert((entry.document, entry.heading), goal.into());
                }
            }
        }
        Listed {
            headings: Arc::new(Headings::of(document, sheet.resolved(), &headings)),
            goals,
            links: links_in(document, |place| self.goal_of(place, file)),
        }
    }

    fn goal_of(&self, place: ProjectPlace, file: &Path) -> Option<Goal> {
        let is_meant = |one: &&ListedChapter| one.headings.document == place.document;
        let own = self.0.iter().find(|one| is_meant(one) && one.file == file);
        let chapter = own.or_else(|| self.0.iter().find(is_meant))?;
        chapter.goal(place.paragraph, file)
    }
}

pub fn listed_alone(document: &Document, sheet: &StyleSheet, file: &Path) -> Listed {
    let listed = Listed::own(document, sheet);
    let chapter = ListedChapter {
        file: file.to_owned(),
        note: name_of(file),
        headings: ChapterHeadings::of(document, "".into(), sheet.resolved()),
        linked: headings_to_link(document, sheet),
    };
    let chapters = ListedChapters(vec![chapter]);
    Listed {
        links: links_in(document, |place| chapters.goal_of(place, file)),
        ..listed
    }
}

fn links_in(
    document: &Document,
    goal_of: impl Fn(ProjectPlace) -> Option<Goal>,
) -> HashMap<Arc<str>, Arc<Goal>> {
    let texts = document.blocks().filter_map(|node| node.text());
    let runs = texts.flat_map(|text| text.runs());
    let mut links = HashMap::new();
    for address in runs.filter_map(|run| run.marks.link.as_ref()) {
        if links.contains_key(address) {
            continue;
        }
        if let Some(goal) = ProjectPlace::of_link(address).and_then(&goal_of) {
            links.insert(Arc::clone(address), goal.into());
        }
    }
    links
}

fn name_of(file: &Path) -> String {
    let name = file.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn without_case(file: &Path) -> String {
    name_of(file).to_lowercase()
}

fn path_of(inside: &Path) -> String {
    let inside = inside.with_extension("");
    let parts = inside.components();
    let parts = parts.map(|part| part.as_os_str().to_string_lossy().into_owned());
    parts.collect::<Vec<_>>().join("/")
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
