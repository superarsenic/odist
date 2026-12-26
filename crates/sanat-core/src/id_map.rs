use crate::Id;
use rpds::{HashTrieMapSync, HashTrieSetSync};
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::{Arc, OnceLock};

const MIXER: u64 = 0x9E37_79B9_7F4A_7C15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seed {
    first: u64,
    second: u64,
}

impl Seed {
    fn of_this_process() -> Self {
        static SEED: OnceLock<Seed> = OnceLock::new();
        *SEED.get_or_init(|| {
            let source = RandomState::new();
            Self {
                first: source.hash_one(0),
                second: source.hash_one(1),
            }
        })
    }
}

#[derive(Clone, Debug)]
pub struct IdBuildHasher(Seed);

impl Default for IdBuildHasher {
    fn default() -> Self {
        Self(Seed::of_this_process())
    }
}

impl BuildHasher for IdBuildHasher {
    type Hasher = IdHasher;

    fn build_hasher(&self) -> IdHasher {
        IdHasher {
            seed: self.0,
            hash: 0,
        }
    }
}

pub struct IdHasher {
    seed: Seed,
    hash: u64,
}

impl Hasher for IdHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(size_of::<u128>()) {
            let mut word = [0; size_of::<u128>()];
            for (target, byte) in word.iter_mut().zip(chunk) {
                *target = *byte;
            }
            self.write_u128(u128::from_le_bytes(word));
        }
    }

    fn write_u128(&mut self, word: u128) {
        let [low, high] = halves(word);
        self.hash = folded_product(low ^ self.seed.first, high ^ self.seed.second ^ self.hash);
    }

    fn finish(&self) -> u64 {
        folded_product(self.hash ^ self.seed.first, MIXER)
    }
}

fn folded_product(one: u64, other: u64) -> u64 {
    let [low, high] = halves(u128::from(one) * u128::from(other));
    low ^ high
}

fn halves(word: u128) -> [u64; 2] {
    let low = word & u128::from(u64::MAX);
    [low, word >> u64::BITS].map(|half| half as u64)
}

pub type IdMap<V> = HashMap<Id, V, IdBuildHasher>;
pub(crate) type SharedIdSet = HashTrieSetSync<Id, IdBuildHasher>;
pub(crate) type SharedIdMap<V> = HashTrieMapSync<Id, Arc<V>, IdBuildHasher>;

#[cfg(test)]
mod tests {
    use super::{IdBuildHasher, Seed, SharedIdMap};
    use crate::{Annotation, Document, Id, Node, StructureError, Text};
    use std::collections::HashSet;
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    use std::sync::Arc;

    const COUNT: u64 = 4096;

    fn seeded(first: u64, second: u64) -> IdBuildHasher {
        IdBuildHasher(Seed { first, second })
    }

    fn distinct(hashes: impl Iterator<Item = u64>) -> usize {
        hashes.collect::<HashSet<u64>>().len()
    }

    fn assert_spread(hasher: &IdBuildHasher, ids: &[Id]) {
        let hashes: Vec<u64> = ids.iter().map(|id| hasher.hash_one(id)).collect();
        assert_eq!(distinct(hashes.iter().copied()), ids.len());
        assert!(distinct(hashes.iter().map(|hash| hash % COUNT)) > ids.len() / 2);
        assert_eq!(distinct(hashes.iter().map(|hash| hash >> 57)), 128);
    }

    #[test]
    fn ids_made_one_after_another_spread_out() {
        let ids: Vec<Id> = (0..COUNT).map(|_| Id::generate()).collect();
        assert_spread(&IdBuildHasher::default(), &ids);
    }

    #[test]
    fn ids_made_to_collide_spread_out_under_a_seed() {
        let ids: Vec<Id> = (0..COUNT)
            .map(|number| Id::from_bytes((u128::from(number) << u64::BITS).to_le_bytes()))
            .collect();
        let unseeded = seeded(0, 0);
        assert_eq!(distinct(ids.iter().map(|id| unseeded.hash_one(id))), 1);
        assert_spread(&seeded(0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344), &ids);
        assert_spread(&IdBuildHasher::default(), &ids);
    }

    #[test]
    fn ids_spread_out_under_every_seed() {
        const SEEDS: u64 = 200;
        let ids: Vec<Id> = (0..COUNT)
            .map(|number| Id::from_bytes((u128::from(number) << u64::BITS).to_le_bytes()))
            .collect();
        let number = |index: u64| BuildHasherDefault::<DefaultHasher>::default().hash_one(index);
        for seed in 0..SEEDS {
            assert_spread(&seeded(number(2 * seed), number(2 * seed + 1)), &ids);
        }
        assert_spread(&seeded(1 << 63, 0), &ids);
        assert_spread(&seeded(1, 0), &ids);
    }

    #[test]
    fn every_map_of_a_process_has_the_same_seed() {
        assert_eq!(IdBuildHasher::default().0, IdBuildHasher::default().0);
    }

    fn document_with(hasher: &IdBuildHasher, roots: &[Node], lost: &[Node]) -> Document {
        let mut document = Document::empty(Id::NIL);
        document.nodes = SharedIdMap::new_with_hasher_and_ptr_kind(hasher.clone());
        document.annotations = SharedIdMap::new_with_hasher_and_ptr_kind(hasher.clone());
        document.roots = roots.iter().map(|node| node.id).collect();
        for node in roots.iter().chain(lost) {
            document.nodes.insert_mut(node.id, Arc::new(node.clone()));
            let annotation = Annotation {
                id: node.id,
                kind: "comment".into(),
                author: Id::NIL,
                created_ms: 0,
                parent: None,
                text: "".into(),
                former_look: None,
                data: serde_json::Value::Null,
            };
            document
                .annotations
                .insert_mut(annotation.id, Arc::new(annotation));
        }
        document
    }

    #[test]
    fn nothing_depends_on_the_order_in_which_maps_are_walked() {
        let nodes: Vec<Node> = (0..100).map(|_| Node::paragraph(Text::default())).collect();
        let (one, other) = (seeded(3, 5), seeded(0x1234_5678_9ABC_DEF1, 77));
        let first = document_with(&one, &nodes, &[]);
        let second = document_with(&other, &nodes, &[]);
        let walked = |document: &Document| -> Vec<Id> { document.nodes.keys().copied().collect() };
        assert_ne!(walked(&first), walked(&second));
        assert_eq!(first, second);
        let ids: Vec<Id> = nodes.iter().map(|node| node.id).collect();
        for document in [first, second] {
            let listed: Vec<Id> = document.annotations().map(|entry| entry.id).collect();
            assert_eq!(listed, ids);
        }
        for hasher in [one, other] {
            let damaged = document_with(&hasher, &nodes[..50], &nodes[50..]);
            let expected = StructureError::UnreachableNode(nodes[50].id);
            assert_eq!(damaged.validate(), Err(expected));
        }
    }
}
