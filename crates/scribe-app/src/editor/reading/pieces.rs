use scribe_core::{CharOffset, LINE_BREAK};
use scribe_text::ParagraphLayout;
use std::collections::{BTreeMap, BTreeSet};

const LONGEST_PIECE: usize = 255;
const LONGEST_CHARACTER: usize = 255;
const WIDTH_OF_A_LETTER_IN_A_LABEL: f32 = 8.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub line: usize,
    pub is_right_to_left: bool,
    pub text: String,
    pub character_lengths: Vec<u8>,
    pub word_starts: Vec<u8>,
    pub left: f32,
    pub right: f32,
    pub positions: Vec<f32>,
    pub widths: Vec<f32>,
    starts: Vec<CharOffset>,
    end: CharOffset,
}

struct Character {
    start: CharOffset,
    end: CharOffset,
    is_right_to_left: bool,
    is_word_start: bool,
    text: String,
    left: f32,
    right: f32,
}

impl Piece {
    fn new(line: usize, is_right_to_left: bool, start: CharOffset, x: f32) -> Self {
        Self {
            line,
            is_right_to_left,
            left: x,
            right: x,
            end: start,
            ..Self::default()
        }
    }

    pub fn of_label(label: &str, is_followed: bool) -> Self {
        let start = CharOffset(0);
        let mut piece = Self::new(0, false, start, 0.0);
        let mut follows_a_word = false;
        for (index, letter) in label.chars().take(LONGEST_PIECE - 1).enumerate() {
            let left = index as f32 * WIDTH_OF_A_LETTER_IN_A_LABEL;
            let is_in_word = !letter.is_whitespace();
            piece.add(&Character {
                start,
                end: start,
                is_right_to_left: false,
                is_word_start: is_in_word && !follows_a_word,
                text: letter.into(),
                left,
                right: left + WIDTH_OF_A_LETTER_IN_A_LABEL,
            });
            follows_a_word = is_in_word;
        }
        if is_followed {
            piece.end_paragraph();
        }
        piece
    }

    fn accepts(&self, character: &Character) -> bool {
        self.starts.len() < LONGEST_PIECE
            && (self.starts.is_empty() || self.is_right_to_left == character.is_right_to_left)
    }

    fn add(&mut self, character: &Character) {
        if self.starts.is_empty() {
            self.is_right_to_left = character.is_right_to_left;
            (self.left, self.right) = (character.left, character.right);
        }
        if character.is_word_start {
            self.word_starts.push(self.starts.len() as u8);
        }
        self.left = self.left.min(character.left);
        self.right = self.right.max(character.right);
        self.text.push_str(&character.text);
        self.character_lengths.push(character.text.len() as u8);
        self.positions.push(character.left);
        self.widths.push(character.right - character.left);
        self.starts.push(character.start);
        self.end = character.end;
    }

    fn end_paragraph(&mut self) {
        let end = if self.is_right_to_left {
            self.left
        } else {
            self.right
        };
        self.text.push('\n');
        self.character_lengths.push(1);
        self.positions.push(end);
        self.widths.push(0.0);
        self.starts.push(self.end);
    }

    fn measure_from_its_start(&mut self) {
        for (position, width) in self.positions.iter_mut().zip(&self.widths) {
            *position = if self.is_right_to_left {
                self.right - *position - width
            } else {
                *position - self.left
            };
        }
    }

    pub fn first(&self) -> CharOffset {
        self.starts.first().copied().unwrap_or(self.end)
    }

    pub fn index_of(&self, offset: CharOffset) -> usize {
        self.starts.partition_point(|start| *start < offset)
    }

    pub fn offset_at(&self, index: usize) -> CharOffset {
        self.starts.get(index).copied().unwrap_or(self.end)
    }

    pub fn is_behind_paragraph(&self, index: usize) -> bool {
        self.text.ends_with('\n') && index >= self.starts.len()
    }
}

pub type Described = BTreeMap<CharOffset, String>;

pub fn pieces_of(layout: &ParagraphLayout, described: &Described, is_followed: bool) -> Vec<Piece> {
    let letters: Vec<char> = layout.shown_text().chars().collect();
    let words: BTreeSet<CharOffset> = layout.word_starts().collect();
    let mut pieces: Vec<Piece> = Vec::new();
    for (index, line) in layout.lines().iter().enumerate() {
        let x = layout.caret(line.start).x;
        let mut piece = Piece::new(index, layout.is_right_to_left(), line.start, x);
        let mut offset = line.start;
        while offset < line.end {
            let mut character = character_at(layout, index, offset, &letters, &words);
            if let Some(description) = described.get(&offset) {
                character.text = shortened(description);
                character.is_word_start = true;
            }
            offset = character.end;
            if !piece.accepts(&character) {
                pieces.push(std::mem::take(&mut piece));
                piece = Piece::new(index, character.is_right_to_left, character.start, x);
            }
            piece.add(&character);
        }
        pieces.push(piece);
    }
    if let Some(last) = pieces.last_mut().filter(|_| is_followed) {
        last.end_paragraph();
    }
    for piece in &mut pieces {
        piece.measure_from_its_start();
    }
    pieces
}

fn shortened(description: &str) -> String {
    let mut end = description.len().min(LONGEST_CHARACTER);
    while !description.is_char_boundary(end) {
        end -= 1;
    }
    description[..end].replace('\n', " ")
}

fn character_at(
    layout: &ParagraphLayout,
    line: usize,
    start: CharOffset,
    letters: &[char],
    words: &BTreeSet<CharOffset>,
) -> Character {
    let line_end = layout.lines()[line].end;
    let next = layout.next_grapheme(start).min(line_end);
    let written = |end: CharOffset| -> String {
        let range = start.0 as usize..end.0 as usize;
        let letters = letters.get(range).unwrap_or_default();
        letters
            .iter()
            .map(|letter| if *letter == LINE_BREAK { '\n' } else { *letter })
            .collect()
    };
    let whole = written(next);
    let (end, text) = if whole.len() > LONGEST_CHARACTER || next <= start {
        let end = CharOffset(start.0 + 1);
        (end, written(end))
    } else {
        (next, whole)
    };
    let runs = &layout.lines()[line].runs;
    let run = runs
        .iter()
        .find(|run| (run.start..run.end).contains(&start));
    let areas = layout.selection_on_line(line, start..end, false);
    let caret = layout.caret(start).x;
    let bound = |edge: fn(f32, f32) -> f32, of: fn(&scribe_scene::Rectangle) -> f32| {
        areas.iter().map(of).reduce(edge).unwrap_or(caret)
    };
    Character {
        start,
        end,
        is_right_to_left: run.map_or(layout.is_right_to_left(), |run| run.right_to_left),
        is_word_start: words.contains(&start),
        text,
        left: bound(f32::min, |area| area.x),
        right: bound(f32::max, |area| area.right()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Described, LONGEST_PIECE, Piece, pieces_of};
    use crate::editor::Page;
    use scribe_core::{CharOffset, Document, DocumentParts, Id, Node, Text};
    use scribe_text::Typesetter;

    fn read(text: &str, width: f32) -> Vec<Piece> {
        let node = Node::paragraph(Text::plain(text));
        let id = node.id;
        let parts = DocumentParts::in_order(Id::generate(), vec![node]);
        let document = Document::from_parts(parts).unwrap();
        let mut page = Page::new(document, Typesetter::with_bundled_fonts());
        page.fit(width, 600.0);
        let written = page.layout_mut().paragraph(id).unwrap();
        pieces_of(written.layout(), &Described::new(), true)
    }

    fn words(piece: &Piece) -> Vec<String> {
        let letters: Vec<char> = piece.text.chars().collect();
        let mut starts: Vec<usize> = piece.word_starts.iter().map(|at| *at as usize).collect();
        starts.push(letters.len());
        starts
            .windows(2)
            .map(|pair| letters[pair[0]..pair[1]].iter().collect())
            .collect()
    }

    fn assert_measured(piece: &Piece) {
        let count = piece.character_lengths.len();
        assert!(count <= LONGEST_PIECE);
        assert_eq!((piece.positions.len(), piece.widths.len()), (count, count));
        let bytes: usize = piece.character_lengths.iter().map(|l| *l as usize).sum();
        assert_eq!(bytes, piece.text.len());
        for (position, width) in piece.positions.iter().zip(&piece.widths) {
            assert!(*position >= -0.01 && position + width <= piece.right - piece.left + 0.01);
        }
    }

    #[test]
    fn a_line_becomes_characters_and_words() {
        let pieces = read("Salt and ice", 600.0);
        let [piece] = pieces.as_slice() else {
            panic!("{pieces:?}");
        };
        assert_eq!(piece.text, "Salt and ice\n");
        assert_eq!(words(piece), ["Salt ", "and ", "ice\n"]);
        assert!(piece.positions.is_sorted());
        assert_measured(piece);
    }

    #[test]
    fn a_label_is_read_in_words_and_stands_for_one_place() {
        let piece = Piece::of_label("portrait (acme.ttrpg)", true);
        assert_eq!(words(&piece), ["portrait ", "(acme.ttrpg)\n"]);
        assert_measured(&piece);
        for index in 0..=21 {
            assert_eq!(piece.offset_at(index), CharOffset(0));
        }
        assert!(piece.is_behind_paragraph(22));
    }

    #[test]
    fn an_empty_paragraph_is_one_line_break() {
        let pieces = read("", 600.0);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].text, "\n");
        assert_measured(&pieces[0]);
    }

    #[test]
    fn joined_emoji_and_accents_are_single_characters() {
        let pieces = read("a👨‍👩‍👧‍👦e\u{301}", 600.0);
        assert_eq!(pieces[0].character_lengths, [1, 25, 3, 1]);
        assert_eq!(pieces[0].offset_at(2), CharOffset(8));
        assert_eq!(pieces[0].index_of(CharOffset(8)), 2);
    }

    #[test]
    fn wrapped_lines_keep_the_whole_text_in_order() {
        let text = "The river ran straight through the city ".repeat(6);
        let pieces = read(&text, 200.0);
        assert!(pieces.last().unwrap().line > 2);
        let joined: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
        assert_eq!(joined, format!("{text}\n"));
        pieces.iter().for_each(assert_measured);
    }

    #[test]
    fn a_long_line_is_divided() {
        let pieces = read(&"i".repeat(300), 5000.0);
        let lengths: Vec<usize> = pieces.iter().map(|p| p.character_lengths.len()).collect();
        assert_eq!(lengths, [255, 46]);
        assert!(pieces.iter().all(|piece| piece.line == 0));
        assert!((pieces[0].right - pieces[1].left).abs() < 0.01);
        assert_eq!(pieces[1].word_starts, [] as [u8; 0]);
    }

    #[test]
    fn right_to_left_text_is_measured_from_the_right() {
        let pieces = read("שלום abc", 600.0);
        assert!(pieces[0].is_right_to_left);
        assert!(!pieces[1].is_right_to_left);
        assert_eq!(pieces[1].text, "abc\n");
        assert!(pieces[1].right <= pieces[0].left + 0.01);
        for piece in &pieces {
            assert!(piece.positions[..3].is_sorted());
            assert_measured(piece);
        }
    }
}
