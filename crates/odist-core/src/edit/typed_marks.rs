use super::builder::Builder;
use crate::{
    AnnotationRole, CharOffset, CharacterStyleRef, ColorChoice, Document, Id, LINE_BREAK, Look,
    Marks, NamedColor, Node, NodeKind, OBJECT_CHARACTER, Position, Selection, Transaction,
    UndoGrouping,
};
use std::ops::Range;
use std::sync::Arc;

const ESCAPE: char = '\\';
const MOST_SIGNS: usize = 3;
const LONGEST_MARKED_TEXT: usize = 10_000;

#[derive(Clone, Copy)]
struct Letter {
    offset: CharOffset,
    character: char,
    is_code: bool,
}

struct Marked {
    opening: Range<usize>,
    content: Range<usize>,
    closing: Range<usize>,
    change: Change,
}

enum Change {
    Look(Look),
    Highlight,
    Code,
    Link(Arc<str>),
}

impl Change {
    fn of_signs(sign: char, count: usize) -> Option<Self> {
        match (sign, count) {
            ('*', 1) => Some(Self::Look(Look::ITALIC)),
            ('*', 2) => Some(Self::Look(Look::BOLD)),
            ('*', 3) => Some(Self::Look(Look::BOLD | Look::ITALIC)),
            ('~', 2) => Some(Self::Look(Look::STRIKETHROUGH)),
            ('=', 2) => Some(Self::Highlight),
            ('`', 1) => Some(Self::Code),
            _ => None,
        }
    }

    fn applied_to(&self, marks: &Marks) -> Marks {
        let mut marks = marks.clone();
        match self {
            Self::Look(look) => marks.look = marks.look.with(*look),
            Self::Highlight => marks.highlight = Some(ColorChoice::Named(NamedColor::Yellow)),
            Self::Code => marks.style = Some(CharacterStyleRef::Code),
            Self::Link(address) => marks.link = Some(address.clone()),
        }
        marks
    }
}

pub fn may_end_typed_marks(typed: &str) -> bool {
    typed.ends_with(['*', '~', '=', '`', ')'])
}

pub fn format_typed_marks(
    document: &Document,
    selection: Selection,
    address_of: &dyn Fn(&str) -> Option<Arc<str>>,
) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    let caret = selection.caret;
    let node = document.node(caret.node).filter(|_| selection.is_empty());
    let node = node.filter(|node| node.kind == NodeKind::Paragraph);
    let Some((node, letters)) = node.map(|node| (node, line_before(node, caret.offset))) else {
        return builder.finish_keeping_selection();
    };
    let is_before_a_word = character_after(node, caret.offset).is_some_and(char::is_alphanumeric);
    let marked = match letters.last().filter(|last| !last.is_code) {
        Some(last) if last.character == ')' => linked(&letters, address_of),
        Some(last) if !is_before_a_word => between_signs(&letters, last.character),
        _ => None,
    };
    let Some(marked) = marked else {
        return builder.finish_keeping_selection();
    };
    let covered = letters.get(marked.content.clone()).unwrap_or_default();
    if let (Some(first), Some(last)) = (covered.first(), covered.last()) {
        let end = CharOffset(last.offset.0 + 1);
        builder.format(node.id, first.offset, end, |marks| {
            marked.change.applied_to(marks)
        });
    }
    let mut removed = 0;
    for signs in [marked.closing, marked.opening] {
        removed += erase(
            &mut builder,
            node.id,
            letters.get(signs).unwrap_or_default(),
        );
    }
    let end = Position::new(node.id, caret.offset.0 - removed);
    builder.finish(UndoGrouping::Separate, end)
}

fn erase(builder: &mut Builder, node: Id, signs: &[Letter]) -> u32 {
    let mut removed = 0;
    for sign in signs.iter().rev() {
        let end = CharOffset(sign.offset.0 + 1);
        removed += 1 - builder.erase(node, sign.offset, end);
    }
    removed
}

fn character_after(node: &Node, offset: CharOffset) -> Option<char> {
    node.text()?.as_str().chars().nth(offset.0 as usize)
}

fn line_before(node: &Node, caret: CharOffset) -> Vec<Letter> {
    let Some(text) = node.text() else {
        return Vec::new();
    };
    let start = CharOffset(caret.0.saturating_sub(LONGEST_MARKED_TEXT as u32));
    let Some(before) = text.slice(start, caret) else {
        return Vec::new();
    };
    let runs = before.runs().iter().flat_map(|run| {
        let mut annotations = run.marks.annotations.iter();
        let is_deleted = annotations.any(|mark| mark.role == AnnotationRole::Deletion);
        let is_code = run.marks.style == Some(CharacterStyleRef::Code);
        std::iter::repeat_n((is_deleted, is_code), run.length as usize)
    });
    let characters = before.as_str().chars().zip(runs).zip(start.0..);
    let mut line = Vec::new();
    for ((character, (is_deleted, is_code)), offset) in characters {
        if is_deleted {
            continue;
        }
        if character == LINE_BREAK {
            line.clear();
            continue;
        }
        line.push(Letter {
            offset: CharOffset(offset),
            character,
            is_code: is_code || character == OBJECT_CHARACTER,
        });
    }
    line
}

fn is_sign(letters: &[Letter], at: usize, sign: char) -> bool {
    let letter = letters.get(at);
    letter.is_some_and(|letter| letter.character == sign && !letter.is_code)
}

fn signs_before(letters: &[Letter], end: usize, sign: char) -> usize {
    let signs = (0..end).rev();
    signs.take_while(|at| is_sign(letters, *at, sign)).count()
}

fn is_blank(letters: &[Letter], at: usize) -> bool {
    letters
        .get(at)
        .is_none_or(|letter| letter.character.is_whitespace())
}

fn between_signs(letters: &[Letter], sign: char) -> Option<Marked> {
    let count = signs_before(letters, letters.len(), sign);
    let change = Change::of_signs(sign, count).filter(|_| count <= MOST_SIGNS)?;
    let closing = letters.len() - count..letters.len();
    let last = closing.start.checked_sub(1)?;
    if is_blank(letters, last) || is_escaped(letters, closing.start) {
        return None;
    }
    let mut end = closing.start;
    while end > 0 {
        let signs = signs_before(letters, end, sign);
        if signs == 0 {
            end -= 1;
            continue;
        }
        let opening = end - signs..end;
        let follows_a_word = opening.start.checked_sub(1).is_some_and(|before| {
            letters
                .get(before)
                .is_some_and(|letter| letter.character.is_alphanumeric())
        });
        let opens = signs == count
            && end < closing.start
            && !is_blank(letters, end)
            && !follows_a_word
            && !is_escaped(letters, opening.start);
        if opens {
            return Some(Marked {
                content: end..closing.start,
                opening,
                closing,
                change,
            });
        }
        end = opening.start;
    }
    None
}

fn is_escaped(letters: &[Letter], at: usize) -> bool {
    signs_before(letters, at, ESCAPE) % 2 == 1
}

fn opening_bracket(letters: &[Letter], closing: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0_usize;
    for at in (0..=closing).rev() {
        if is_sign(letters, at, close) {
            depth += 1;
        } else if is_sign(letters, at, open) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

fn linked(letters: &[Letter], address_of: &dyn Fn(&str) -> Option<Arc<str>>) -> Option<Marked> {
    let last = letters.len().checked_sub(1)?;
    let address = opening_bracket(letters, last, '(', ')')?;
    let close = address.checked_sub(1)?;
    if !is_sign(letters, close, ']') {
        return None;
    }
    let open = opening_bracket(letters, close, '[', ']')?;
    let is_picture = open
        .checked_sub(1)
        .is_some_and(|at| is_sign(letters, at, '!'));
    let mut covered = open + 1..close;
    if is_picture || is_escaped(letters, open) || covered.all(|at| is_blank(letters, at)) {
        return None;
    }
    let typed = letters.get(address + 1..last)?.iter();
    let typed: String = typed.map(|letter| letter.character).collect();
    Some(Marked {
        opening: open..open + 1,
        content: open + 1..close,
        closing: close..last + 1,
        change: Change::Link(address_of(&typed)?),
    })
}
