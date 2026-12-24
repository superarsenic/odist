use scribe_core::LINE_BREAK;

pub const PARAGRAPH_LINE_BREAK: char = '\n';

const HORIZONTAL_SPACE: &str = r"[\t\p{Zs}]";
const NO_HORIZONTAL_SPACE: &str = r"[^\t\p{Zs}]";
const VERTICAL_SPACE: &str = r"[\n\x0B\x0C\r\x{85}\x{2028}\x{2029}]";
const NO_VERTICAL_SPACE: &str = r"[^\n\x0B\x0C\r\x{85}\x{2028}\x{2029}]";
const LITERAL_START: &str = r"\Q";
const LITERAL_END: &str = r"\E";
const WRITTEN_LINE_BREAKS: [&str; 5] = [
    r"\u2028",
    r"\u{2028}",
    r"\x{2028}",
    r"\U00002028",
    "\u{2028}",
];

pub fn literal(text: &str) -> String {
    text.chars().fold(String::new(), |mut expression, c| {
        push_literal(&mut expression, c);
        expression
    })
}

pub fn translated(source: &str) -> String {
    let mut expression = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(first) = rest.chars().next() {
        let taken = if let Some(written) = written_line_break(rest) {
            expression.push_str(r"\n");
            written.len()
        } else if let Some(quoted) = rest.strip_prefix(LITERAL_START) {
            let (text, closing) = quoted
                .find(LITERAL_END)
                .map_or((quoted, ""), |end| (&quoted[..end], LITERAL_END));
            expression.push_str(&literal(text));
            LITERAL_START.len() + text.len() + closing.len()
        } else if first == '\\' {
            push_escape(&mut expression, rest)
        } else {
            expression.push(first);
            first.len_utf8()
        };
        rest = &rest[taken..];
    }
    expression
}

fn written_line_break(rest: &str) -> Option<&'static str> {
    WRITTEN_LINE_BREAKS
        .into_iter()
        .find(|written| rest.starts_with(written))
}

fn push_escape(expression: &mut String, rest: &str) -> usize {
    let Some(escaped) = rest.chars().nth(1) else {
        expression.push('\\');
        return 1;
    };
    match escaped {
        'h' => expression.push_str(HORIZONTAL_SPACE),
        'H' => expression.push_str(NO_HORIZONTAL_SPACE),
        'v' => expression.push_str(VERTICAL_SPACE),
        'V' => expression.push_str(NO_VERTICAL_SPACE),
        '<' | '>' => expression.push(escaped),
        _ => {
            expression.push('\\');
            expression.push(escaped);
        }
    }
    1 + escaped.len_utf8()
}

fn push_literal(expression: &mut String, c: char) {
    match c {
        LINE_BREAK | PARAGRAPH_LINE_BREAK => expression.push_str(r"\n"),
        '<' | '>' => expression.push(c),
        _ => {
            if c.is_ascii_punctuation() {
                expression.push('\\');
            }
            expression.push(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{literal, translated};

    #[test]
    fn punctuation_is_taken_literally() {
        assert_eq!(literal("a.b (c) <d>"), r"a\.b \(c\) <d>");
        assert_eq!(literal("a\u{2028}b"), r"a\nb");
    }

    #[test]
    fn escapes_with_another_meaning_are_rewritten() {
        assert_eq!(translated(r"\h+[\h-]"), r"[\t\p{Zs}]+[[\t\p{Zs}]-]");
        assert_eq!(translated(r"\<a\>"), "<a>");
        assert_eq!(translated(r"a\Q.*\E.\Q("), r"a\.\*.\(");
        assert_eq!(translated(r"\u2028|\x{2028}"), r"\n|\n");
    }

    #[test]
    fn an_escaped_backslash_does_not_start_an_escape() {
        assert_eq!(translated(r"\\h\\Q\w\"), r"\\h\\Q\w\");
    }
}
