use crate::ProjectPath;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Before,
    After,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChapterOrder(Vec<String>);

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

pub fn neighbour_around<'a>(path: &'a str, moved: &str) -> Option<&'a str> {
    let folder = folder_of(moved);
    let below = match folder {
        "" => path,
        _ => path.strip_prefix(folder)?.strip_prefix('/')?,
    };
    let end = path.len() - below.len() + below.find('/').unwrap_or(below.len());
    Some(&path[..end])
}

fn siblings<'a>(chapters: &'a [ProjectPath], item: &str) -> Vec<&'a str> {
    let mut found: Vec<&str> = Vec::new();
    for chapter in chapters {
        let sibling = neighbour_around(chapter.as_str(), item);
        if let Some(sibling) = sibling.filter(|sibling| found.last() != Some(sibling)) {
            found.push(sibling);
        }
    }
    found
}

fn put(items: &mut Vec<&str>, item: &str, next_to: &str, place: Place) -> bool {
    let position = |items: &[&str], path: &str| items.iter().position(|one| *one == path);
    let Some(from) = position(items, item).filter(|_| item != next_to) else {
        return false;
    };
    let moved = items.remove(from);
    let to = position(items, next_to).map(|index| match place {
        Place::Before => index,
        Place::After => index + 1,
    });
    items.insert(to.unwrap_or(from), moved);
    to.is_some_and(|to| to != from)
}

impl ChapterOrder {
    pub fn from_json(value: &Value) -> Self {
        let paths = value.as_array().into_iter().flatten();
        let paths = paths.filter_map(Value::as_str).map(str::to_owned);
        Self(paths.collect())
    }

    pub fn to_json(&self) -> Value {
        self.0.clone().into()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn arranged(&self, mut chapters: Vec<ProjectPath>) -> Vec<ProjectPath> {
        if self.0.is_empty() {
            return chapters;
        }
        let ranks: HashMap<&str, usize> = self
            .0
            .iter()
            .enumerate()
            .map(|(rank, path)| (path.as_str(), rank))
            .collect();
        let mut natural: HashMap<String, usize> = HashMap::new();
        for (index, chapter) in chapters.iter().enumerate() {
            for item in parts_of(chapter.as_str()) {
                natural.entry(item.to_owned()).or_insert(index);
            }
        }
        chapters.sort_by_cached_key(|chapter| {
            let places = parts_of(chapter.as_str()).map(|item| {
                let rank = ranks.get(item).copied().unwrap_or(usize::MAX);
                (rank, natural.get(item).copied())
            });
            places.collect::<Vec<_>>()
        });
        chapters
    }

    pub fn after_moving(
        &self,
        chapters: &[ProjectPath],
        item: &str,
        next_to: &str,
        place: Place,
    ) -> Option<Self> {
        let mut items = siblings(chapters, item);
        put(&mut items, item, next_to, place).then(|| self.with(item, &items))
    }

    pub fn after_stepping(
        &self,
        chapters: &[ProjectPath],
        item: &str,
        place: Place,
    ) -> Option<Self> {
        let items = siblings(chapters, item);
        let index = items.iter().position(|one| *one == item)?;
        let next = match place {
            Place::Before => index.checked_sub(1)?,
            Place::After => index + 1,
        };
        self.after_moving(chapters, item, items.get(next)?, place)
    }

    fn with(&self, item: &str, items: &[&str]) -> Self {
        let folder = folder_of(item);
        let others = self.0.iter().filter(|path| folder_of(path) != folder);
        let items = items.iter().map(|item| (*item).to_owned());
        Self(others.cloned().chain(items).collect())
    }

    pub fn after_renaming(&self, from: &ProjectPath, to: &ProjectPath) -> Self {
        let renamed = self.0.iter().map(|path| {
            if path == from.as_str() {
                to.as_str().to_owned()
            } else {
                path.clone()
            }
        });
        Self(renamed.collect())
    }

    pub fn with_copy(&self, original: &ProjectPath, copy: &ProjectPath) -> Self {
        let mut paths = self.0.clone();
        paths.retain(|path| path != copy.as_str());
        if let Some(index) = paths.iter().position(|path| path == original.as_str()) {
            paths.insert(index + 1, copy.as_str().to_owned());
        }
        Self(paths)
    }
}

fn parts_of(path: &str) -> impl Iterator<Item = &str> {
    let folders = path.match_indices('/').map(|(end, _)| &path[..end]);
    folders.chain(std::iter::once(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<ProjectPath> {
        let paths = names.iter().map(|name| ProjectPath::new(name).unwrap());
        paths.collect()
    }

    #[test]
    fn a_moved_chapter_keeps_its_place_and_new_ones_come_last() {
        let listed = paths(&["a", "b", "c"]);
        let order = ChapterOrder::default();
        assert_eq!(order.arranged(listed.clone()), listed);
        let order = order
            .after_moving(&listed, "c", "a", Place::Before)
            .unwrap();
        assert_eq!(order.arranged(listed), paths(&["c", "a", "b"]));
        let more = paths(&["a", "aa", "b", "c", "d"]);
        assert_eq!(order.arranged(more), paths(&["c", "a", "b", "aa", "d"]));
        assert_eq!(ChapterOrder::from_json(&order.to_json()), order);
    }

    #[test]
    fn folders_move_as_a_whole_and_have_an_order_of_their_own() {
        let listed = paths(&["one/x", "one/y", "two/z", "last"]);
        let order = ChapterOrder::default();
        let order = order.after_stepping(&listed, "two", Place::Before).unwrap();
        let now = order.arranged(listed);
        assert_eq!(now, paths(&["two/z", "one/x", "one/y", "last"]));
        let order = order.after_stepping(&now, "one/y", Place::Before).unwrap();
        let now = order.arranged(now);
        assert_eq!(now, paths(&["two/z", "one/y", "one/x", "last"]));
        assert_eq!(order.after_stepping(&now, "one/y", Place::Before), None);
        assert_eq!(order.after_stepping(&now, "last", Place::After), None);
    }

    #[test]
    fn a_place_that_changes_nothing_is_no_move() {
        let listed = paths(&["a", "b", "in/c"]);
        let order = ChapterOrder::default();
        for (item, next_to, place) in [
            ("a", "b", Place::Before),
            ("b", "a", Place::After),
            ("a", "a", Place::After),
            ("a", "in/c", Place::After),
            ("missing", "a", Place::After),
        ] {
            assert_eq!(order.after_moving(&listed, item, next_to, place), None);
        }
    }

    #[test]
    fn renamed_and_copied_chapters_stay_where_they_are() {
        let listed = paths(&["a", "b", "c"]);
        let order = ChapterOrder::default();
        let order = order
            .after_moving(&listed, "c", "a", Place::Before)
            .unwrap();
        let [c, z] = ["c", "z"].map(|name| ProjectPath::new(name).unwrap());
        let renamed = order.after_renaming(&c, &z);
        assert_eq!(
            renamed.arranged(paths(&["a", "b", "z"])),
            paths(&["z", "a", "b"])
        );
        let copied = order.with_copy(&c, &z);
        let all = paths(&["a", "b", "c", "z"]);
        assert_eq!(copied.arranged(all), paths(&["c", "z", "a", "b"]));
    }

    #[test]
    fn the_neighbour_is_the_part_of_a_path_beside_the_moved_one() {
        assert_eq!(neighbour_around("in/deep/a", "b"), Some("in"));
        assert_eq!(neighbour_around("in/deep/a", "in/b"), Some("in/deep"));
        assert_eq!(neighbour_around("a", "in/b"), None);
        assert_eq!(neighbour_around("inner/a", "in/b"), None);
    }
}
