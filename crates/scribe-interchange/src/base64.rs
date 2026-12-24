const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const PADDING: u8 = b'=';
const BITS_PER_LETTER: u32 = 6;
const LETTERS_PER_GROUP: usize = 4;
const BYTES_PER_GROUP: usize = 3;

pub fn encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(BYTES_PER_GROUP) * LETTERS_PER_GROUP);
    for group in bytes.chunks(BYTES_PER_GROUP) {
        let at = |index: usize| u32::from(group.get(index).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for index in 0..LETTERS_PER_GROUP {
            let shift = BITS_PER_LETTER * (LETTERS_PER_GROUP - 1 - index) as u32;
            let letter = ALPHABET[(bits >> shift) as usize % ALPHABET.len()];
            text.push(char::from(if index <= group.len() {
                letter
            } else {
                PADDING
            }));
        }
    }
    text
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    let letters = text.as_bytes();
    if !letters.len().is_multiple_of(LETTERS_PER_GROUP) {
        return None;
    }
    let padding = letters
        .iter()
        .rev()
        .take_while(|letter| **letter == PADDING)
        .count();
    if padding >= BYTES_PER_GROUP {
        return None;
    }
    let mut bytes = Vec::with_capacity(letters.len() / LETTERS_PER_GROUP * BYTES_PER_GROUP);
    for group in letters[..letters.len() - padding].chunks(LETTERS_PER_GROUP) {
        let mut bits = 0;
        for letter in group {
            bits = bits << BITS_PER_LETTER | value_of(*letter)?;
        }
        bits <<= BITS_PER_LETTER * (LETTERS_PER_GROUP - group.len()) as u32;
        let [_, group_bytes @ ..] = bits.to_be_bytes();
        let (held, unused) = group_bytes.split_at(group.len() - 1);
        if unused.iter().any(|byte| *byte != 0) {
            return None;
        }
        bytes.extend_from_slice(held);
    }
    Some(bytes)
}

fn value_of(letter: u8) -> Option<u32> {
    let value = match letter {
        b'A'..=b'Z' => letter - b'A',
        b'a'..=b'z' => letter - b'a' + 26,
        b'0'..=b'9' => letter - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    };
    Some(value.into())
}

#[cfg(test)]
mod tests {
    use super::{decode, encode};
    use proptest::prelude::*;

    #[test]
    fn the_examples_of_rfc_4648() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encode(bytes.as_bytes()), text);
            assert_eq!(decode(text).as_deref(), Some(bytes.as_bytes()));
        }
    }

    #[test]
    fn every_letter_of_the_alphabet_has_its_value() {
        let alphabet = std::str::from_utf8(super::ALPHABET).unwrap();
        let bytes = decode(alphabet).unwrap();
        assert_eq!(bytes[..6], [0x00, 0x10, 0x83, 0x10, 0x51, 0x87]);
        assert_eq!(bytes[42..], [0xE3, 0x9E, 0xBB, 0xF3, 0xDF, 0xBF]);
        assert_eq!(encode(&bytes), alphabet);
    }

    #[test]
    fn damaged_text_is_refused() {
        for text in [
            "Z", "Zg", "Zg=", "Z===", "====", "Zg==Zg==", "Zh==", "Zm9 ", "Zm9é",
        ] {
            assert_eq!(decode(text), None, "{text}");
        }
    }

    proptest! {
        #[test]
        fn decoding_gives_the_bytes_back(bytes in prop::collection::vec(any::<u8>(), 0..50)) {
            prop_assert_eq!(decode(&encode(&bytes)), Some(bytes));
        }

        #[test]
        fn any_text_is_safe_to_decode(text in "\\PC{0,20}") {
            decode(&text);
        }
    }
}
