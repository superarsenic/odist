mod blocks;
mod breaks;
mod builder;
mod callout;
mod deleting;
mod formatting;
mod paragraphs;
mod removal;
mod typing;

pub use blocks::{TextReplacement, insert_blocks, remove_blocks, replace_text};
pub use deleting::{delete_backward, delete_forward, delete_selection};
pub use formatting::{
    change_formatting, common_marks, set_alignment, set_attribute, set_style, set_text_columns,
    text_columns_of, toggle_look,
};
pub use paragraphs::{break_paragraph, is_followed_by_body, split_paragraph};
pub use typing::{insert_line_break, insert_marked_text, insert_text, typing_marks};
