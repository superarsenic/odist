mod annotating;
mod blocks;
mod breaks;
mod builder;
mod callout;
mod captions;
mod copying;
mod deleting;
mod footnotes;
mod formatting;
mod fragment;
mod paragraphs;
mod removal;
mod settling;
mod typing;

pub use annotating::annotate;
pub use blocks::{TextReplacement, insert_blocks, remove_blocks, replace_text};
pub use captions::add_table_caption;
pub use deleting::{delete_backward, delete_forward, delete_selection};
pub(crate) use footnotes::changes_footnotes;
pub use footnotes::insert_footnote;
pub use formatting::{
    INDENT_STEP, change_formatting, change_indent, common_marks, set_alignment, set_attribute,
    set_style, set_text_columns, text_columns_of, toggle_look,
};
pub use fragment::{copy_fragment, paste_fragment};
pub use paragraphs::{break_paragraph, is_followed_by_body, split_paragraph};
pub use settling::settled;
pub use typing::{insert_line_break, insert_marked_text, insert_text, typing_marks};
