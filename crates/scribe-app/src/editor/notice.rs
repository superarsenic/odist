use scribe_core::ApplyError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    NotChanged,
    NotCut,
    TableTooLarge,
}

impl Notice {
    pub fn text(self) -> &'static str {
        match self {
            Self::NotChanged => "The text could not be changed.",
            Self::NotCut => "The text could not be copied, so it was not cut.",
            Self::TableTooLarge => "The table would become too large. Nothing was pasted.",
        }
    }
}

#[derive(Debug)]
pub enum Refusal {
    Damaged(ApplyError),
    TableTooLarge,
}

impl From<ApplyError> for Refusal {
    fn from(error: ApplyError) -> Self {
        Self::Damaged(error)
    }
}

impl From<&Refusal> for Notice {
    fn from(refusal: &Refusal) -> Self {
        match refusal {
            Refusal::Damaged(_) => Self::NotChanged,
            Refusal::TableTooLarge => Self::TableTooLarge,
        }
    }
}
