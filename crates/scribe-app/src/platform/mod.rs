mod clipboard;
mod dialogs;
mod folders;
mod language;
mod trash;

pub use clipboard::{Clipboard, MemoryClipboard, SystemClipboard, clipboard, use_clipboard};
pub use dialogs::{Chosen, FileDialogs, SystemDialogs, dialogs, use_dialogs};
pub use folders::{Folders, FoldersOfThisComputer};
pub use language::{Language, LanguageOfSystem, language, use_language};
pub use trash::{SystemTrash, Trash, trash, use_trash};
