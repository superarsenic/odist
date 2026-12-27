const FENCE: &str = "---";
const OTHER_END: &str = "...";

pub fn skipped(text: &str) -> &str {
    let Some((first, mut rest)) = line_of(text) else {
        return text;
    };
    if first != FENCE {
        return text;
    }
    let mut is_first = true;
    while let Some((line, after)) = line_of(rest) {
        if is_first && !names_a_field(line) {
            return text;
        }
        if line == FENCE || line == OTHER_END {
            return after;
        }
        is_first = false;
        rest = after;
    }
    text
}

fn line_of(text: &str) -> Option<(&str, &str)> {
    if text.is_empty() {
        return None;
    }
    let (line, rest) = text.split_once('\n').unwrap_or((text, ""));
    Some((line.trim_end_matches([' ', '\t', '\r']), rest))
}

fn names_a_field(line: &str) -> bool {
    line.split_once(':').is_some_and(|(name, _)| {
        name.starts_with(|letter: char| letter.is_ascii_alphabetic()) && !name.contains(' ')
    })
}
