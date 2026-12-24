use crate::Direction;
use crate::page::Page;
use scribe_core::Position;

const ENDS: &str = ".!?";
const CLOSERS: &str = ")]\"'\u{2019}\u{201D}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sentence {
    pub start: usize,
    pub content_end: usize,
    pub next: usize,
}

pub fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

pub fn passed_while(text: &[char], from: usize, accepts: impl Fn(char) -> bool) -> usize {
    text.iter()
        .skip(from)
        .take_while(|character| accepts(**character))
        .count()
        + from
}

pub fn before_spaces(text: &[char], end: usize) -> usize {
    text[..end]
        .iter()
        .rposition(|character| !is_space(*character))
        .map_or(0, |last| last + 1)
}

pub fn sentences_of(text: &[char]) -> Vec<Sentence> {
    let mut sentences = Vec::new();
    let mut start = passed_while(text, 0, is_space);
    let mut index = start;
    while index < text.len() {
        if !ENDS.contains(text[index]) {
            index += 1;
            continue;
        }
        let content_end = passed_while(text, index, |c| ENDS.contains(c) || CLOSERS.contains(c));
        let next = passed_while(text, content_end, is_space);
        index = next;
        if content_end == text.len() || next > content_end {
            sentences.push(Sentence {
                start,
                content_end,
                next,
            });
            start = next;
        }
    }
    if start < text.len() {
        sentences.push(Sentence {
            start,
            content_end: before_spaces(text, text.len()),
            next: text.len(),
        });
    }
    sentences
}

pub fn sentence_away(page: &Page, from: Position, direction: Direction, count: u32) -> Position {
    let mut block = page.index_of(from.node);
    let mut place = Some(from.offset.0);
    let mut left = count;
    while left > 0 {
        let starts = sentence_starts(&page.characters(block));
        let found = match direction {
            Direction::Forward => starts
                .iter()
                .find(|start| place.is_none_or(|place| **start > place)),
            Direction::Backward => starts
                .iter()
                .rfind(|start| place.is_none_or(|place| **start < place)),
        };
        if let Some(start) = found {
            place = Some(*start);
            left -= 1;
            continue;
        }
        let beside = match direction {
            Direction::Forward => Some(block + 1).filter(|next| *next <= page.last()),
            Direction::Backward => block.checked_sub(1),
        };
        let Some(beside) = beside else {
            let end = page.length(block);
            return page.at(block, if direction.is_forward() { end } else { 0 });
        };
        block = beside;
        place = None;
    }
    page.at(block, place.unwrap_or(0))
}

fn sentence_starts(text: &[char]) -> Vec<u32> {
    let mut starts: Vec<u32> = sentences_of(text)
        .iter()
        .filter_map(|sentence| u32::try_from(sentence.start).ok())
        .collect();
    if starts.is_empty() {
        starts.push(0);
    }
    starts
}

#[cfg(test)]
mod tests {
    use super::sentences_of;

    fn sentences(text: &str) -> Vec<String> {
        let characters: Vec<char> = text.chars().collect();
        sentences_of(&characters)
            .iter()
            .map(|sentence| {
                characters[sentence.start..sentence.content_end]
                    .iter()
                    .collect()
            })
            .collect()
    }

    #[test]
    fn sentences_end_at_signs_before_a_space() {
        assert_eq!(
            sentences("  He said \u{201C}Go!\u{201D} Roll 2.5?! Then  "),
            ["He said \u{201C}Go!\u{201D}", "Roll 2.5?!", "Then"]
        );
        assert_eq!(sentences("   "), [""; 0]);
    }
}
