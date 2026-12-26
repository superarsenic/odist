pub(crate) type PositionKey = Box<[u8]>;

const OPEN_LOW: u16 = 0;
const OPEN_HIGH: u16 = 256;
const SMALLEST_DIGIT: u16 = 1;
const SMALLEST_FINAL_DIGIT: u8 = 2;
const MIDDLE_DIGIT: u16 = 128;
const SPREAD_RADIX: u128 = 254;

fn push(key: &mut Vec<u8>, digit: u16) {
    key.extend(u8::try_from(digit));
}

pub(crate) fn is_usable(key: &[u8]) -> bool {
    !key.contains(&0) && key.last().is_some_and(|last| *last >= SMALLEST_FINAL_DIGIT)
}

pub(crate) fn key_between(before: Option<&[u8]>, after: Option<&[u8]>) -> PositionKey {
    let digit_of = |key: Option<&[u8]>, index: usize, open: u16| match key {
        Some(key) => key.get(index).map_or(OPEN_LOW, |digit| u16::from(*digit)),
        None => open,
    };
    let (mut lower, mut upper) = (before, after);
    let mut key = Vec::new();
    for index in 0.. {
        let low = digit_of(lower, index, OPEN_LOW);
        let high = digit_of(upper, index, OPEN_HIGH);
        if high == low && low != OPEN_LOW {
            push(&mut key, low);
            continue;
        }
        if high <= low {
            push(&mut key, MIDDLE_DIGIT);
            break;
        }
        if high - low >= 2 {
            let digit = match (low, high) {
                (OPEN_LOW, OPEN_HIGH) => MIDDLE_DIGIT,
                (OPEN_LOW, high) => high - 1,
                (low, _) => low + 1,
            };
            push(&mut key, digit);
            if digit < u16::from(SMALLEST_FINAL_DIGIT) {
                push(&mut key, MIDDLE_DIGIT);
            }
            break;
        }
        if low == OPEN_LOW {
            push(&mut key, SMALLEST_DIGIT);
            lower = None;
        } else {
            push(&mut key, low);
            upper = None;
        }
    }
    key.into()
}

pub(crate) fn spread_keys(count: usize) -> impl Iterator<Item = PositionKey> {
    let count = count as u128;
    let mut width = 1;
    let mut range = SPREAD_RADIX;
    while range <= count {
        range *= SPREAD_RADIX;
        width += 1;
    }
    (1..=count).map(move |index| {
        let mut value = index * range / (count + 1);
        let mut key = Vec::with_capacity(width);
        for _ in 0..width {
            let digit = u8::try_from(value % SPREAD_RADIX).unwrap_or_default();
            key.push(digit + SMALLEST_FINAL_DIGIT);
            value /= SPREAD_RADIX;
        }
        key.reverse();
        key.into()
    })
}

#[cfg(test)]
mod tests {
    use super::{PositionKey, is_usable, key_between, spread_keys};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn keys_always_sort_between_their_neighbours(
            places in prop::collection::vec(any::<prop::sample::Index>(), 1..1500)
        ) {
            let mut keys: Vec<PositionKey> = Vec::new();
            for place in places {
                let index = place.index(keys.len() + 1);
                let before = index.checked_sub(1).map(|index| &*keys[index]);
                let after = keys.get(index).map(|key| &**key);
                let key = key_between(before, after);
                prop_assert!(before.is_none_or(|before| before < &*key));
                prop_assert!(after.is_none_or(|after| &*key < after));
                prop_assert!(is_usable(&key));
                keys.insert(index, key);
            }
        }
    }

    #[test]
    fn keys_stay_short_for_typical_editing() {
        let mut last = key_between(None, None);
        for _ in 0..10_000 {
            last = key_between(Some(&last), None);
        }
        assert!(last.len() <= 80);
        let mut inside = key_between(None, None);
        let end = key_between(Some(&inside), None);
        let mut front = inside.clone();
        for _ in 0..1000 {
            inside = key_between(Some(&inside), Some(&end));
            front = key_between(None, Some(&front));
        }
        assert!(inside.len() <= 10 && front.len() <= 10);
    }

    #[test]
    fn spread_keys_are_sorted_distinct_and_compact() {
        for count in [0, 1, 253, 254, 5_000, 70_000] {
            let keys: Vec<PositionKey> = spread_keys(count).collect();
            assert_eq!(keys.len(), count);
            assert!(keys.is_sorted_by(|one, next| one < next));
            assert!(keys.iter().all(|key| key.len() <= 3 && is_usable(key)));
        }
    }
}
