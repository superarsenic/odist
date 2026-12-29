use crate::{
    AnnotationRole, AnnotationSet, Attributes, CharOffset, Document, Id, Node, Position,
    ResolvedStyles, Text, attribute,
};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub const TAG_SIGN: char = '#';
const NESTING: char = '/';
pub const LONGEST_TAG: usize = 60;
const NOT_BEFORE_A_TAG: [char; 5] = [TAG_SIGN, '&', '/', '=', '-'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenTag {
    pub from: CharOffset,
    pub to: CharOffset,
    pub name: Arc<str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagCount {
    pub name: Arc<str>,
    pub count: usize,
}

fn is_in_name(letter: char) -> bool {
    let joins_the_letter_before = || !letter.is_ascii() && letter.escape_debug().len() > 1;
    letter.is_alphanumeric() || matches!(letter, '_' | '-') || joins_the_letter_before()
}

fn length_of_name(letters: &[char]) -> usize {
    if !letters.first().is_some_and(|first| first.is_alphabetic()) {
        return 0;
    }
    let all = letters.iter().zip(1..).take_while(|(letter, next)| {
        let is_nesting = || {
            let next = letters.get(*next);
            **letter == NESTING && next.is_some_and(|next| next.is_alphanumeric())
        };
        is_in_name(**letter) || is_nesting()
    });
    let all = all.count();
    let hyphens = letters[..all].iter().rev();
    all - hyphens.take_while(|letter| **letter == '-').count()
}

pub fn tag_key(name: &str) -> String {
    name.to_lowercase()
}

pub fn tag_keys_with_parents(name: &str) -> impl Iterator<Item = String> {
    let parents = name.match_indices(NESTING);
    let parents = parents.filter_map(|(end, _)| name.get(..end));
    std::iter::once(name).chain(parents).map(tag_key)
}

pub fn renamed_tag(name: &str, former: &str, new: &str) -> Option<String> {
    if tag_key(name) == former {
        return Some(new.to_owned());
    }
    let mut ends = name.match_indices(NESTING).map(|(end, _)| end);
    let end = ends.find(|end| name.get(..*end).is_some_and(|part| tag_key(part) == former))?;
    let renamed = format!("{new}{}", name.get(end..)?);
    tag_name(&renamed).is_some().then_some(renamed)
}

pub fn tag_name(typed: &str) -> Option<&str> {
    let typed = typed.trim();
    let name = typed.strip_prefix(TAG_SIGN).unwrap_or(typed);
    let letters: Vec<char> = name.chars().collect();
    let is_whole = !letters.is_empty() && length_of_name(&letters) == letters.len();
    (is_whole && letters.len() <= LONGEST_TAG).then_some(name)
}

pub fn wanted_tags(typed: &str) -> Option<Vec<String>> {
    let words = typed.split_whitespace();
    let names = words.map(|word| word.strip_prefix(TAG_SIGN).and_then(tag_name).map(tag_key));
    let names: Vec<String> = names.collect::<Option<_>>()?;
    (!names.is_empty()).then_some(names)
}

pub fn tag_begun_before(text: &Text, caret: CharOffset) -> Option<WrittenTag> {
    let letters: Vec<char> = text.as_str().chars().take(caret.0 as usize).collect();
    let begun = letters
        .iter()
        .rev()
        .take_while(|letter| is_in_name(**letter) || **letter == NESTING);
    let start = letters.len() - begun.count();
    let sign = start.checked_sub(1)?;
    let is_tag = letters[sign] == TAG_SIGN && may_follow(sign.checked_sub(1).map(|at| letters[at]));
    let name: String = letters[start..].iter().collect();
    let is_begun = name.chars().next().is_none_or(char::is_alphabetic);
    (is_tag && is_begun).then(|| WrittenTag {
        from: CharOffset(sign as u32),
        to: caret,
        name: name.into(),
    })
}

fn may_follow(before: Option<char>) -> bool {
    before.is_none_or(|before| !is_in_name(before) && !NOT_BEFORE_A_TAG.contains(&before))
}

fn is_deleted(annotations: &AnnotationSet) -> bool {
    let mut marks = annotations.iter();
    marks.any(|mark| mark.role == AnnotationRole::Deletion)
}

pub fn written_tags(text: &Text) -> Vec<WrittenTag> {
    if !text.as_str().contains(TAG_SIGN) {
        return Vec::new();
    }
    let letters: Vec<char> = text.as_str().chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < letters.len() {
        let before = at.checked_sub(1).map(|before| letters[before]);
        if letters[at] != TAG_SIGN || !may_follow(before) {
            at += 1;
            continue;
        }
        let length = length_of_name(&letters[at + 1..]);
        let end = at + 1 + length;
        let (from, to) = (CharOffset(at as u32), CharOffset(end as u32));
        let counts = (1..=LONGEST_TAG).contains(&length)
            && text.marks_at(from).is_none_or(|marks| {
                marks.style != Some(crate::CharacterStyleRef::Code)
                    && !is_deleted(&marks.annotations)
            });
        if counts {
            found.push(WrittenTag {
                from,
                to,
                name: letters[at + 1..end].iter().collect::<String>().into(),
            });
        }
        at = end;
    }
    found
}

pub fn given_tags(attributes: &Attributes) -> Vec<&str> {
    let kept = attributes.get(attribute::TAGS).and_then(Value::as_array);
    let names = kept.into_iter().flatten().filter_map(Value::as_str);
    names.filter_map(tag_name).collect()
}

fn given_keys(attributes: &Attributes) -> impl Iterator<Item = String> {
    given_tags(attributes)
        .into_iter()
        .flat_map(tag_keys_with_parents)
}

fn keys_of(node: &Node) -> HashSet<String> {
    let written = node.text().map(written_tags).unwrap_or_default();
    let written = written.iter().map(|tag| &*tag.name);
    let mut keys: HashSet<String> = written.flat_map(tag_keys_with_parents).collect();
    keys.extend(given_keys(&node.attributes));
    keys
}

fn holding_tags(document: &Document) -> impl Iterator<Item = &Arc<Node>> {
    let mut seen = HashSet::new();
    document.blocks().flat_map(move |block| {
        let around = document.ancestors(block.id);
        let around: Vec<_> = around.filter(|node| seen.insert(node.id)).collect();
        let is_among_them = around.iter().any(|node| node.id == block.id);
        around.into_iter().chain((!is_among_them).then_some(block))
    })
}

pub fn count_tags(document: &Document) -> Vec<TagCount> {
    let mut counts: BTreeMap<String, TagCount> = BTreeMap::new();
    let mut add = |name: &str| {
        let count = counts.entry(tag_key(name)).or_insert_with(|| TagCount {
            name: name.into(),
            count: 0,
        });
        count.count += 1;
    };
    given_tags(document.details())
        .into_iter()
        .for_each(&mut add);
    for node in holding_tags(document) {
        given_tags(&node.attributes).into_iter().for_each(&mut add);
        let written = node.text().map(written_tags).unwrap_or_default();
        written.iter().for_each(|tag| add(&tag.name));
    }
    counts.into_values().collect()
}

struct Section {
    level: u8,
    keys: HashSet<String>,
}

pub fn find_tagged(
    document: &Document,
    styles: &ResolvedStyles,
    wanted: &[String],
) -> Vec<Position> {
    let has_all = |sets: &[&HashSet<String>]| {
        let mut wanted = wanted.iter();
        wanted.all(|key| sets.iter().any(|set| set.contains(key)))
    };
    let chapter: HashSet<String> = given_keys(document.details()).collect();
    if has_all(&[&chapter]) {
        let first = document.first_block();
        return first
            .map(|first| Position::new(first.id, 0))
            .into_iter()
            .collect();
    }
    let boxes = keys_of_boxes(document);
    let notes = document.notes().map(|notes| notes.id);
    let mut sections: Vec<Section> = Vec::new();
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for block in document.blocks() {
        if notes.is_some_and(|notes| document.is_within(block.id, notes)) {
            sections.clear();
        }
        let own = keys_of(block);
        let level = styles.built_in_base(block.style).heading_level();
        if level > 0 && block.parent.is_none() {
            while sections.last().is_some_and(|last| last.level >= level) {
                sections.pop();
            }
            let was_found = has_all(&around(&chapter, &sections));
            sections.push(Section { level, keys: own });
            if !was_found && has_all(&around(&chapter, &sections)) {
                found.push(Position::new(block.id, 0));
            }
            continue;
        }
        let mut sets = around(&chapter, &sections);
        if has_all(&sets) {
            continue;
        }
        let unit = document
            .ancestors(block.id)
            .filter(|node| boxes.contains_key(&node.id))
            .last();
        match unit.and_then(|unit| Some((unit.id, boxes.get(&unit.id)?))) {
            Some((id, _)) if seen.contains(&id) => {}
            Some((id, keys)) => {
                seen.insert(id);
                sets.push(keys);
                if has_all(&sets) {
                    found.push(Position::new(block.id, 0));
                }
            }
            None => {
                sets.push(&own);
                if has_all(&sets) {
                    found.push(Position::new(block.id, 0));
                }
            }
        }
    }
    found
}

fn around<'a>(chapter: &'a HashSet<String>, sections: &'a [Section]) -> Vec<&'a HashSet<String>> {
    let inside = sections.iter().map(|section| &section.keys);
    std::iter::once(chapter).chain(inside).collect()
}

fn keys_of_boxes(document: &Document) -> HashMap<Id, HashSet<String>> {
    let mut boxes: HashMap<Id, HashSet<String>> = HashMap::new();
    for block in document.blocks() {
        let own = keys_of(block);
        let mut inside = own;
        for node in document
            .ancestors(block.id)
            .filter(|node| node.id != block.id)
        {
            inside.extend(given_keys(&node.attributes));
            if node.is_framed() && !node.is_field() {
                boxes.entry(node.id).or_default().extend(inside.clone());
            }
        }
    }
    boxes
}
