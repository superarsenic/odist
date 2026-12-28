use crate::file_name::is_portable;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImagePath(String);

impl ImagePath {
    pub fn from_address(address: &str) -> impl Iterator<Item = Self> {
        let written = Self::of_name(address);
        let decoded = without_percent_signs(address).and_then(|name| Self::of_name(&name));
        let decoded = decoded.filter(|decoded| written.as_ref() != Some(decoded));
        written.into_iter().chain(decoded)
    }

    fn of_name(name: &str) -> Option<Self> {
        let name = name.replace('\\', "/");
        if name.starts_with('/') {
            return None;
        }
        let parts = name.split('/');
        let parts: Vec<&str> = parts.filter(|part| !matches!(*part, "" | ".")).collect();
        let is_at_home = parts.first().is_none_or(|first| first.starts_with('~'));
        let is_usable = !is_at_home && parts.iter().all(|part| is_portable(part));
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

pub fn without_percent_signs(address: &str) -> Option<String> {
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

    fn paths(address: &str) -> Vec<String> {
        let paths = ImagePath::from_address(address);
        paths.map(|path| path.to_string()).collect()
    }

    fn path(address: &str) -> Option<String> {
        super::without_percent_signs(address)
            .and_then(|name| ImagePath::of_name(&name))
            .map(|path| path.to_string())
    }

    #[test]
    fn the_name_as_written_comes_before_the_decoded_one() {
        for (address, expected) in [
            ("map.png", &["map.png"][..]),
            ("a%20b.png", &["a%20b.png", "a b.png"]),
            ("%2e%2e/a.png", &["%2e%2e/a.png"]),
            ("a%FF.png", &["a%FF.png"]),
            ("../a%20b.png", &[]),
            ("/a%20b.png", &[]),
            ("C:/a%20b.png", &[]),
        ] {
            assert_eq!(paths(address), expected, "{address}");
        }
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
            for path in paths(&address) {
                let is_normal = |part: Component<'_>| matches!(part, Component::Normal(_));
                prop_assert!(Path::new(&path).components().all(is_normal), "{}", path);
                let is_unusual = |letter| matches!(letter, '\\' | ':');
                prop_assert!(!path.contains(is_unusual) && !path.starts_with(['/', '~']));
                prop_assert!(path.split('/').all(|part| !matches!(part, "" | "." | "..")));
            }
        }
    }
}
