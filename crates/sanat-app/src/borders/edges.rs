use std::ops::BitOr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Edges(u8);

impl Edges {
    pub const NONE: Self = Self(0);
    pub const TOP: Self = Self(1);
    pub const RIGHT: Self = Self(2);
    pub const BOTTOM: Self = Self(4);
    pub const LEFT: Self = Self(8);
    pub const INSIDE_HORIZONTAL: Self = Self(16);
    pub const INSIDE_VERTICAL: Self = Self(32);
    pub const OUTSIDE: Self = Self(15);
    pub const INSIDE: Self = Self(48);
    pub const ALL: Self = Self(63);

    pub fn is_empty(self) -> bool {
        self == Self::NONE
    }

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn is_preset(self) -> bool {
        [Self::ALL, Self::OUTSIDE, Self::INSIDE].contains(&self)
    }

    pub fn toggled(self, other: Self) -> Self {
        Self(self.0 ^ other.0)
    }
}

impl BitOr for Edges {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}
