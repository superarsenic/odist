const PAIRS: [Pair; 3] = [
    Pair::new('(', ')'),
    Pair::new('[', ']'),
    Pair::new('{', '}'),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub open: char,
    pub close: char,
}

impl Pair {
    pub const fn new(open: char, close: char) -> Self {
        Self { open, close }
    }

    const fn turned(self) -> Self {
        Self::new(self.close, self.open)
    }
}

pub fn enclosing_open(text: &[char], from: usize, pair: Pair) -> Option<usize> {
    let before = text.iter().enumerate().take(from).rev();
    first_unmatched(before, pair.turned())
}

pub fn matching_close(text: &[char], open: usize, pair: Pair) -> Option<usize> {
    first_unmatched(text.iter().enumerate().skip(open + 1), pair)
}

pub fn matching_bracket(text: &[char], from: usize) -> Option<usize> {
    let (at, pair) = text
        .iter()
        .enumerate()
        .skip(from)
        .find_map(|(at, sign)| Some((at, pair_with(*sign)?)))?;
    if text[at] == pair.open {
        matching_close(text, at, pair)
    } else {
        enclosing_open(text, at, pair)
    }
}

fn pair_with(sign: char) -> Option<Pair> {
    PAIRS
        .into_iter()
        .find(|pair| sign == pair.open || sign == pair.close)
}

fn first_unmatched<'t>(
    signs: impl Iterator<Item = (usize, &'t char)>,
    pair: Pair,
) -> Option<usize> {
    let mut depth = 0;
    for (at, sign) in signs {
        if *sign == pair.open {
            depth += 1;
        } else if *sign == pair.close {
            if depth == 0 {
                return Some(at);
            }
            depth -= 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::matching_bracket;

    #[test]
    fn the_first_bracket_from_the_cursor_on_finds_its_partner() {
        let text: Vec<char> = "f(a[b)c]) {".chars().collect();
        assert_eq!(matching_bracket(&text, 0), Some(5));
        assert_eq!(matching_bracket(&text, 2), Some(7));
        assert_eq!(matching_bracket(&text, 7), Some(3));
        assert_eq!(matching_bracket(&text, 8), None);
        assert_eq!(matching_bracket(&text, 9), None);
        assert_eq!(matching_bracket(&text, 11), None);
    }
}
