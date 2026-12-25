use crate::html::{changed, with_marks};
use scribe_core::{Document, Marks};
use std::sync::Arc;

const EXTERNAL_SCHEMES: [&str; 3] = ["https://", "http://", "mailto:"];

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

pub fn external(address: &str) -> Option<Arc<str>> {
    let address = address.trim_matches([' ', '\t', '\r', '\n']);
    let is_usable = is_external(address) && !address.contains(char::is_whitespace);
    is_usable.then(|| address.into())
}

#[cfg(test)]
mod tests {
    use super::external;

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
        ] {
            assert_eq!(external(address), None, "{address}");
        }
    }
}
