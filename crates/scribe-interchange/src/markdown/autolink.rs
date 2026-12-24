use scribe_core::{CharacterStyleRef, MarkRun, OBJECT_CHARACTER, Text};
use std::ops::Range;
use std::sync::Arc;

#[derive(Debug, PartialEq, Eq)]
struct Found {
    range: Range<usize>,
    address: Arc<str>,
}

pub fn with_autolinks(text: Text) -> Text {
    let letters: Vec<char> = text.as_str().chars().collect();
    let found = found_in(&letters);
    if found.is_empty() {
        return text;
    }
    let mut runs = Vec::new();
    let mut links = found.into_iter().peekable();
    let mut start = 0;
    for run in text.runs() {
        let end = start + run.length as usize;
        let mut from = start;
        while let Some(link) = links.next_if(|link| link.range.start < end) {
            let is_plain = run.marks.link.is_none()
                && run.marks.object.is_none()
                && run.marks.style != Some(CharacterStyleRef::Code);
            if link.range.start < from || link.range.end > end || !is_plain {
                continue;
            }
            runs.push(shortened(run, link.range.start - from));
            let mut linked = shortened(run, link.range.len());
            linked.marks.link = Some(link.address);
            runs.push(linked);
            from = link.range.end;
        }
        runs.push(shortened(run, end - from));
        start = end;
    }
    Text::from_runs(text.as_str(), runs).unwrap_or(text)
}

fn shortened(run: &MarkRun, length: usize) -> MarkRun {
    MarkRun {
        length: u32::try_from(length).unwrap_or(run.length),
        marks: run.marks.clone(),
    }
}

fn found_in(letters: &[char]) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let mut from = 0;
    let mut index = 0;
    while let Some(letter) = letters.get(index) {
        let link = match letter {
            'h' | 'H' | 'w' | 'W' if may_start(letters, index) => web_address(letters, index),
            '@' => mail_address(letters, index, from),
            _ => None,
        };
        index += 1;
        if let Some(link) = link {
            index = link.range.end;
            from = index;
            found.push(link);
        }
    }
    found
}

fn may_start(letters: &[char], index: usize) -> bool {
    let before = index.checked_sub(1).and_then(|index| letters.get(index));
    before.is_none_or(|letter| letter.is_whitespace() || "*_~(".contains(*letter))
}

fn web_address(letters: &[char], start: usize) -> Option<Found> {
    let has = |prefix: &str| {
        let mut following = letters.iter().skip(start);
        prefix.chars().all(|wanted| {
            following
                .next()
                .is_some_and(|c| c.eq_ignore_ascii_case(&wanted))
        })
    };
    let (host, scheme) = if has("https://") {
        (start + "https://".len(), "")
    } else if has("http://") {
        (start + "http://".len(), "")
    } else if has("www.") {
        (start, "http://")
    } else {
        return None;
    };
    end_of_host(letters, host)?;
    let is_part =
        |letter: &&char| !letter.is_whitespace() && **letter != '<' && **letter != OBJECT_CHARACTER;
    let length = letters.iter().skip(host).take_while(is_part).count();
    let end = without_trailing_marks(letters, host, host + length);
    let shown: String = letters.get(start..end)?.iter().collect();
    Some(Found {
        range: start..end,
        address: format!("{scheme}{shown}").into(),
    })
}

fn end_of_host(letters: &[char], start: usize) -> Option<usize> {
    let is_part = |letter: &&char| letter.is_alphanumeric() || "-_.".contains(**letter);
    let length = letters.iter().skip(start).take_while(is_part).count();
    let host: String = letters.get(start..start + length)?.iter().collect();
    let host = host.trim_end_matches(['.', '-', '_']);
    let mut names = host.rsplit('.');
    let ends_well = [names.next(), names.next()]
        .iter()
        .all(|name| name.is_some_and(|name| !name.is_empty() && !name.contains('_')));
    (ends_well && names.all(|name| !name.is_empty())).then(|| start + host.chars().count())
}

fn without_trailing_marks(letters: &[char], host: usize, mut end: usize) -> usize {
    let covered = letters.get(host..end).unwrap_or_default();
    let count = |wanted: char| covered.iter().filter(|letter| **letter == wanted).count();
    let mut unmatched = count(')').saturating_sub(count('('));
    while let Some(last) = end.checked_sub(1).and_then(|last| letters.get(last)) {
        match last {
            ')' if unmatched > 0 => unmatched -= 1,
            '?' | '!' | '.' | ',' | ':' | ';' | '*' | '_' | '~' | '\'' | '"' => {}
            _ => break,
        }
        end -= 1;
    }
    end
}

fn mail_address(letters: &[char], at: usize, from: usize) -> Option<Found> {
    let is_part = |letter: &&char| letter.is_ascii_alphanumeric() || "._+-".contains(**letter);
    let before = letters.get(from..at)?;
    let start = at - before.iter().rev().take_while(is_part).count();
    let end = end_of_host(letters, at + 1)?;
    let shown: String = letters.get(start..end)?.iter().collect();
    (start < at).then(|| Found {
        range: start..end,
        address: format!("mailto:{shown}").into(),
    })
}

#[cfg(test)]
mod tests {
    use super::found_in;

    fn links(text: &str) -> Vec<String> {
        let letters: Vec<char> = text.chars().collect();
        let found = found_in(&letters).into_iter();
        found.map(|link| link.address.to_string()).collect()
    }

    #[test]
    fn addresses_in_the_text_are_found() {
        assert_eq!(links("see https://a.b/c_d."), ["https://a.b/c_d"]);
        assert_eq!(links("(www.a.org/x(y))"), ["http://www.a.org/x(y)"]);
        assert_eq!(
            links("HTTP://a.b, é@c.d x_1@y.org."),
            ["HTTP://a.b", "mailto:x_1@y.org"]
        );
        assert_eq!(links("a@b.c@d.e"), ["mailto:a@b.c"]);
    }

    #[test]
    fn other_text_is_no_address() {
        for text in [
            "https://",
            "https://a",
            "xhttps://a.b",
            "www..a",
            "www.",
            "@a.b",
            "a@b",
            "https://a_b.c_d",
        ] {
            assert_eq!(links(text), [""; 0], "{text}");
        }
    }
}
