use scribe_core::{ColorChoice, Id, NamedColor, Rgb};
use serde_json::{Value, json};

const LOOKS: [&str; 8] = [
    "bold",
    "italic",
    "underline",
    "allCaps",
    "smallCaps",
    "strikethrough",
    "superscript",
    "subscript",
];
const LOOK_BITS: u64 = 0xff;
const FONT: u64 = 1 << 16;
const SIZE: u64 = 1 << 17;
const COLOR: u64 = 1 << 18;
const HIGHLIGHT: u64 = 1 << 19;
const OBJECT: u64 = 1 << 20;
const LINK: u64 = 1 << 21;
const STYLE: u64 = 1 << 22;
const ANNOTATIONS: u64 = 1 << 23;
const KNOWN_BITS: u64 =
    LOOK_BITS | FONT | SIZE | COLOR | HIGHLIGHT | OBJECT | LINK | STYLE | ANNOTATIONS;

const TENTHS: f64 = 10.0;
const EXACT_COLOR: u64 = 1 << 24;
const CHARACTER_STYLES: [&str; 3] = ["Emphasis", "Strong", "Code"];
const CUSTOM_STYLE: u8 = 0xff;
const ROLES: [&str; 4] = ["range", "insertion", "deletion", "formatting"];

const GROUP_BITS: u32 = 7;
const LAST_GROUP: u32 = 63;
const MORE_FOLLOWS: u8 = 0x80;

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..=LAST_GROUP).step_by(GROUP_BITS as usize) {
            let byte = self.byte()?;
            number |= u64::from(byte & !MORE_FOLLOWS) << shift;
            if byte & MORE_FOLLOWS == 0 {
                return Some(number);
            }
        }
        None
    }

    fn text(&mut self) -> Option<&'a str> {
        let length = usize::try_from(self.number()?).ok()?;
        std::str::from_utf8(self.take(length)?).ok()
    }

    fn id(&mut self) -> Option<Id> {
        Some(Id::from_bytes(self.take(16)?.try_into().ok()?))
    }

    fn color(&mut self) -> Option<Value> {
        let code = self.number()?;
        let named = usize::try_from(code).ok()?.checked_sub(1);
        let named = named.and_then(|index| NamedColor::ALL.get(index));
        let choice = match named {
            Some(color) => ColorChoice::Named(*color),
            None if code & !(EXACT_COLOR - 1) == EXACT_COLOR => {
                let [.., red, green, blue] = code.to_be_bytes();
                ColorChoice::Exact(Rgb { red, green, blue })
            }
            None => return None,
        };
        Some(choice.text().into())
    }

    fn object(&mut self) -> Option<Value> {
        let kind = self.text()?;
        let data = match self.text()? {
            "" => Value::Null,
            data => serde_json::from_str(data).ok()?,
        };
        Some(json!({ "type": kind, "data": data }))
    }

    fn character_style(&mut self) -> Option<Value> {
        match self.byte()? {
            CUSTOM_STYLE => Some(format!("custom:{}", self.id()?).into()),
            number => Some((*CHARACTER_STYLES.get(usize::from(number))?).into()),
        }
    }

    fn annotations(&mut self) -> Option<Value> {
        let count = self.number()?;
        let mut names = Vec::new();
        for _ in 0..count {
            let id = self.id()?;
            let role = ROLES.get(usize::from(self.byte()?))?;
            names.push(Value::from(format!("{role}:{id}")));
        }
        Some(names.into())
    }

    fn run(&mut self) -> Option<Value> {
        let length = self.number()?;
        let bits = self.number()?;
        if bits & !KNOWN_BITS != 0 {
            return None;
        }
        let looks = LOOKS.iter().enumerate();
        let looks = looks.filter(|(bit, _)| bits & (1 << bit) != 0);
        let looks: Vec<&str> = looks.map(|(_, name)| *name).collect();
        let mut run = json!({ "length": length, "marks": looks });
        type Read<'a> = fn(&mut Bytes<'a>) -> Option<Value>;
        let parts: [(u64, &str, Read<'a>); 8] = [
            (FONT, "font", |bytes| Some(bytes.text()?.into())),
            (SIZE, "size", |bytes| {
                let tenths = u16::try_from(bytes.number()?).ok()?;
                Some((f64::from(tenths) / TENTHS).into())
            }),
            (COLOR, "color", Self::color),
            (HIGHLIGHT, "highlight", Self::color),
            (OBJECT, "object", Self::object),
            (LINK, "link", |bytes| Some(bytes.text()?.into())),
            (STYLE, "style", Self::character_style),
            (ANNOTATIONS, "annotations", Self::annotations),
        ];
        for (bit, name, read) in parts {
            if bits & bit != 0 {
                run[name] = read(self)?;
            }
        }
        Some(run)
    }

    fn end<T>(self, read: T) -> Option<T> {
        self.0.is_empty().then_some(read)
    }
}

pub(super) fn read_runs(bytes: &[u8]) -> Option<Vec<Value>> {
    let mut bytes = Bytes(bytes);
    let count = bytes.number()?;
    let mut runs = Vec::new();
    for _ in 0..count {
        runs.push(bytes.run()?);
    }
    bytes.end(runs)
}

pub(super) fn read_annotations(bytes: &[u8]) -> Option<Value> {
    let mut bytes = Bytes(bytes);
    let annotations = bytes.annotations()?;
    bytes.end(annotations)
}

#[cfg(test)]
mod tests {
    use super::{read_annotations, read_runs};
    use serde_json::json;

    const ID: [u8; 16] = [0x11; 16];
    const ID_TEXT: &str = "11111111-1111-1111-1111-111111111111";

    #[test]
    fn every_part_of_a_run_is_read_in_its_order() {
        let bits: u64 = 0b1000_0001 | (0xff << 16);
        let mut bytes = vec![1, 0xac, 0x02];
        let mut rest = bits;
        while rest > 0x7f {
            bytes.push((rest & 0x7f) as u8 | 0x80);
            rest >>= 7;
        }
        bytes.push(rest as u8);
        bytes.extend(b"\x05Inter\x91\x01\x02");
        bytes.extend([0x83, 0x84, 0x84, 0x08]);
        bytes.extend(b"\x04a/b\xc3");
        assert_eq!(read_runs(&bytes), None, "a broken letter");
        bytes.pop();
        bytes.extend(b"c\x07{\"n\":1}\x03a:b\xff");
        bytes.extend(ID);
        bytes.push(1);
        bytes.extend(ID);
        bytes.push(2);
        let run = json!({
            "length": 300, "marks": ["bold", "subscript"], "font": "Inter", "size": 14.5,
            "color": "red", "highlight": "#010203", "object": {"type": "a/bc", "data": {"n": 1}},
            "link": "a:b", "style": format!("custom:{ID_TEXT}"),
            "annotations": [format!("deletion:{ID_TEXT}")],
        });
        assert_eq!(read_runs(&bytes), Some(vec![run]));
        for length in 0..bytes.len() {
            assert_eq!(read_runs(&bytes[..length]), None, "cut after {length}");
        }
        bytes.push(0);
        assert_eq!(read_runs(&bytes), None, "something follows");
    }

    #[test]
    fn unknown_bits_and_values_are_not_guessed() {
        assert_eq!(read_runs(&[0]), Some(vec![]));
        assert_eq!(read_runs(&[1, 1, 0x80, 0x02]), None, "bit 8");
        assert_eq!(read_runs(&[1, 1, 0x80, 0x80, 0x10, 0]), None, "colour 0");
        assert_eq!(read_runs(&[1, 1, 0x80, 0x80, 0x10, 8]), None, "colour 8");
        assert_eq!(read_runs(&[0xff; 12]), None);
        let role = [&[1][..], &ID, &[4]].concat();
        assert_eq!(read_annotations(&role), None);
        let mut role = role;
        role[17] = 0;
        let read = json!([format!("range:{ID_TEXT}")]);
        assert_eq!(read_annotations(&role), Some(read));
    }
}
