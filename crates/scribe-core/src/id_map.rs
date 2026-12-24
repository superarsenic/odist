use crate::Id;
use rpds::HashTrieMapSync;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

const SPREADING_FACTOR: u64 = 0x9E37_79B9_7F4A_7C15;
const HALF_OF_THE_BITS: u32 = 32;

#[derive(Clone, Debug, Default)]
pub(crate) struct IdHasher(u64);

impl Hasher for IdHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(size_of::<u64>()) {
            let mut word = [0; size_of::<u64>()];
            for (target, byte) in word.iter_mut().zip(chunk) {
                *target = *byte;
            }
            self.write_u64(u64::from_le_bytes(word));
        }
    }

    fn write_u64(&mut self, word: u64) {
        let mixed = (self.0 ^ word).wrapping_mul(SPREADING_FACTOR);
        self.0 = mixed ^ (mixed >> HALF_OF_THE_BITS);
    }

    fn write_usize(&mut self, _length: usize) {}

    fn finish(&self) -> u64 {
        self.0
    }
}

pub(crate) type IdBuildHasher = BuildHasherDefault<IdHasher>;
pub(crate) type IdMap<V> = HashMap<Id, V, IdBuildHasher>;
pub(crate) type SharedIdMap<V> = HashTrieMapSync<Id, Arc<V>, IdBuildHasher>;

#[cfg(test)]
mod tests {
    use super::IdBuildHasher;
    use crate::Id;
    use std::collections::HashSet;
    use std::hash::BuildHasher;

    #[test]
    fn ids_made_one_after_another_get_different_hashes() {
        let hasher = IdBuildHasher::default();
        let hashes: Vec<u64> = (0..4096).map(|_| hasher.hash_one(Id::generate())).collect();
        assert_eq!(hashes.iter().collect::<HashSet<_>>().len(), hashes.len());
        let low_bits: HashSet<u64> = hashes.iter().map(|hash| hash % 4096).collect();
        let high_bits: HashSet<u64> = hashes.iter().map(|hash| hash >> 57).collect();
        assert!(low_bits.len() > 2000);
        assert_eq!(high_bits.len(), 128);
    }
}
