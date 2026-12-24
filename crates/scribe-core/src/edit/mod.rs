mod annotating;
mod blocks;
mod breaks;
mod builder;
mod calculating;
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
mod table_cells;
mod table_rows;
mod table_shape;
mod typing;

pub use annotating::annotate;
pub use blocks::{TextReplacement, insert_blocks, remove_blocks, replace_text};
pub use calculating::{can_hold_formula, formula_at, set_formula, sum_cells};
pub use captions::add_table_caption;
pub use deleting::{delete_backward, delete_forward, delete_selection};
pub(crate) use footnotes::changes_footnotes;
pub use footnotes::insert_footnote;
pub use formatting::{
    INDENT_STEP, change_formatting, change_indent, common_marks, set_alignment, set_attribute,
    set_style, set_text_columns, text_columns_of, toggle_look,
};
pub use fragment::{copy_fragment, copy_table_part, paste_fragment, paste_nested};
pub use paragraphs::{break_paragraph, is_followed_by_body, split_paragraph};
pub use settling::settled;
pub use table_cells::insert_table_part;
pub use table_rows::{
    Side, delete_table, delete_table_columns, delete_table_rows, insert_table_column,
    insert_table_columns, insert_table_row, insert_table_rows,
};
pub use typing::{insert_line_break, insert_marked_text, insert_text, typing_marks};
