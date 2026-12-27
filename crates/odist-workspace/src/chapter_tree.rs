use crate::ProjectPath;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChapterRow<'a> {
    Folder {
        path: &'a str,
        depth: usize,
        is_open: bool,
    },
    Chapter {
        path: &'a ProjectPath,
        depth: usize,
    },
}

impl<'a> ChapterRow<'a> {
    pub fn path(&self) -> &'a str {
        match self {
            Self::Folder { path, .. } => path,
            Self::Chapter { path, .. } => path.as_str(),
        }
    }

    pub fn name(&self) -> &'a str {
        match self {
            Self::Folder { path, .. } => path.rsplit('/').next().unwrap_or(path),
            Self::Chapter { path, .. } => path.title(),
        }
    }

    pub const fn depth(&self) -> usize {
        match self {
            Self::Folder { depth, .. } | Self::Chapter { depth, .. } => *depth,
        }
    }
}

pub fn folders_around(chapter: &ProjectPath) -> impl Iterator<Item = &str> {
    let path = chapter.as_str();
    path.match_indices('/').map(|(end, _)| &path[..end])
}

pub fn chapter_rows<'a>(
    chapters: &'a [ProjectPath],
    is_open: impl Fn(&str) -> bool,
) -> Vec<ChapterRow<'a>> {
    let mut rows = Vec::new();
    let mut entered: Vec<(&str, bool)> = Vec::new();
    for chapter in chapters {
        let folders: Vec<&str> = folders_around(chapter).collect();
        let pairs = entered.iter().zip(&folders);
        let shared = pairs.take_while(|((one, _), other)| one == *other).count();
        entered.truncate(shared);
        for (depth, folder) in folders.into_iter().enumerate().skip(shared) {
            let is_visible = entered.last().is_none_or(|(_, shows)| *shows);
            let is_open = is_open(folder);
            if is_visible {
                rows.push(ChapterRow::Folder {
                    path: folder,
                    depth,
                    is_open,
                });
            }
            entered.push((folder, is_visible && is_open));
        }
        if entered.last().is_none_or(|(_, shows)| *shows) {
            rows.push(ChapterRow::Chapter {
                path: chapter,
                depth: entered.len(),
            });
        }
    }
    rows
}
