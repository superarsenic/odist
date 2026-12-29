use std::fmt::Write as _;

const NOT_IN_NOTE_NAMES: &str = "#^|[]\\`";
const NOT_IN_HEADING_LINKS: &str = "#|^:\\";
const PAIRS_NOT_IN_HEADING_LINKS: [&str; 3] = ["%%", "[[", "]]"];
const COMMENT: &str = "%%";
const KEPT_IN_ENCODED_ADDRESSES: &str = "/-_.";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoalHeading {
    pub anchor: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Goal {
    pub path: String,
    pub note: String,
    pub is_own: bool,
    pub heading: Option<GoalHeading>,
}

impl Goal {
    pub(super) fn address(&self) -> String {
        let path = match self.heading {
            Some(_) if self.is_own => String::new(),
            _ => escaped_path(&self.path)
                .replace('#', "%23")
                .replace('?', "%3F")
                .replace('|', "%7C"),
        };
        match &self.heading {
            Some(heading) => format!("<{path}#{}>", heading.anchor),
            None => format!("<{path}>"),
        }
    }

    pub(super) fn encoded_address(&self) -> String {
        let path = encoded(&self.path);
        match self.heading_in_a_link() {
            Some(heading) if self.is_own => format!("#{}", encoded(&heading)),
            Some(heading) => format!("{path}#{}", encoded(&heading)),
            None => path,
        }
    }

    pub(super) fn wiki_target(&self) -> Option<String> {
        let heading = self.heading_in_a_link();
        if let Some(heading) = heading.as_ref().filter(|_| self.is_own) {
            return Some(format!("#{heading}"));
        }
        let is_usable = !self.note.is_empty()
            && !self.note.contains(COMMENT)
            && !self
                .note
                .contains(|letter| NOT_IN_NOTE_NAMES.contains(letter));
        is_usable.then(|| match heading {
            Some(heading) => format!("{}#{heading}", self.note),
            None => self.note.clone(),
        })
    }

    fn heading_in_a_link(&self) -> Option<String> {
        let mut title = self.heading.as_ref()?.title.clone();
        for pair in PAIRS_NOT_IN_HEADING_LINKS {
            title = title.replace(pair, " ");
        }
        let title = title.replace(|letter| NOT_IN_HEADING_LINKS.contains(letter), " ");
        let words: Vec<&str> = title.split_whitespace().collect();
        (!words.is_empty()).then(|| words.join(" "))
    }
}

pub(super) fn escaped_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for letter in path.chars() {
        match letter {
            '<' | '>' | '\\' => out.extend(['\\', letter]),
            '%' => out += "%25",
            _ => out.push(letter),
        }
    }
    out
}

fn encoded(address: &str) -> String {
    let mut out = String::with_capacity(address.len());
    for letter in address.chars() {
        let is_kept = if letter.is_ascii() {
            letter.is_ascii_alphanumeric() || KEPT_IN_ENCODED_ADDRESSES.contains(letter)
        } else {
            !letter.is_whitespace() && !letter.is_control()
        };
        if is_kept {
            out.push(letter);
        } else {
            for byte in letter.encode_utf8(&mut [0; 4]).bytes() {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}
