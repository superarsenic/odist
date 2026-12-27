use odist_core::ApplyError;
use odist_core::edit::{CommentError, RevisionError};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Comment(CommentError),
    HiddenChanges,
    ImagesRefused(Vec<String>),
    NothingChosen(String),
    NotChanged,
    NotCut,
    NotPasted,
    PastedAsText,
    PicturesLeftOut,
    Revision(RevisionError),
    TableTooLarge,
}

impl Notice {
    pub fn text(&self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::ImagesRefused(names) => {
                let names = names.join(", ");
                return Cow::Owned(format!(
                    "These files could not be read as images, or are larger than 64 MB: {names}"
                ));
            }
            Self::NothingChosen(error) => {
                return Cow::Owned(format!("The system's file window can't be opened: {error}"));
            }
            Self::Comment(error) => return Cow::Owned(error.to_string()),
            Self::Revision(error) => return Cow::Owned(error.to_string()),
            Self::HiddenChanges => "Hidden revisions still have changes.",
            Self::NotChanged => "The text could not be changed.",
            Self::NotCut => "The text could not be copied, so it was not cut.",
            Self::NotPasted => "The copied content could not be read. Nothing was pasted.",
            Self::PastedAsText => "Some of the formatting could not be read.",
            Self::PicturesLeftOut => "The pictures in the copied text were left out.",
            Self::TableTooLarge => "The table would become too large. Nothing was pasted.",
        })
    }
}

#[derive(Debug)]
pub enum Refusal {
    Comment(CommentError),
    Damaged(ApplyError),
    Revision(RevisionError),
    TableTooLarge,
}

impl From<ApplyError> for Refusal {
    fn from(error: ApplyError) -> Self {
        Self::Damaged(error)
    }
}

impl From<CommentError> for Refusal {
    fn from(error: CommentError) -> Self {
        Self::Comment(error)
    }
}

impl From<RevisionError> for Refusal {
    fn from(error: RevisionError) -> Self {
        Self::Revision(error)
    }
}

impl From<&Refusal> for Notice {
    fn from(refusal: &Refusal) -> Self {
        match refusal {
            Refusal::Comment(error) => Self::Comment(*error),
            Refusal::Damaged(_) => Self::NotChanged,
            Refusal::Revision(error) => Self::Revision(*error),
            Refusal::TableTooLarge => Self::TableTooLarge,
        }
    }
}
