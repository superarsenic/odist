use scribe_core::{Node, attribute};
use serde_json::Value;

const LONGEST_NAME_PART: usize = 64;
const LONGEST_LABEL: usize = 80;
const FORMATTING: [&str; 4] = [
    attribute::ALIGNMENT,
    attribute::COLUMNS,
    attribute::LIST,
    attribute::BREAK,
];

pub fn custom_block_label(node: &Node) -> Option<String> {
    if !node.is_unknown() || node.is_container() || node.text_length() > 0 {
        return None;
    }
    let kind = node.kind.name();
    let mut label = match extension_and_name(kind) {
        Some((extension, name)) => format!("{name} ({extension})"),
        None => kind.to_owned(),
    };
    for (name, value) in node.attributes.iter() {
        if let Some(value) = shown_value(value).filter(|_| !is_formatting(name)) {
            label.push_str(&format!(" · {name}: {value}"));
        }
    }
    Some(shortened(&label))
}

fn is_formatting(name: &str) -> bool {
    FORMATTING.contains(&name) || attribute::PARAGRAPH_FORMAT.contains(&name)
}

fn shown_value(value: &Value) -> Option<String> {
    match value {
        Value::Array(_) | Value::Object(_) => None,
        Value::String(text) => Some(text.clone()),
        plain => Some(plain.to_string()),
    }
}

fn extension_and_name(kind: &str) -> Option<(&str, &str)> {
    let (extension, name) = kind.split_once('/')?;
    let (publisher, package) = extension.split_once('.')?;
    let parts = [publisher, package, name];
    parts
        .into_iter()
        .all(is_name_part)
        .then_some((extension, name))
}

fn is_name_part(part: &str) -> bool {
    let is_letter_or_digit = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    part.len() <= LONGEST_NAME_PART
        && part.starts_with(is_letter_or_digit)
        && part.chars().all(|c| is_letter_or_digit(c) || c == '-')
}

fn shortened(label: &str) -> String {
    let in_one_line = |c: char| {
        let breaks = c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
        if breaks { ' ' } else { c }
    };
    let characters = label.chars().map(in_one_line);
    if label.chars().nth(LONGEST_LABEL).is_none() {
        return characters.collect();
    }
    characters
        .take(LONGEST_LABEL - 1)
        .chain(std::iter::once('…'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::custom_block_label;
    use scribe_core::{Attributes, Content, Node, NodeKind, Text};
    use serde_json::{Value, json};

    fn label(kind: &str, attributes: Value) -> Option<String> {
        let Value::Object(entries) = attributes else {
            return None;
        };
        custom_block_label(&Node {
            attributes: entries.into_iter().collect::<Attributes>(),
            ..Node::new(NodeKind::Unknown(kind.into()), Content::Leaf)
        })
    }

    #[test]
    fn the_name_comes_before_its_extension_and_simple_fields_follow() {
        let fields = json!({
            "width": 40, "name": "Old\nmill", "open": true, "size": [1, 2], "data": {"a": 1},
            "alignment": "center", "spaceBefore": 12,
        });
        assert_eq!(
            label("acme.ttrpg/portrait", fields).as_deref(),
            Some("portrait (acme.ttrpg) · name: Old mill · open: true · width: 40")
        );
    }

    #[test]
    fn names_that_are_not_those_of_an_extension_are_shown_whole() {
        for kind in [
            "portrait",
            "acme/portrait",
            "a.b.c/d",
            "acme.ttrpg/",
            "Acme.ttrpg/portrait",
            "acme.-x/portrait",
        ] {
            assert_eq!(label(kind, json!({})).as_deref(), Some(kind));
        }
    }

    #[test]
    fn a_long_label_is_cut_after_whole_characters() {
        let whole = "é".repeat(80);
        assert_eq!(label(&whole, json!({})), Some(whole.clone()));
        let cut = label(&"é".repeat(81), json!({})).unwrap_or_default();
        assert_eq!(cut, format!("{}…", "é".repeat(79)));
    }

    #[test]
    fn only_empty_blocks_of_unknown_types_have_a_label() {
        let unknown = |content| Node::new(NodeKind::Unknown("a.b/c".into()), content);
        assert!(custom_block_label(&unknown(Content::Text(Text::plain("")))).is_some());
        assert!(custom_block_label(&unknown(Content::Text(Text::plain("text")))).is_none());
        assert!(custom_block_label(&unknown(Content::Children([].into()))).is_none());
        assert!(custom_block_label(&Node::paragraph(Text::plain(""))).is_none());
    }
}
