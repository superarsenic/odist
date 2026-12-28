use super::computer::OpeningNotes;
use odist_store::{Publication, StoreError};
use std::path::{Path, PathBuf};

const MOST_NAMED: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remedy {
    None,
    OpenAgain(PathBuf),
    OpenWithoutJournal(PathBuf),
    Rescue(PathBuf),
    SaveCopy(PathBuf),
    PutBack(PathBuf),
    Discard(PathBuf),
    ThrowAway(PathBuf),
    KeepOpen,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: &'static str,
    pub remedy: Remedy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub title: String,
    pub text: String,
    pub choices: Vec<Choice>,
}

const OK: Choice = Choice {
    label: "OK",
    remedy: Remedy::None,
};

pub fn title(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

pub fn name_of(path: &Path) -> String {
    let name = path.file_stem().or(path.file_name());
    name.unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub fn quoted(path: &Path) -> String {
    format!("“{}”", name_of(path))
}

fn folder_of(path: &Path) -> String {
    path.parent().unwrap_or(path).display().to_string()
}

pub fn in_plain_words(error: &StoreError) -> String {
    match error {
        StoreError::Missing => "The file is no longer there.".into(),
        StoreError::AlreadyExists => {
            "A file with this name exists already. Choose another name.".into()
        }
        StoreError::InUse => {
            "It is open in another window or program. Close it there and try again.".into()
        }
        StoreError::NotAnOdistFile => "This is not an Odist document.".into(),
        StoreError::OlderFormat(_) => "It has a format from an early version of Odist, which this \
             version can't open. The file was not changed."
            .into(),
        StoreError::NewerFormat(_) => {
            "It was made with a newer version of Odist. Open it with that version.".into()
        }
        StoreError::OtherType(name) => format!(
            "It is a chapter of the type “{name}”, which this version of Odist doesn't know. \
             The file was not changed."
        ),
        StoreError::Unreadable(detail) => {
            format!("The file is damaged. It was not changed. ({detail})")
        }
        StoreError::ForeignJournal => "Changes that were never put into the file lie beside it, \
             but they belong to another state of the file."
            .into(),
        StoreError::ReadOnly => "The file is write-protected.".into(),
        StoreError::DiskFull => "The disk is full. Free some space, and Odist saves again.".into(),
        StoreError::NotPublished(detail) => format!(
            "The changes are safe on this computer, but the folder can't be updated. ({detail})"
        ),
        StoreError::OtherDocument | StoreError::ChangeWithoutLog => {
            format!("Something went wrong inside Odist. ({error})")
        }
        StoreError::Unreachable(detail) => format!("The file can't be reached. ({detail})"),
    }
}

impl Problem {
    pub fn plain(title: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            choices: vec![OK],
        }
    }

    pub fn deletion(path: &Path) -> Self {
        Self {
            title: format!("Delete {}?", quoted(path)),
            text: "The chapter is moved to the trash.".into(),
            choices: vec![
                Choice {
                    label: "Move to trash",
                    remedy: Remedy::ThrowAway(path.to_owned()),
                },
                Choice {
                    label: "Cancel",
                    remedy: Remedy::None,
                },
            ],
        }
    }

    pub fn not_deleted(path: &Path, reason: String) -> Self {
        Self::plain(format!("{} was not deleted", quoted(path)), reason)
    }

    pub fn not_opened(path: &Path, error: &StoreError) -> Self {
        let mut problem = Self::plain(
            format!("{} can't be opened", quoted(path)),
            in_plain_words(error),
        );
        match error {
            StoreError::ForeignJournal => {
                problem.text += " You can open the file without them. \
                    They are kept beside it under another name.";
                problem.choices = vec![
                    Choice {
                        label: "Leave it closed",
                        remedy: Remedy::None,
                    },
                    Choice {
                        label: "Open without them",
                        remedy: Remedy::OpenWithoutJournal(path.to_owned()),
                    },
                ];
            }
            StoreError::Unreadable(_) | StoreError::NotAnOdistFile => {
                let damage = if *error == StoreError::NotAnOdistFile {
                    "The start of the file is damaged, or it is not an Odist document."
                } else {
                    "The file is damaged."
                };
                problem.text = format!(
                    "{damage} Odist can put everything that it can still read into a new chapter \
                     beside it. The damaged file is not changed."
                );
                problem.choices = vec![
                    Choice {
                        label: "Leave it closed",
                        remedy: Remedy::None,
                    },
                    Choice {
                        label: "Rescue the text",
                        remedy: Remedy::Rescue(path.to_owned()),
                    },
                ];
            }
            StoreError::InUse | StoreError::Unreachable(_) => problem.choices.push(Choice {
                label: "Try again",
                remedy: Remedy::OpenAgain(path.to_owned()),
            }),
            _ => {}
        }
        problem
    }

    pub fn journal_missing(path: &Path) -> Self {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        Self::plain(
            format!("{} may lack the newest changes", quoted(path)),
            format!(
                "It was not closed properly last time, and the file with its newest changes, \
                 “{file}-wal”, is missing. If you copied or moved the chapter, close it here, \
                 copy that file too and open the chapter again."
            ),
        )
    }

    pub fn write_protected(path: &Path) -> Self {
        let text = "You can read it, but changes can't be saved here. Save a copy to write in it.";
        Self {
            title: format!("{} is write-protected", quoted(path)),
            text: text.into(),
            choices: vec![
                OK,
                Choice {
                    label: "Save a copy…",
                    remedy: Remedy::SaveCopy(path.to_owned()),
                },
            ],
        }
    }

    pub fn unsaved(path: &Path, error: &StoreError) -> Self {
        let keep = Choice {
            label: "Keep it open",
            remedy: Remedy::KeepOpen,
        };
        let copy = Choice {
            label: "Save a copy…",
            remedy: Remedy::SaveCopy(path.to_owned()),
        };
        let discard = Choice {
            label: "Close and lose the changes",
            remedy: Remedy::Discard(path.to_owned()),
        };
        Self {
            title: format!("{} has changes that are not saved", quoted(path)),
            text: in_plain_words(error),
            choices: vec![keep, copy, discard],
        }
    }

    pub fn gone(path: &Path) -> Self {
        Self {
            title: format!("The file of {} has disappeared", quoted(path)),
            text: format!(
                "It was deleted or moved out of {}. Its text is now only in this window.",
                folder_of(path)
            ),
            choices: vec![
                Choice {
                    label: "Save it there again",
                    remedy: Remedy::PutBack(path.to_owned()),
                },
                Choice {
                    label: "Save a copy…",
                    remedy: Remedy::SaveCopy(path.to_owned()),
                },
                Choice {
                    label: "Close and lose the text",
                    remedy: Remedy::Discard(path.to_owned()),
                },
                Choice {
                    label: "Keep it open",
                    remedy: Remedy::KeepOpen,
                },
            ],
        }
    }
}

pub fn shortened(mut lines: Vec<String>) -> Vec<String> {
    let more = lines.len().saturating_sub(MOST_NAMED);
    lines.truncate(MOST_NAMED);
    if more > 0 {
        lines.push(format!("And {more} more."));
    }
    lines
}

pub fn conflict_text(path: &Path, copy: &Path) -> String {
    format!(
        "{} was also changed somewhere else. Your version stays, and the other one was kept as {}.",
        quoted(path),
        quoted(copy)
    )
}

pub fn publication_text(path: &Path, published: &Publication) -> Option<String> {
    let copy = published.conflict_copy.as_deref()?;
    Some(conflict_text(path, copy))
}

pub fn opening_problem(path: &Path, notes: &OpeningNotes) -> Option<Problem> {
    if notes.is_journal_missing {
        Some(Problem::journal_missing(path))
    } else if notes.is_read_only {
        Some(Problem::write_protected(path))
    } else {
        None
    }
}

pub fn opening_text(path: &Path, notes: &OpeningNotes) -> Option<String> {
    let mut texts = Vec::new();
    if notes.was_left_open {
        texts.push(format!(
            "Odist was not closed properly last time. Everything saved until then is back in {}.",
            quoted(path)
        ));
    }
    let leftover = &notes.leftover;
    let conflict = leftover.published.as_ref();
    texts.extend(conflict.and_then(|published| publication_text(path, published)));
    if leftover.is_still_unpublished {
        texts.push(format!(
            "Changes to {} are safe on this computer, but its folder can't be updated yet.",
            quoted(path)
        ));
    }
    if let Some(copy) = &leftover.damaged_copy {
        texts.push(format!(
            "The copy of {} on this computer was damaged. It was kept as {}.",
            quoted(path),
            copy.display()
        ));
    }
    (!texts.is_empty()).then(|| texts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_error() -> Vec<StoreError> {
        vec![
            StoreError::Missing,
            StoreError::AlreadyExists,
            StoreError::InUse,
            StoreError::NotAnOdistFile,
            StoreError::OlderFormat(20),
            StoreError::NewerFormat(200),
            StoreError::OtherType("map".into()),
            StoreError::Unreadable("row".into()),
            StoreError::ForeignJournal,
            StoreError::ReadOnly,
            StoreError::DiskFull,
            StoreError::Unreachable("gone".into()),
        ]
    }

    #[test]
    fn every_failure_to_open_names_the_chapter_and_can_be_left_alone() {
        for error in every_error() {
            let problem = Problem::not_opened(Path::new("book/One.odist"), &error);
            assert!(problem.title.contains("“One”"));
            assert!(problem.text.ends_with(['.', ')']), "{}", problem.text);
            let is_harmless = |choice: &Choice| choice.remedy == Remedy::None;
            assert!(problem.choices.first().is_some_and(is_harmless));
        }
    }

    #[test]
    fn a_choice_that_loses_text_is_never_the_first_one() {
        let path = Path::new("One.odist");
        let problems = every_error()
            .iter()
            .map(|error| Problem::unsaved(path, error))
            .chain([Problem::gone(path)])
            .collect::<Vec<_>>();
        for problem in problems {
            let is_loss = |choice: &Choice| matches!(choice.remedy, Remedy::Discard(_));
            let place = problem.choices.iter().position(is_loss);
            assert!(place.is_some_and(|place| place > 0));
            let copies = |choice: &Choice| matches!(choice.remedy, Remedy::SaveCopy(_));
            assert!(problem.choices.iter().any(copies));
        }
    }
}
