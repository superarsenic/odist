use crate::brackets::{Pair, enclosing_open, matching_close};
use crate::command::Object;
use crate::headings::{Levels, section_around};
use crate::page::Page;
use crate::sentences::{Sentence, before_spaces, is_space, passed_while, sentences_of};
use crate::words::{CharacterClass, WordKind, class_of};
use odist_core::{Id, Node, NodeKind, Position};
use std::ops::Range;

const PARENTHESES: Pair = Pair::new('(', ')');
const BRACKETS: Pair = Pair::new('[', ']');
const BRACES: Pair = Pair::new('{', '}');
const ANGLES: Pair = Pair::new('<', '>');
const DOUBLE_QUOTES: Pair = Pair::new('\u{201C}', '\u{201D}');
const SINGLE_QUOTES: Pair = Pair::new('\u{2018}', '\u{2019}');

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectRange {
    pub start: Position,
    pub end: Position,
    pub linewise: bool,
}

pub fn object_range(
    page: &Page,
    from: Position,
    object: Object,
    count: u32,
    levels: Levels<'_>,
) -> Option<ObjectRange> {
    let block = page.index_of(from.node);
    let around = object.around;
    let steps = usize::try_from(count.max(1)).ok()?;
    match object.kind {
        'p' => Some(whole_blocks(page, paragraphs(page, block, around, steps))),
        'h' => section(page, block, around, count, levels).map(|blocks| whole_blocks(page, blocks)),
        'c' => cell(page, from.node, around),
        'b' => text_object(page, from, object, steps)
            .or_else(|| callout(page, from.node, around, steps)),
        _ => text_object(page, from, object, steps),
    }
}

fn text_object(page: &Page, from: Position, object: Object, steps: usize) -> Option<ObjectRange> {
    let block = page.index_of(from.node);
    let text = page.characters(block);
    let offset = from.offset.0 as usize;
    let around = object.around;
    let span = match object.kind {
        'w' => words(&text, offset, around, WordKind::Word, steps),
        'W' => words(&text, offset, around, WordKind::BigWord, steps),
        's' => sentences(&text, offset, around, steps),
        quote @ ('"' | '\'' | '`') => quoted(&text, offset, around, quote)
            .or_else(|| bracketed(&text, offset, around, typographic_pair(quote)?, steps)),
        sign => bracketed(&text, offset, around, bracket_pair(sign)?, steps),
    }?;
    Some(ObjectRange {
        start: page.at(block, u32::try_from(span.start).ok()?),
        end: page.at(block, u32::try_from(span.end).ok()?),
        linewise: false,
    })
}

fn whole_blocks(page: &Page, blocks: Range<usize>) -> ObjectRange {
    ObjectRange {
        start: page.at(blocks.start, 0),
        end: page.at(blocks.end - 1, 0),
        linewise: true,
    }
}

fn cell(page: &Page, from: Id, around: bool) -> Option<ObjectRange> {
    let wanted = if around {
        NodeKind::Table
    } else {
        NodeKind::Cell
    };
    let holder = page
        .document()
        .ancestors(from)
        .find(|node| node.kind == wanted)?;
    contents(page, holder, around)
}

fn callout(page: &Page, from: Id, around: bool, steps: usize) -> Option<ObjectRange> {
    let holder = page
        .document()
        .ancestors(from)
        .filter(|node| is_block_group(node))
        .nth(steps - 1)?;
    contents(page, holder, around)
}

fn is_block_group(node: &Node) -> bool {
    matches!(node.kind, NodeKind::Callout | NodeKind::Unknown(_))
}

fn contents(page: &Page, holder: &Node, linewise: bool) -> Option<ObjectRange> {
    let first = page.document().first_block_within(holder.id)?;
    let last = page.document().last_block_within(holder.id)?;
    let end = if linewise { 0 } else { last.text_length() };
    Some(ObjectRange {
        start: Position::new(first.id, 0),
        end: Position::new(last.id, end),
        linewise,
    })
}

fn section(
    page: &Page,
    block: usize,
    around: bool,
    count: u32,
    levels: Levels<'_>,
) -> Option<Range<usize>> {
    let section = section_around(page, block, count, levels)?;
    let first = section.heading + usize::from(!around);
    (first < section.end).then_some(first..section.end)
}

fn paragraphs(page: &Page, block: usize, around: bool, steps: usize) -> Range<usize> {
    let count = page.last() + 1;
    let is_empty = |block: usize| page.is_empty(block);
    let run_end = |from: usize| {
        (from..count)
            .find(|block| is_empty(*block) != is_empty(from))
            .unwrap_or(count)
    };
    let empty_since = |end: usize| {
        (0..end)
            .rev()
            .take_while(|block| is_empty(*block))
            .last()
            .unwrap_or(end)
    };
    let further = |from: usize| {
        if is_empty(from) {
            run_end(from)
        } else {
            from + 1
        }
    };

    let mut start = if is_empty(block) {
        empty_since(block)
    } else {
        block
    };
    let mut end = further(block);
    for _ in 1..steps {
        if end == count {
            break;
        }
        end = further(end);
    }
    if around {
        if end < count && is_empty(end) != is_empty(end - 1) {
            end = run_end(end);
        } else {
            start = empty_since(start);
        }
    }
    start..end
}

fn words(
    text: &[char],
    offset: usize,
    around: bool,
    kind: WordKind,
    steps: usize,
) -> Option<Range<usize>> {
    let class = |at: usize| class_of(text[at], kind);
    let is_blank = |at: usize| text.get(at).is_some() && class(at) == CharacterClass::Blank;
    let run_start = |at: usize| {
        (0..at)
            .rev()
            .take_while(|before| class(*before) == class(at))
            .last()
            .unwrap_or(at)
    };
    let run_end = |at: usize| {
        (at..text.len())
            .find(|after| class(*after) != class(at))
            .unwrap_or(text.len())
    };

    let offset = offset.min(text.len().checked_sub(1)?);
    let mut span = run_start(offset)..run_end(offset);
    if around {
        if is_blank(offset) || is_blank(span.end) {
            span.end = run_end(span.end);
        } else if span.start > 0 && is_blank(span.start - 1) {
            span.start = run_start(span.start - 1);
        }
    }
    for _ in 1..steps {
        if span.end == text.len() {
            break;
        }
        let started_blank = is_blank(span.end);
        span.end = run_end(span.end);
        if around && (started_blank || is_blank(span.end)) {
            span.end = run_end(span.end);
        }
    }
    Some(span)
}

fn sentences(text: &[char], offset: usize, around: bool, steps: usize) -> Option<Range<usize>> {
    let all = sentences_of(text);
    let first = all.first()?;
    if offset < first.start {
        return Some(if around {
            0..first.content_end
        } else {
            0..first.start
        });
    }
    let final_index = all.len() - 1;
    let found = all
        .iter()
        .position(|sentence| offset < sentence.next)
        .unwrap_or(final_index);
    let last_index = found.saturating_add(steps - 1).min(final_index);
    let Sentence {
        start,
        content_end,
        next,
    } = all[found];
    if offset >= content_end {
        let has_following = around && found < final_index;
        return Some(if has_following {
            content_end..all[(last_index + 1).min(final_index)].content_end
        } else {
            content_end..next
        });
    }
    let last = all[last_index];
    Some(if !around {
        start..last.content_end
    } else if last.next > last.content_end {
        start..last.next
    } else {
        before_spaces(text, start)..last.content_end
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enclosed {
    pub open: usize,
    pub close: usize,
}

pub fn enclosing_pair(text: &[char], offset: usize, sign: char, steps: usize) -> Option<Enclosed> {
    let inside = |pair| bracketed(text, offset, false, pair, steps);
    let span = match sign {
        'q' => inside(DOUBLE_QUOTES),
        'Q' => inside(SINGLE_QUOTES),
        _ => match bracket_pair(sign) {
            Some(pair) => inside(pair),
            None if sign.is_ascii_punctuation() => quoted(text, offset, false, sign)
                .filter(|span| span.start <= offset + 1 && offset <= span.end)
                .or_else(|| inside(typographic_pair(sign)?)),
            None => None,
        },
    }?;
    Some(Enclosed {
        open: span.start.checked_sub(1)?,
        close: span.end,
    })
}

fn quoted(text: &[char], offset: usize, around: bool, quote: char) -> Option<Range<usize>> {
    let quotes: Vec<usize> = (0..text.len())
        .filter(|at| text[*at] == quote && (*at == 0 || text[at - 1] != '\\'))
        .collect();
    let before = quotes.iter().filter(|at| **at < offset).count();
    let opening = before - before % 2;
    let (open, close) = (*quotes.get(opening)?, *quotes.get(opening + 1)?);
    if !around {
        return Some(open + 1..close);
    }
    let end = passed_while(text, close + 1, is_space);
    let start = if end > close + 1 {
        open
    } else {
        before_spaces(text, open)
    };
    Some(start..end)
}

fn bracketed(
    text: &[char],
    offset: usize,
    around: bool,
    pair: Pair,
    steps: usize,
) -> Option<Range<usize>> {
    let offset = offset.min(text.len().checked_sub(1)?);
    let mut open = if text[offset] == pair.open {
        offset
    } else {
        enclosing_open(text, offset, pair)?
    };
    for _ in 1..steps {
        open = enclosing_open(text, open, pair)?;
    }
    let close = matching_close(text, open, pair).filter(|close| *close >= offset)?;
    Some(if around {
        open..close + 1
    } else {
        open + 1..close
    })
}

fn bracket_pair(sign: char) -> Option<Pair> {
    Some(match sign {
        '(' | ')' | 'b' => PARENTHESES,
        '[' | ']' => BRACKETS,
        '{' | '}' | 'B' => BRACES,
        '<' | '>' => ANGLES,
        _ => return None,
    })
}

fn typographic_pair(quote: char) -> Option<Pair> {
    match quote {
        '"' => Some(DOUBLE_QUOTES),
        '\'' => Some(SINGLE_QUOTES),
        _ => None,
    }
}
