mod boxes;
mod character;
mod family;
mod json;
mod paragraph;
mod resolved;
mod settings;
mod table;

pub(crate) use boxes::one_line;
pub use boxes::{BoxChanges, BoxEdge, BoxLook, BoxStyleRef, BoxStyles};
pub use character::{
    CharacterChanges, CharacterLook, CharacterStyles, FIXED_WIDTH_FONT, TENTHS_OF_A_POINT,
    within_text_sizes,
};
pub use family::{StyleFamily, StyleKind};
pub use json::{LOOK_NAMES, MAX_STYLES_READ};
pub use paragraph::{
    LineSpacing, LineSpacingRule, MAX_INDENT, MAX_PARAGRAPH_SPACE, ParagraphChanges, ParagraphLook,
    ParagraphStyles,
};
pub use resolved::{ResolvedBox, ResolvedStyles, StyleSheet, Styles};
pub use settings::StyleSettings;
pub(crate) use table::number_up_to;
pub use table::{
    BorderLine, BuiltInTableStyle, LineStyle, MAX_BORDER_WIDTH, PartLines, PartLook, Shading,
    TablePart, TableStyle, TableStyles, built_in_table_styles,
};
