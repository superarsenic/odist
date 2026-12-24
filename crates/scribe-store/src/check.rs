use rusqlite::Row;
use rusqlite::types::ValueRef;
use sha2::{Digest, Sha256};

const VALUE_LENGTH: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CheckValue(u128);

impl CheckValue {
    pub(crate) fn with(self, row: Self) -> Self {
        Self(self.0.wrapping_add(row.0))
    }

    pub(crate) fn without(self, row: Self) -> Self {
        Self(self.0.wrapping_sub(row.0))
    }

    pub(crate) fn to_bytes(self) -> [u8; VALUE_LENGTH] {
        self.0.to_be_bytes()
    }

    pub(crate) fn from_bytes(bytes: [u8; VALUE_LENGTH]) -> Self {
        Self(u128::from_be_bytes(bytes))
    }

    pub(crate) fn of_fields<'a>(
        table: &str,
        fields: impl IntoIterator<Item = Option<&'a [u8]>>,
    ) -> Self {
        let mut hash = Sha256::new();
        hash.update((table.len() as u64).to_be_bytes());
        hash.update(table);
        for field in fields {
            match field {
                None => hash.update([0]),
                Some(bytes) => {
                    hash.update([1]);
                    hash.update((bytes.len() as u64).to_be_bytes());
                    hash.update(bytes);
                }
            }
        }
        let digest = hash.finalize();
        let value = digest.iter().take(VALUE_LENGTH);
        Self(value.fold(0, |value, byte| value << u8::BITS | u128::from(*byte)))
    }

    pub(crate) fn of_row(table: &str, row: &Row, columns: usize) -> rusqlite::Result<Self> {
        let mut numbers = vec![[0; size_of::<i64>()]; columns];
        for (column, number) in numbers.iter_mut().enumerate() {
            if let ValueRef::Integer(value) = row.get_ref(column)? {
                *number = value.to_be_bytes();
            }
        }
        let fields = numbers.iter().enumerate().map(|(column, number)| {
            Ok(match row.get_ref(column)? {
                ValueRef::Text(bytes) | ValueRef::Blob(bytes) => Some(bytes),
                ValueRef::Integer(_) | ValueRef::Real(_) => Some(&number[..]),
                ValueRef::Null => None,
            })
        });
        let fields: rusqlite::Result<Vec<Option<&[u8]>>> = fields.collect();
        Ok(Self::of_fields(table, fields?))
    }
}

#[cfg(test)]
mod tests {
    use super::CheckValue;

    #[test]
    fn the_order_of_rows_does_not_matter_but_every_field_does() {
        let row = |fields: &[Option<&[u8]>]| CheckValue::of_fields("t", fields.iter().copied());
        let (one, two) = (row(&[Some(b"ab"), None]), row(&[Some(b"a"), Some(b"b")]));
        let both = CheckValue::default().with(one).with(two);
        assert_eq!(both, CheckValue::default().with(two).with(one));
        assert_eq!(both.without(one), CheckValue::default().with(two));
        assert_eq!(CheckValue::from_bytes(both.to_bytes()), both);
        let different = [
            one,
            two,
            row(&[Some(b"ab"), Some(b"")]),
            row(&[None, Some(b"ab")]),
            row(&[Some(b"ab")]),
            CheckValue::of_fields("u", [Some(&b"ab"[..]), None]),
        ];
        for (index, value) in different.iter().enumerate() {
            assert!(!different[..index].contains(value));
        }
    }
}
