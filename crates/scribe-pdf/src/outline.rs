use crate::page::Place;
use krilla::outline::{Outline, OutlineNode};

const DEEPEST_LEVEL: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub title: String,
    pub level: usize,
    pub place: Place,
}

struct OpenEntry {
    level: usize,
    entry: OutlineNode,
}

#[derive(Default)]
struct Nesting {
    outline: Outline,
    open: Vec<OpenEntry>,
}

impl Nesting {
    fn close_last(&mut self) {
        let Some(OpenEntry { entry, .. }) = self.open.pop() else {
            return;
        };
        match self.open.last_mut() {
            Some(parent) => parent.entry.push_child(entry),
            None => self.outline.push_child(entry),
        }
    }

    fn close_from(&mut self, level: usize) {
        while self.open.last().is_some_and(|last| last.level >= level) {
            self.close_last();
        }
    }
}

pub(crate) fn outline_of(bookmarks: &[Bookmark], pages: usize) -> Outline {
    let mut nesting = Nesting::default();
    for bookmark in bookmarks {
        let level = bookmark.level.min(DEEPEST_LEVEL);
        nesting.close_from(level);
        let place = Place {
            page: bookmark.place.page.min(pages.saturating_sub(1)),
            ..bookmark.place
        };
        let is_topmost = nesting.open.is_empty();
        let entry = OutlineNode::new(bookmark.title.clone(), place.destination());
        nesting.open.push(OpenEntry {
            level,
            entry: entry.with_open(is_topmost),
        });
    }
    nesting.close_from(0);
    nesting.outline
}
