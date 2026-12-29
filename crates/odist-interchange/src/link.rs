use crate::html::{changed, with_marks};
use odist_core::{Document, Marks};
use std::sync::Arc;

const MAIL: &str = "mailto:";
const EXTERNAL_SCHEMES: [&str; 3] = ["https://", "http://", MAIL];
const LONGEST_ADDRESS: usize = 8192;
const SHORTEST_TOP_LEVEL_DOMAIN: usize = 2;

pub fn is_external(address: &str) -> bool {
    EXTERNAL_SCHEMES.iter().any(|scheme| {
        let start = address.get(..scheme.len());
        address.len() > scheme.len()
            && start.is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })
}

#[must_use]
pub fn with_links(document: &Document, change: impl Fn(&str) -> Option<String>) -> Document {
    changed(document, |node| {
        with_marks(node, |marks| {
            let link = marks.link.as_deref().and_then(&change);
            Marks {
                link: link.map(Arc::from).or_else(|| marks.link.clone()),
                ..marks.clone()
            }
        })
    })
}

pub fn without_links(document: &Document, is_removed: impl Fn(&str) -> bool) -> Document {
    changed(document, |node| {
        with_marks(node, |marks| Marks {
            link: marks.link.clone().filter(|link| !is_removed(link)),
            ..marks.clone()
        })
    })
}

pub fn external(address: &str) -> Option<Arc<str>> {
    let address = address.trim_matches([' ', '\t', '\r', '\n']);
    let is_unusable = |c: char| c.is_whitespace() || c.is_control();
    let is_usable =
        is_external(address) && address.len() <= LONGEST_ADDRESS && !address.contains(is_unusable);
    is_usable.then(|| address.into())
}

pub fn typed_address(typed: &str) -> Option<Arc<str>> {
    let typed = typed.trim();
    if let Some(address) = external(typed) {
        return Some(address);
    }
    if let Some((name, host)) = typed.split_once('@') {
        let is_mail = !name.is_empty() && looks_like_a_host(host);
        return is_mail.then(|| external(&format!("{MAIL}{typed}")))?;
    }
    let host = typed.split(['/', '?', '#']).next()?;
    looks_like_a_host(host).then(|| external(&format!("https://{typed}")))?
}

fn looks_like_a_host(host: &str) -> bool {
    let Some((name, domain)) = host.rsplit_once('.') else {
        return false;
    };
    let is_other = |c: char| c.is_whitespace() || "@/\\:?#".contains(c);
    !name.is_empty()
        && !host.contains("..")
        && !host.contains(is_other)
        && domain.len() >= SHORTEST_TOP_LEVEL_DOMAIN
        && domain.chars().all(|c| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::{LONGEST_ADDRESS, external, typed_address};

    #[test]
    fn only_addresses_of_the_web_and_of_mail_are_links() {
        for address in [
            "https://a.b",
            "HTTP://a.b",
            "mailto:a@b.c",
            " https://a.b\n",
        ] {
            assert_eq!(external(address).as_deref(), Some(address.trim()));
        }
        for address in [
            "",
            "https://",
            "javascript:alert(1)",
            "other.md",
            "https://a b",
            "é",
            "file:///C:/x.exe",
            "C:\\x.exe",
            "\\\\host\\x",
            "ftp://a.b",
            "ms-settings:x",
            "https://a\u{7}b",
        ] {
            assert_eq!(external(address), None, "{address}");
        }
        for address in [
            "javascript:alert(1)",
            "file:///C:/x.exe",
            "C:\\x.exe",
            "ftp://a.b",
        ] {
            assert_eq!(typed_address(address), None, "{address}");
        }
        let long = format!("https://{}", "a".repeat(LONGEST_ADDRESS));
        assert_eq!(external(&long), None);
    }

    #[test]
    fn typed_addresses_are_completed() {
        for (typed, address) in [
            (" https://a.b/c ", "https://a.b/c"),
            ("example.org/map?x=1", "https://example.org/map?x=1"),
            ("me@example.org", "mailto:me@example.org"),
        ] {
            assert_eq!(typed_address(typed).as_deref(), Some(address));
        }
        for typed in [
            "Chapter one",
            "chapter",
            "3.14",
            "a..b",
            "@example.org",
            "see example.org",
            "...",
        ] {
            assert_eq!(typed_address(typed), None, "{typed}");
        }
        assert_eq!(external("example.org"), None);
    }
}
