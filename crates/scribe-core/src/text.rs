use crate::{ByteOffset, CharOffset, Marks};
use std::sync::Arc;

pub const OBJECT_CHARACTER: char = '\u{FFFC}';
pub const LINE_BREAK: char = '\u{2028}';

#[derive(Clone, Debug, PartialEq)]
pub struct MarkRun {
    pub length: u32,
    pub marks: Marks,
}

#[derive(Clone, Debug)]
pub struct Text {
    content: Arc<str>,
    runs: Arc<[MarkRun]>,
    length: u32,
}

impl Text {
    pub fn plain(content: &str) -> Self {
        Self::marked(content, Marks::default())
    }

    pub fn marked(content: &str, marks: Marks) -> Self {
        let length = char_count(content);
        Self::assemble(content, vec![MarkRun { length, marks }], length)
    }

    pub fn from_runs(content: &str, runs: Vec<MarkRun>) -> Option<Self> {
        let length = char_count(content);
        let covered = runs
            .iter()
            .try_fold(0u32, |sum, run| sum.checked_add(run.length));
        (covered == Some(length)).then(|| Self::assemble(content, runs, length))
    }

    pub fn as_str(&self) -> &str {
        &self.content
    }

    pub fn runs(&self) -> &[MarkRun] {
        &self.runs
    }

    pub fn len(&self) -> CharOffset {
        CharOffset(self.length)
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn byte_offset(&self, offset: CharOffset) -> Option<ByteOffset> {
        if self.content.len() == self.length as usize {
            return (offset.0 <= self.length).then_some(ByteOffset(offset.0 as usize));
        }
        self.content
            .char_indices()
            .map(|(byte, _)| byte)
            .chain([self.content.len()])
            .nth(offset.0 as usize)
            .map(ByteOffset)
    }

    pub fn char_offset(&self, offset: ByteOffset) -> Option<CharOffset> {
        self.content
            .get(..offset.0)
            .map(|before| CharOffset(char_count(before)))
    }

    pub fn slice(&self, from: CharOffset, to: CharOffset) -> Option<Self> {
        if from > to {
            return None;
        }
        let content = self
            .content
            .get(self.byte_offset(from)?.0..self.byte_offset(to)?.0)?;
        let mut start = 0;
        let runs = self
            .runs
            .iter()
            .filter_map(|run| {
                let end = start + run.length;
                let shared = end.min(to.0).saturating_sub(start.max(from.0));
                start = end;
                (shared > 0).then(|| MarkRun {
                    length: shared,
                    marks: run.marks.clone(),
                })
            })
            .collect();
        Some(Self::assemble(content, runs, to.0 - from.0))
    }

    #[must_use]
    pub fn joined(&self, following: &Self) -> Self {
        let content = [self.as_str(), following.as_str()].concat();
        let runs = self
            .runs
            .iter()
            .chain(following.runs.iter())
            .cloned()
            .collect();
        Self::assemble(&content, runs, self.length + following.length)
    }

    fn assemble(content: &str, runs: Vec<MarkRun>, length: u32) -> Self {
        Self {
            content: Arc::from(content),
            runs: merged(runs).into(),
            length,
        }
    }
}

impl Default for Text {
    fn default() -> Self {
        Self::plain("")
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        self.content == other.content && self.runs == other.runs
    }
}

fn char_count(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

fn merged(runs: Vec<MarkRun>) -> Vec<MarkRun> {
    let mut result: Vec<MarkRun> = Vec::with_capacity(runs.len());
    for run in runs.into_iter().filter(|run| run.length > 0) {
        match result.last_mut() {
            Some(last) if last.marks == run.marks => last.length += run.length,
            _ => result.push(run),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{MarkRun, Text};
    use crate::{ByteOffset, CharOffset, Look, Marks};
    use proptest::prelude::*;

    fn bold(text: &str) -> Text {
        Text::marked(text, Marks::of(Look::BOLD))
    }

    #[test]
    fn offsets_count_code_points_and_not_bytes() {
        let text = Text::plain("né🎲!");
        assert_eq!(text.len(), CharOffset(4));
        assert_eq!(text.byte_offset(CharOffset(3)), Some(ByteOffset(7)));
        assert_eq!(text.char_offset(ByteOffset(7)), Some(CharOffset(3)));
        assert_eq!(text.char_offset(ByteOffset(2)), None);
        assert_eq!(text.byte_offset(CharOffset(5)), None);
    }

    #[test]
    fn neighbours_with_the_same_marks_become_one_run() {
        let text = bold("ab").joined(&bold("cd"));
        assert_eq!(text, bold("abcd"));
        assert_eq!(text.runs().len(), 1);
    }

    #[test]
    fn runs_must_cover_the_text() {
        let run = MarkRun {
            length: 2,
            marks: Marks::default(),
        };
        assert!(Text::from_runs("abc", vec![run]).is_none());
    }

    proptest! {
        #[test]
        fn cutting_and_joining_gives_the_text_back(before in "\\PC{0,12}", after in "\\PC{0,12}", cut in 0u32..30) {
            let text = Text::plain(&before).joined(&bold(&after));
            let cut = CharOffset(cut.min(text.len().0));
            let first = text.slice(CharOffset(0), cut).unwrap();
            let second = text.slice(cut, text.len()).unwrap();
            prop_assert_eq!(first.joined(&second), text);
        }
    }
}
