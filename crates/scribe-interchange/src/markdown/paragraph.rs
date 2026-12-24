use crate::picture::Picture;
use scribe_core::{CharOffset, LINE_BREAK, MarkRun, Marks, Node, OBJECT_CHARACTER, Text};

const PARAGRAPH_SEPARATOR: char = '\u{2029}';

#[derive(Clone, Debug)]
pub struct OpenParagraph {
    pub node: Node,
    content: String,
    runs: Vec<MarkRun>,
}

impl OpenParagraph {
    pub fn new(node: Node) -> Self {
        Self {
            node,
            content: String::new(),
            runs: Vec::new(),
        }
    }

    pub fn append(&mut self, text: &str, marks: &Marks) {
        let shown = text.chars().filter_map(shown_as);
        let before = self.content.len();
        self.content.extend(shown);
        let added = self.content.get(before..).unwrap_or_default();
        self.add_run(added.chars().count(), marks);
    }

    pub fn append_object(&mut self, marks: &Marks) {
        self.content.push(OBJECT_CHARACTER);
        self.add_run(1, marks);
    }

    pub fn ends_with_space(&self) -> bool {
        self.content.ends_with(' ')
    }

    pub fn into_text(self) -> Text {
        Text::from_runs(&self.content, self.runs).unwrap_or_default()
    }

    fn add_run(&mut self, length: usize, marks: &Marks) {
        let length = u32::try_from(length).unwrap_or(u32::MAX);
        match self.runs.last_mut() {
            Some(last) if last.marks == *marks => last.length += length,
            _ => self.runs.push(MarkRun {
                length,
                marks: marks.clone(),
            }),
        }
    }
}

fn shown_as(letter: char) -> Option<char> {
    match letter {
        '\n' | PARAGRAPH_SEPARATOR => Some(' '),
        '\t' => Some('\t'),
        OBJECT_CHARACTER => None,
        letter => (letter >= ' ').then_some(letter),
    }
}

pub fn is_blank(letter: char) -> bool {
    matches!(letter, ' ' | '\t' | LINE_BREAK)
}

pub fn trimmed(text: Text) -> Text {
    let content = text.as_str();
    let before = content.chars().take_while(|letter| is_blank(*letter));
    let start = u32::try_from(before.count()).unwrap_or(0);
    let after = content.chars().rev().take_while(|letter| is_blank(*letter));
    let end = text.len().0 - u32::try_from(after.count()).unwrap_or(0);
    if (start, end) == (0, text.len().0) {
        return text;
    }
    let kept = text.slice(CharOffset(start), CharOffset(end.max(start)));
    kept.unwrap_or_default()
}

pub fn pictures_alone(text: &Text) -> Vec<Picture> {
    let mut pictures = Vec::new();
    let mut rest = text.as_str().chars();
    for run in text.runs() {
        let mut covered = rest.by_ref().take(run.length as usize);
        let object = run.marks.object.as_deref();
        match object.and_then(Picture::of_object) {
            Some(picture) => covered.for_each(|_| pictures.push(picture.clone())),
            None if covered.all(is_blank) => {}
            None => return Vec::new(),
        }
    }
    pictures
}
