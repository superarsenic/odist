use std::fmt;
use std::hash::{Hash, Hasher};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Id(Uuid);

impl Id {
    pub const NIL: Self = Self(Uuid::nil());

    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }

    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(Uuid::from_bytes(bytes))
    }

    pub const fn to_bytes(self) -> [u8; 16] {
        *self.0.as_bytes()
    }

    pub fn parse(text: &str) -> Option<Self> {
        Uuid::try_parse(text).ok().map(Self)
    }
}

impl Hash for Id {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        hasher.write_u128(u128::from_le_bytes(self.to_bytes()));
    }
}

impl fmt::Display for Id {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.hyphenated().fmt(formatter)
    }
}

impl fmt::Debug for Id {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::Id;

    #[test]
    fn text_and_bytes_give_back_the_same_id() {
        let id = Id::generate();
        assert_eq!(Id::parse(&id.to_string()), Some(id));
        assert_eq!(Id::from_bytes(id.to_bytes()), id);
    }

    #[test]
    fn later_ids_sort_after_earlier_ones() {
        let ids: Vec<Id> = (0..100).map(|_| Id::generate()).collect();
        assert!(ids.is_sorted());
    }

    #[test]
    fn damaged_text_is_no_id() {
        assert_eq!(Id::parse("0198-not-an-id"), None);
    }
}
