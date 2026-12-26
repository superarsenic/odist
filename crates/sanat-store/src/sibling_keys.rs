use crate::position_key::{PositionKey, is_usable, key_between, spread_keys};

pub(crate) const LONGEST_KEY: usize = 24;

pub(crate) fn missing_keys(known: &[Option<&[u8]>]) -> Vec<(usize, PositionKey)> {
    keys_between_the_kept(known).unwrap_or_else(|| spread_keys(known.len()).enumerate().collect())
}

fn keys_between_the_kept(known: &[Option<&[u8]>]) -> Option<Vec<(usize, PositionKey)>> {
    let kept = longest_rising(known);
    if kept.is_empty() {
        return None;
    }
    let mut next_kept = kept.iter().peekable();
    let mut previous: Option<PositionKey> = None;
    let mut added = Vec::new();
    for (index, key) in known.iter().enumerate() {
        if next_kept.next_if_eq(&&index).is_some() {
            previous = key.map(Into::into);
            continue;
        }
        let upper = next_kept.peek().and_then(|index| *known.get(**index)?);
        let key = key_between(previous.as_deref(), upper);
        if key.len() > LONGEST_KEY {
            return None;
        }
        previous = Some(key.clone());
        added.push((index, key));
    }
    Some(added)
}

fn longest_rising(known: &[Option<&[u8]>]) -> Vec<usize> {
    let mut ends: Vec<(&[u8], usize)> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(known.len());
    for (index, key) in known.iter().enumerate() {
        let Some(key) = key.filter(|key| is_usable(key)) else {
            before.push(None);
            continue;
        };
        let length = ends.partition_point(|(end, _)| *end < key);
        let previous = length.checked_sub(1).and_then(|length| ends.get(length));
        before.push(previous.map(|(_, index)| *index));
        match ends.get_mut(length) {
            Some(end) => *end = (key, index),
            None => ends.push((key, index)),
        }
    }
    let last = ends.last().map(|(_, index)| *index);
    let chain = std::iter::successors(last, |index| before.get(*index).copied().flatten());
    let mut kept: Vec<usize> = chain.collect();
    kept.reverse();
    kept
}

#[cfg(test)]
mod tests {
    use super::{LONGEST_KEY, PositionKey, missing_keys};
    use proptest::prelude::*;

    fn all_keys(known: &[Option<&[u8]>]) -> Vec<PositionKey> {
        let mut keys: Vec<Option<PositionKey>> =
            known.iter().map(|key| key.map(Into::into)).collect();
        for (index, key) in missing_keys(known) {
            keys[index] = Some(key);
        }
        keys.into_iter().map(Option::unwrap).collect()
    }

    #[test]
    fn moving_one_sibling_gives_a_new_key_to_it_alone() {
        let keys = all_keys(&[None; 100]);
        for (from, to) in [(0, 99), (99, 0), (40, 60), (60, 40)] {
            let mut moved: Vec<Option<&[u8]>> = keys.iter().map(|key| Some(&**key)).collect();
            let key = moved.remove(from);
            moved.insert(to, key);
            let changed: Vec<usize> = missing_keys(&moved).iter().map(|(at, _)| *at).collect();
            assert_eq!(changed, [to]);
        }
    }

    #[test]
    fn keys_stay_bounded_however_often_one_spot_is_used() {
        type Next = fn(usize, usize) -> usize;
        let spots: [(&str, usize, Next); 4] = [
            ("downwards", 10_000, |_, last| last + 1),
            ("upwards", 2_000, |_, last| last),
            ("to and fro", 2_000, |count, last| last + count % 2),
            ("at the end", 2_000, |count, _| count),
        ];
        for (name, inserts, next) in spots {
            let mut keys = all_keys(&[None; 10]);
            let (mut spot, mut written, mut longest) = (4, 0, 0);
            for _ in 0..inserts {
                spot = next(keys.len(), spot);
                let mut known: Vec<Option<&[u8]>> = keys.iter().map(|key| Some(&**key)).collect();
                known.insert(spot, None);
                let added = missing_keys(&known);
                written += added.len();
                keys.insert(spot, PositionKey::default());
                for (index, key) in added {
                    longest = longest.max(key.len());
                    keys[index] = key;
                }
            }
            println!(
                "{name}, {inserts} times: longest key {longest} bytes, {written} rows written"
            );
            assert!(keys.is_sorted_by(|one, next| one < next));
            assert!(longest <= LONGEST_KEY);
        }
    }

    proptest! {
        #[test]
        fn siblings_always_end_up_in_order(
            known in prop::collection::vec(
                prop::option::of(prop::collection::vec(0_u8..6, 0..4)), 0..60)
        ) {
            let known: Vec<Option<&[u8]>> = known.iter().map(Option::as_deref).collect();
            prop_assert!(all_keys(&known).is_sorted_by(|one, next| one < next));
        }
    }
}
