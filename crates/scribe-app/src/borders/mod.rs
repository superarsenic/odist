mod choice;
mod commands;
mod edges;
mod line;
mod picker;

pub use choice::{BorderAction, BorderChoice, BorderEdit, THICKEST, THINNEST, WIDTH_STEP};
pub use commands::{
    COLOR_COMMANDS, EDGE_COMMANDS, EDGES_CONTEXT, EdgeCommand, LINE_COMMANDS, PenCommand,
    WIDTH_COMMANDS, action_of, commands, shortcuts,
};
pub use edges::Edges;
pub use line::{BorderChange, BorderLine, LineKind, Rgb, SharedLook};
pub use picker::{BorderPicker, BorderTarget, bind_keys};
