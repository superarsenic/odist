use std::fmt;

const FORBIDDEN: &str = "<>:\"|?*";
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
const NUMBERED_DEVICES: [&str; 2] = ["com", "lpt"];
const DEVICE_NUMBERS: &str = "0123456789¹²³";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImagePath(String);

impl ImagePath {
    pub fn from_address(address: &str) -> Option<Self> {
        let decoded = without_percent_signs(address)?.replace('\\', "/");
        if decoded.starts_with('/') {
            return None;
        }
        let parts = decoded.split('/');
        let parts: Vec<&str> = parts.filter(|part| !matches!(*part, "" | ".")).collect();
        let is_at_home = parts.first().is_none_or(|first| first.starts_with('~'));
        let is_usable = !is_at_home && parts.iter().all(|part| is_plain_name(part));
        is_usable.then(|| Self(parts.join("/")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ImagePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn is_plain_name(part: &str) -> bool {
    let is_allowed = |letter: char| !letter.is_control() && !FORBIDDEN.contains(letter);
    part.chars().all(is_allowed) && !part.ends_with(['.', ' ']) && !names_a_device(part)
}

fn names_a_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part);
    let stem = stem.trim_end().to_ascii_lowercase();
    let is_numbered = |device: &str| {
        let number = stem.strip_prefix(device);
        let mut number = number.unwrap_or_default().chars();
        let is_digit = number
            .next()
            .is_some_and(|digit| DEVICE_NUMBERS.contains(digit));
        is_digit && number.next().is_none()
    };
    DEVICES.contains(&stem.as_str()) || NUMBERED_DEVICES.iter().any(|device| is_numbered(device))
}

fn without_percent_signs(address: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(address.len());
    let mut rest = address.as_bytes();
    while let [first, after @ ..] = rest {
        let encoded = after.get(..2).filter(|_| *first == b'%');
        if let Some(byte) = encoded.and_then(byte_of) {
            bytes.push(byte);
            rest = after.get(2..).unwrap_or_default();
        } else {
            bytes.push(*first);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

fn byte_of(digits: &[u8]) -> Option<u8> {
    let digit = |index: usize| char::from(*digits.get(index)?).to_digit(16);
    u8::try_from(digit(0)? * 16 + digit(1)?).ok()
}

#[cfg(test)]
mod tests {
    use super::ImagePath;
    use proptest::prelude::*;
    use std::path::{Component, Path};

    fn path(address: &str) -> Option<String> {
        ImagePath::from_address(address).map(|path| path.to_string())
    }

    #[test]
    fn paths_below_the_file_are_kept() {
        for (address, expected) in [
            ("map.png", "map.png"),
            ("images/map.png", "images/map.png"),
            ("./images//map.png", "images/map.png"),
            ("images\\map.png", "images/map.png"),
            ("my%20map%C3%A9.png", "my mapé.png"),
            ("100%.png", "100%.png"),
            ("a%2Fb.png", "a/b.png"),
            ("%252e%252e/a.png", "%2e%2e/a.png"),
            ("a~b/.hidden..png", "a~b/.hidden..png"),
            ("console/com10.png", "console/com10.png"),
        ] {
            assert_eq!(path(address).as_deref(), Some(expected), "{address}");
        }
    }

    #[test]
    fn paths_that_lead_elsewhere_are_refused() {
        for address in [
            "",
            ".",
            "/etc/passwd",
            "%2Fetc/passwd",
            "~/a.png",
            "~root/a.png",
            "./~/a.png",
            "../a.png",
            "images/../../a.png",
            "images/..",
            "%2e%2e/a.png",
            "%2E%2E%5Ca.png",
            "..\\a.png",
            ".. /a.png",
            ".../a.png",
            "C:\\a.png",
            "C:a.png",
            "c%3A/a.png",
            "\\\\server\\share\\a.png",
            "//server/share/a.png",
            "%5C%5Cserver/a.png",
            "\\\\?\\C:\\a.png",
            "\\\\.\\pipe\\a",
            "file:///C:/a.png",
            "https://a.org/a.png",
            "a.png:stream",
            "a%00.png",
            "a\n.png",
            "a%FF.png",
            "a?.png",
            "a.png.",
            "nul",
            "images/CON.png",
            "aux .txt",
            "Com1.png",
            "lpt²",
            "conin$",
        ] {
            assert_eq!(path(address), None, "{address}");
        }
    }

    proptest! {
        #[test]
        fn every_path_stays_below_its_folder(address in "([a.~:/\\\\ %]|%2e|%2F|%5c|%3a|\\.\\.|é){0,12}") {
            if let Some(path) = path(&address) {
                let is_normal = |part: Component<'_>| matches!(part, Component::Normal(_));
                prop_assert!(Path::new(&path).components().all(is_normal), "{}", path);
                let is_unusual = |letter| matches!(letter, '\\' | ':');
                prop_assert!(!path.contains(is_unusual) && !path.starts_with(['/', '~']));
                prop_assert!(path.split('/').all(|part| !matches!(part, "" | "." | "..")));
            }
        }
    }
}
