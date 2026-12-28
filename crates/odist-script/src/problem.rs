use mlua::Error;
use thiserror::Error;

const LONGEST_MESSAGE: usize = 300;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ScriptProblem {
    #[error("It took too long.")]
    Slow,
    #[error("It used too much memory.")]
    Memory,
    #[error("{0}")]
    Failed(String),
    #[error("It was stopped.")]
    Stopped,
}

fn is_out_of_memory(error: &Error) -> bool {
    match error {
        Error::MemoryError(_) => true,
        Error::CallbackError { cause, .. } | Error::WithContext { cause, .. } => {
            is_out_of_memory(cause)
        }
        _ => false,
    }
}

impl ScriptProblem {
    pub(crate) fn of(error: &Error) -> Self {
        if is_out_of_memory(error) {
            return Self::Memory;
        }
        let text = match error {
            Error::RuntimeError(text) => text.clone(),
            Error::SyntaxError { message, .. } => message.clone(),
            Error::CallbackError { cause, .. } => return Self::of(cause),
            other => other.to_string(),
        };
        let line = text.lines().next().unwrap_or_default().trim();
        Self::Failed(line.chars().take(LONGEST_MESSAGE).collect())
    }
}
