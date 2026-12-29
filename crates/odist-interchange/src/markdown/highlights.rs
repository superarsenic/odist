use odist_core::{CharacterStyleRef, ColorChoice, MarkRun, Marks, NamedColor, Text};
use std::ops::Range;

const SIGN: char = '=';
const SIGNS: usize = 2;

pub fn with_highlights(text: Text) -> Text {
    let letters: Vec<char> = text.as_str().chars().collect();
    let marks: Vec<&Marks> = text
        .runs()
        .iter()
        .flat_map(|run| std::iter::repeat_n(&run.marks, run.length as usize))
        .collect();
    let found = highlighted(&letters, &marks);
    if found.is_empty() {
        return text;
    }
    let mut content = String::new();
    let mut runs: Vec<MarkRun> = Vec::new();
    let mut found = found.into_iter().peekable();
    for (index, (letter, marks)) in letters.iter().zip(&marks).enumerate() {
        while found.next_if(|range| range.end + SIGNS <= index).is_some() {}
        let inside = found.peek().filter(|range| range.start <= index + SIGNS);
        let is_highlighted = inside.is_some_and(|range| range.contains(&index));
        if inside.is_some() && !is_highlighted {
            continue;
        }
        let mut marks = Marks::clone(marks);
        if is_highlighted {
            marks.highlight = Some(ColorChoice::Named(NamedColor::Yellow));
        }
        content.push(*letter);
        match runs.last_mut() {
            Some(last) if last.marks == marks => last.length += 1,
            _ => runs.push(MarkRun { length: 1, marks }),
        }
    }
    Text::from_runs(&content, runs).unwrap_or(text)
}

fn highlighted(letters: &[char], marks: &[&Marks]) -> Vec<Range<usize>> {
    let is_sign = |at: usize| {
        let is_code = |marks: &&Marks| marks.style == Some(CharacterStyleRef::Code);
        letters.get(at) == Some(&SIGN) && !marks.get(at).is_some_and(is_code)
    };
    let is_letter = |at: Option<usize>| {
        let letter = at.and_then(|at| letters.get(at));
        letter.is_some_and(|letter| !letter.is_whitespace())
    };
    let mut found = Vec::new();
    let mut open: Option<usize> = None;
    let mut at = 0;
    while at < letters.len() {
        let length = (at..letters.len())
            .take_while(|index| is_sign(*index))
            .count();
        let end = at + length;
        if length == SIGNS {
            match open {
                Some(start) if is_letter(at.checked_sub(1)) => {
                    found.push(start..at);
                    open = None;
                }
                _ if is_letter(Some(end)) => open = Some(end),
                _ => {}
            }
        }
        at = end.max(at + 1);
    }
    found
}
