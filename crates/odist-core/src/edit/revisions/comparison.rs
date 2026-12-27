use crate::footnote::FOOTNOTE_OBJECT;
use crate::text::merged;
use crate::{
    AnnotationSet, CharOffset, ColorChoice, Content, Document, DocumentParts, Id, Look, MarkRun,
    Marks, NamedColor, Node, NodeKind, Text,
};

const LARGEST_TABLE: usize = 4_000_000;
const LEAST_LIKENESS: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    None,
    Added,
    Removed,
}

impl Change {
    fn mark(self, marks: &Marks) -> Marks {
        let color = |color| Some(ColorChoice::Named(color));
        match self {
            Self::None => marks.clone(),
            Self::Added => Marks {
                highlight: color(NamedColor::Green),
                ..marks.clone()
            },
            Self::Removed => Marks {
                highlight: color(NamedColor::Red),
                look: marks.look | Look::STRIKETHROUGH,
                ..marks.clone()
            },
        }
    }
}

pub fn compared(old: &Document, new: &Document) -> Document {
    let mut comparison = Comparison { nodes: Vec::new() };
    let olds: Vec<Root> = roots_of(old);
    let news: Vec<Root> = roots_of(new);
    let same = matches(&olds, &news, |one, two| {
        one.node.kind == two.node.kind && one.text == two.text
    });
    let (mut from, mut to) = (0, 0);
    for (one, two) in same.into_iter().chain([(olds.len(), news.len())]) {
        comparison.add_changed(
            old,
            olds.get(from..one).unwrap_or_default(),
            new,
            news.get(to..two).unwrap_or_default(),
        );
        if let Some(root) = news.get(two) {
            comparison.add_tree(new, root.node, None, Change::None);
        }
        (from, to) = (one + 1, two + 1);
    }
    let parts = DocumentParts::in_order(Id::generate(), comparison.nodes);
    Document::from_parts(parts).unwrap_or_else(|_| new.clone())
}

struct Root<'a> {
    node: &'a Node,
    text: String,
}

fn roots_of(document: &Document) -> Vec<Root<'_>> {
    let roots = document.body_roots().iter();
    roots
        .filter_map(|id| document.node(*id))
        .map(|node| {
            let own = node.text().map(Text::as_str);
            let held = document.blocks_within(node.id);
            let held = held.filter_map(|node| Some(node.text()?.as_str()));
            let text: Vec<&str> = match own {
                Some(own) => vec![own],
                None => held.collect(),
            };
            Root {
                node,
                text: text.join("\n"),
            }
        })
        .collect()
}

struct Comparison {
    nodes: Vec<Node>,
}

impl Comparison {
    fn add_changed(&mut self, old: &Document, olds: &[Root], new: &Document, news: &[Root]) {
        let mut waiting = olds.iter().peekable();
        for root in news {
            let pair = waiting.next_if(|former| are_alike(former, root));
            match pair.and_then(|former| Some((former.node.text()?, root.node.text()?))) {
                Some((before, after)) => {
                    let text = compared_text(before, after);
                    self.nodes.push(Node {
                        content: Content::Text(text),
                        ..plain_copy(root.node, None)
                    });
                }
                None => self.add_tree(new, root.node, None, Change::Added),
            }
        }
        for former in waiting {
            self.add_tree(old, former.node, None, Change::Removed);
        }
    }

    fn add_tree(&mut self, source: &Document, node: &Node, parent: Option<Id>, change: Change) {
        let mut copy = plain_copy(node, parent);
        if let Some(text) = node.text() {
            let mut written = Written::default();
            written.add(text, change);
            copy.content = Content::Text(written.text());
        }
        let id = copy.id;
        self.nodes.push(copy);
        for child in node.children().iter().filter_map(|id| source.node(*id)) {
            self.add_tree(source, child, Some(id), change);
        }
    }
}

fn plain_copy(node: &Node, parent: Option<Id>) -> Node {
    Node {
        id: Id::generate(),
        parent,
        annotations: AnnotationSet::default(),
        content: match &node.content {
            Content::Children(_) => Content::Children([].into()),
            other => other.clone(),
        },
        ..node.clone()
    }
}

fn are_alike(one: &Root, two: &Root) -> bool {
    let are_paragraphs = [one, two]
        .iter()
        .all(|root| root.node.kind == NodeKind::Paragraph);
    if !are_paragraphs {
        return false;
    }
    let (before, after) = (words_of(&one.text), words_of(&two.text));
    let is_word = |word: &&str| word.chars().any(char::is_alphanumeric);
    let count = |words: &[&str]| words.iter().filter(|word| is_word(word)).count();
    let shared = matches(&before, &after, |one, two| one == two);
    let shared = shared
        .iter()
        .filter_map(|(index, _)| before.get(*index))
        .filter(|word| is_word(word))
        .count();
    one.node.id == two.node.id || shared * LEAST_LIKENESS >= count(&before).max(count(&after))
}

fn compared_text(before: &Text, after: &Text) -> Text {
    let (olds, news) = (words_of(before.as_str()), words_of(after.as_str()));
    let same = matches(&olds, &news, |one, two| one == two);
    let mut written = Written::default();
    let (mut from, mut to) = (0, 0);
    let (mut old_at, mut new_at) = (0, 0);
    let length = |words: Option<&[&str]>| -> u32 {
        let words = words.unwrap_or_default().iter();
        words.map(|word| word.chars().count() as u32).sum()
    };
    for (one, two) in same.into_iter().chain([(olds.len(), news.len())]) {
        let removed = length(olds.get(from..one));
        let added = length(news.get(to..two));
        written.add_part(before, old_at, removed, Change::Removed);
        written.add_part(after, new_at, added, Change::Added);
        let kept = length(news.get(two..(two + 1).min(news.len())));
        written.add_part(after, new_at + added, kept, Change::None);
        old_at += removed + kept;
        new_at += added + kept;
        (from, to) = (one + 1, two + 1);
    }
    written.text()
}

#[derive(Default)]
struct Written {
    content: String,
    runs: Vec<MarkRun>,
}

impl Written {
    fn add_part(&mut self, text: &Text, at: u32, length: u32, change: Change) {
        let part = text.slice(CharOffset(at), CharOffset(at + length));
        if let Some(part) = part.filter(|part| !part.is_empty()) {
            self.add(&part, change);
        }
    }

    fn add(&mut self, text: &Text, change: Change) {
        let mut letters = text.as_str().chars();
        for run in text.runs() {
            let part: String = letters.by_ref().take(run.length as usize).collect();
            let object = run.marks.object.as_ref();
            if object.is_some_and(|object| &*object.kind == FOOTNOTE_OBJECT) {
                continue;
            }
            self.content.push_str(&part);
            let marks = Marks {
                annotations: AnnotationSet::default(),
                ..change.mark(&run.marks)
            };
            self.runs.push(MarkRun {
                length: run.length,
                marks,
            });
        }
    }

    fn text(self) -> Text {
        let plain = Text::plain(&self.content);
        Text::from_runs(&self.content, merged(self.runs)).unwrap_or(plain)
    }
}

fn words_of(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut start = 0;
    let mut last: Option<char> = None;
    for (at, letter) in text.char_indices() {
        let continues = last.is_some_and(|last| last.is_alphanumeric() && letter.is_alphanumeric());
        if last.is_some() && !continues {
            words.extend(text.get(start..at));
            start = at;
        }
        last = Some(letter);
    }
    if last.is_some() {
        words.extend(text.get(start..));
    }
    words
}

fn matches<T>(olds: &[T], news: &[T], are_same: impl Fn(&T, &T) -> bool) -> Vec<(usize, usize)> {
    let pairs = || olds.iter().zip(news);
    let front = pairs().take_while(|(one, two)| are_same(one, two)).count();
    let most = olds.len().min(news.len()) - front;
    let back = olds
        .iter()
        .rev()
        .zip(news.iter().rev())
        .take(most)
        .take_while(|(one, two)| are_same(one, two))
        .count();
    let old_middle = olds.get(front..olds.len() - back).unwrap_or_default();
    let new_middle = news.get(front..news.len() - back).unwrap_or_default();
    let middle = longest_shared(old_middle, new_middle, are_same);
    let mut found: Vec<(usize, usize)> = (0..front).map(|index| (index, index)).collect();
    found.extend(
        middle
            .into_iter()
            .map(|(one, two)| (one + front, two + front)),
    );
    let ends = (olds.len() - back, news.len() - back);
    found.extend((0..back).map(|index| (ends.0 + index, ends.1 + index)));
    found
}

fn longest_shared<T>(
    olds: &[T],
    news: &[T],
    are_same: impl Fn(&T, &T) -> bool,
) -> Vec<(usize, usize)> {
    let width = news.len() + 1;
    if olds.len().saturating_mul(width) > LARGEST_TABLE {
        return Vec::new();
    }
    let mut lengths = vec![0_u32; (olds.len() + 1) * width];
    let length = |lengths: &[u32], one: usize, two: usize| {
        lengths.get(one * width + two).copied().unwrap_or(0)
    };
    for (one, old) in olds.iter().enumerate().rev() {
        for (two, new) in news.iter().enumerate().rev() {
            let longest = if are_same(old, new) {
                length(&lengths, one + 1, two + 1) + 1
            } else {
                length(&lengths, one + 1, two).max(length(&lengths, one, two + 1))
            };
            if let Some(entry) = lengths.get_mut(one * width + two) {
                *entry = longest;
            }
        }
    }
    let (mut one, mut two) = (0, 0);
    let mut found = Vec::new();
    while let (Some(old), Some(new)) = (olds.get(one), news.get(two)) {
        if are_same(old, new) {
            found.push((one, two));
            (one, two) = (one + 1, two + 1);
        } else if length(&lengths, one + 1, two) >= length(&lengths, one, two + 1) {
            one += 1;
        } else {
            two += 1;
        }
    }
    found
}
