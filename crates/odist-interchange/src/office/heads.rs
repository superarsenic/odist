use super::book::Book;
use odist_core::{PageKind, PageNumberPosition, RunningNames, RunningPart};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    pub start: Vec<RunningPart>,
    pub center: Vec<RunningPart>,
    pub end: Vec<RunningPart>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heads {
    pub top: Head,
    pub bottom: Head,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChapterHeads {
    pub usual: Heads,
    pub left: Option<Heads>,
    pub first: Option<Heads>,
}

impl Head {
    pub fn is_empty(&self) -> bool {
        self.places().iter().all(|parts| parts.is_empty())
    }

    pub fn places(&self) -> [&[RunningPart]; 3] {
        [&self.start, &self.center, &self.end]
    }

    pub fn only_place(&self) -> Option<usize> {
        let places = self.places();
        let mut used = (0..places.len()).filter(|place| !places[*place].is_empty());
        used.next().filter(|_| used.next().is_none())
    }
}

impl Heads {
    pub fn at(&self, is_top: bool) -> &Head {
        if is_top { &self.top } else { &self.bottom }
    }
}

impl ChapterHeads {
    pub fn of(book: &Book, index: usize) -> Self {
        let setup = &book.setup;
        let names = RunningNames {
            project: book.project.into(),
            chapter: book
                .chapters
                .get(index)
                .map(|chapter| chapter.name.clone())
                .unwrap_or_default(),
        };
        let on = |page: PageKind| {
            use PageNumberPosition as At;
            let parts = |place| setup.running_parts(page, place, &names);
            Heads {
                top: Head {
                    start: parts(At::TopLeft),
                    center: parts(At::TopCenter),
                    end: parts(At::TopRight),
                },
                bottom: Head {
                    start: parts(At::BottomLeft),
                    center: parts(At::BottomCenter),
                    end: parts(At::BottomRight),
                },
            }
        };
        let usual = on(PageKind::default());
        let left_page = PageKind {
            is_left: true,
            ..PageKind::default()
        };
        let left = setup.left_pages_differ.then(|| on(left_page));
        let opening = |is_left| {
            on(PageKind {
                is_left,
                opens_chapter: true,
                opens_book: index == 0,
            })
        };
        let opens_on_the_left = index == 0 && setup.is_left_page(0);
        let is_usual =
            opening(false) == usual && left.as_ref().is_none_or(|left| opening(true) == *left);
        let first = (!is_usual).then(|| opening(opens_on_the_left));
        Self { usual, left, first }
    }
}

pub fn text_of(part: &RunningPart) -> Option<&str> {
    match part {
        RunningPart::Text(text) => Some(text),
        RunningPart::Number => None,
    }
}
