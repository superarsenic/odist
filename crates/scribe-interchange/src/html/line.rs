use scribe_core::{CharOffset, LINE_BREAK, MarkRun, Marks, OBJECT_CHARACTER, Text};

const HARD_SPACE: char = '\u{A0}';

#[derive(Default)]
pub struct Line {
    content: String,
    runs: Vec<MarkRun>,
    ends_with_loose_space: bool,
    has_break: bool,
}

#[derive(Clone, Copy)]
pub struct Spacing {
    pub keeps_spaces: bool,
    pub keeps_lines: bool,
    pub is_spacer: bool,
}

impl Line {
    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    pub fn is_only_space(&self) -> bool {
        let is_space = |letter| matches!(letter, ' ' | '\t' | LINE_BREAK);
        !self.has_break && self.content.chars().all(is_space)
    }

    pub fn starts_with(&self, wanted: &[&str]) -> Option<usize> {
        wanted
            .iter()
            .position(|start| self.content.starts_with(start))
    }

    pub fn append(&mut self, text: &str, marks: &Marks, spacing: Spacing) {
        let mut added = 0;
        for letter in text.chars() {
            let letter = match letter {
                HARD_SPACE if spacing.is_spacer => ' ',
                letter => letter,
            };
            match letter {
                '\n' if spacing.keeps_lines => {
                    self.push_run(added, marks);
                    added = 0;
                    self.push_break(marks);
                }
                ' ' | '\t' if spacing.keeps_spaces || spacing.is_spacer => {
                    self.content.push(letter);
                    self.ends_with_loose_space = false;
                    added += 1;
                }
                ' ' | '\t' | '\n' | '\r' | '\u{C}' => {
                    let is_shown = !self.content.is_empty()
                        && !self.content.ends_with([' ', '\t', LINE_BREAK]);
                    if is_shown {
                        self.content.push(' ');
                        self.ends_with_loose_space = true;
                        added += 1;
                    }
                }
                OBJECT_CHARACTER => {}
                letter if letter.is_control() => {}
                letter => {
                    self.content
                        .push(if letter == '\u{2029}' { ' ' } else { letter });
                    self.ends_with_loose_space = false;
                    added += 1;
                }
            }
        }
        self.push_run(added, marks);
    }

    pub fn break_line(&mut self, marks: &Marks) {
        self.push_break(marks);
        self.has_break = true;
    }

    fn push_break(&mut self, marks: &Marks) {
        if self.ends_with_loose_space {
            self.shorten();
        }
        self.content.push(LINE_BREAK);
        self.push_run(1, marks);
    }

    pub fn into_text(mut self, dropped: usize) -> Text {
        if self.ends_with_loose_space {
            self.shorten();
        }
        if self.content.ends_with(LINE_BREAK) {
            self.shorten();
        }
        if self.content.chars().all(|letter| letter == HARD_SPACE) {
            return Text::default();
        }
        let text = Text::from_runs(&self.content, self.runs).unwrap_or_default();
        let dropped = u32::try_from(dropped).unwrap_or(0);
        let rest = text.slice(CharOffset(dropped), text.len());
        rest.unwrap_or_default()
    }

    fn shorten(&mut self) {
        self.content.pop();
        self.ends_with_loose_space = false;
        if let Some(last) = self.runs.last_mut() {
            last.length -= 1;
            if last.length == 0 {
                self.runs.pop();
            }
        }
    }

    fn push_run(&mut self, length: u32, marks: &Marks) {
        match self.runs.last_mut() {
            _ if length == 0 => {}
            Some(last) if last.marks == *marks => last.length += length,
            _ => self.runs.push(MarkRun {
                length,
                marks: marks.clone(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Line, Spacing};
    use scribe_core::{Look, Marks};

    const LOOSE: Spacing = Spacing {
        keeps_spaces: false,
        keeps_lines: false,
        is_spacer: false,
    };
    const KEPT: Spacing = Spacing {
        keeps_spaces: true,
        keeps_lines: true,
        ..LOOSE
    };

    fn read(parts: &[(&str, Spacing)]) -> String {
        let mut line = Line::default();
        for (index, (text, spacing)) in parts.iter().enumerate() {
            let look = if index % 2 == 0 {
                Look::BOLD
            } else {
                Look::default()
            };
            match *text {
                "<br>" => line.break_line(&Marks::of(look)),
                text => line.append(text, &Marks::of(look), *spacing),
            }
        }
        let text = line.into_text(0);
        let covered: u32 = text.runs().iter().map(|run| run.length).sum();
        assert_eq!(covered, text.len().0);
        text.as_str().to_owned()
    }

    #[test]
    fn spaces_are_joined_unless_they_are_kept() {
        assert_eq!(read(&[(" \n a  ", LOOSE), (" b\t", LOOSE)]), "a b");
        assert_eq!(read(&[(" a  b\nc ", KEPT)]), " a  b\u{2028}c ");
        assert_eq!(
            read(&[("a ", LOOSE), ("<br>", LOOSE), (" b", LOOSE)]),
            "a\u{2028}b"
        );
        assert_eq!(read(&[("a", LOOSE), ("<br>", LOOSE)]), "a");
        assert_eq!(read(&[("\u{A0}\u{A0}", LOOSE)]), "");
        assert_eq!(read(&[("a\u{A0}b", LOOSE)]), "a\u{A0}b");
        assert_eq!(read(&[("a\u{FFFC}\u{1}\u{0}b\u{2029}c", LOOSE)]), "ab c");
        let run = Spacing {
            is_spacer: true,
            ..LOOSE
        };
        assert_eq!(
            read(&[("a", LOOSE), ("\u{A0} ", run), ("b", LOOSE)]),
            "a  b"
        );
    }
}
