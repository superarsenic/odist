use crate::Id;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CharOffset(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteOffset(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    pub node: Id,
    pub offset: CharOffset,
}

impl Position {
    pub const fn new(node: Id, offset: u32) -> Self {
        Self {
            node,
            offset: CharOffset(offset),
        }
    }
}
