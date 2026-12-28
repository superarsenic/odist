use super::format::{ParagraphFormat, is_on};
use crate::office::tree::Element;
use odist_core::{LIST_LEVEL_COUNT, roman_numeral};
use std::collections::{HashMap, HashSet};

const LEVELS: usize = LIST_LEVEL_COUNT as usize;
const LETTERS: u32 = 26;
const MOST_REPEATED: u32 = 20;
const LARGEST_ROMAN_NUMERAL: u32 = 3999;

#[derive(Clone, Debug, Default)]
pub struct Level {
    pub format: String,
    pub text: String,
    pub start: u32,
    pub paragraph: ParagraphFormat,
    style: Option<String>,
    ends_with_nothing: bool,
}

#[derive(Default)]
struct List {
    outline: u32,
    levels: HashMap<u8, Level>,
    starts: HashMap<u8, u32>,
}

#[derive(Default)]
pub struct Lists {
    outlines: HashMap<u32, HashMap<u8, Level>>,
    lists: HashMap<u32, List>,
    counters: HashMap<u32, [Option<u32>; LEVELS]>,
    begun: HashSet<(u32, u8)>,
}

pub struct Counted<'a> {
    pub level: &'a Level,
    pub number: u32,
    counters: [Option<u32>; LEVELS],
    list: &'a Lists,
    id: u32,
}

fn level_of(element: &Element) -> Option<(u8, Level)> {
    let index: u8 = element.number("w:ilvl")?;
    let value = |name| element.child(name)?.attribute("w:val");
    let level = Level {
        format: value("w:numFmt").unwrap_or("decimal").to_owned(),
        text: value("w:lvlText").unwrap_or_default().to_owned(),
        start: value("w:start")
            .and_then(|start| start.parse().ok())
            .unwrap_or(0),
        paragraph: ParagraphFormat::read(element.child("w:pPr")),
        style: value("w:pStyle").map(str::to_owned),
        ends_with_nothing: value("w:suff") == Some("nothing"),
    };
    (index < LIST_LEVEL_COUNT).then_some((index, level))
}

impl Lists {
    pub fn read(part: Option<&Element>) -> Self {
        let mut lists = Self::default();
        let Some(part) = part else {
            return lists;
        };
        let mut links: HashMap<&str, u32> = HashMap::new();
        let mut linked: Vec<(u32, &str)> = Vec::new();
        for outline in part.all("w:abstractNum") {
            let Some(id) = outline.number("w:abstractNumId") else {
                continue;
            };
            let levels = outline.all("w:lvl").filter_map(level_of).collect();
            lists.outlines.insert(id, levels);
            let named = |name| outline.child(name)?.attribute("w:val");
            if let Some(name) = named("w:styleLink") {
                links.insert(name, id);
            }
            if let Some(name) = named("w:numStyleLink") {
                linked.push((id, name));
            }
        }
        for (id, name) in linked {
            let levels = links.get(name).and_then(|link| lists.outlines.get(link));
            if let Some(levels) = levels.cloned() {
                lists.outlines.insert(id, levels);
            }
        }
        for list in part.all("w:num") {
            let outline = list.child("w:abstractNumId");
            let outline = outline.and_then(|outline| outline.number("w:val"));
            let Some((id, outline)) = list.number("w:numId").zip(outline) else {
                continue;
            };
            let mut read = List {
                outline,
                ..List::default()
            };
            for change in list.all("w:lvlOverride") {
                let Some(index) = change.number("w:ilvl") else {
                    continue;
                };
                if let Some((_, level)) = change.child("w:lvl").and_then(level_of) {
                    read.starts.insert(index, level.start);
                    read.levels.insert(index, level);
                }
                let start = change.child("w:startOverride");
                if let Some(start) = start.and_then(|start| start.number("w:val")) {
                    read.starts.insert(index, start);
                }
            }
            lists.lists.insert(id, read);
        }
        lists
    }

    pub fn level(&self, id: u32, level: u8) -> Option<&Level> {
        let list = self.lists.get(&id)?;
        let own = list.levels.get(&level);
        own.or_else(|| self.outlines.get(&list.outline)?.get(&level))
    }

    pub fn level_of_style(&self, id: u32, style: &str) -> Option<u8> {
        let levels = self.outlines.get(&self.lists.get(&id)?.outline)?;
        let mut levels = levels.iter();
        let found = levels.find(|(_, level)| level.style.as_deref() == Some(style));
        found.map(|(index, _)| *index)
    }

    pub fn count(&mut self, id: u32, level: u8) -> Option<Counted<'_>> {
        let start = self.level(id, level)?.start;
        let list = self.lists.get(&id)?;
        let restart = list.starts.get(&level).copied();
        let restart = restart.filter(|_| self.begun.insert((id, level)));
        let counters = self.counters.entry(list.outline).or_default();
        let index = usize::from(level);
        let slot = counters.get_mut(index)?;
        let next = slot.map_or(start, |before| before.saturating_add(1));
        let number = restart.unwrap_or(next);
        *slot = Some(number);
        counters
            .iter_mut()
            .skip(index + 1)
            .for_each(|deeper| *deeper = None);
        let counters = *counters;
        let list: &Self = self;
        Some(Counted {
            level: list.level(id, level)?,
            number,
            counters,
            list,
            id,
        })
    }
}

impl Counted<'_> {
    pub fn is_bullet(&self) -> bool {
        self.level.format == "bullet"
    }

    pub fn has_no_label(&self) -> bool {
        self.level.format == "none" || self.level.text.is_empty()
    }

    pub fn label(&self) -> String {
        let mut out = String::new();
        let mut letters = self.level.text.chars();
        while let Some(letter) = letters.next() {
            if letter != '%' {
                out.push(letter);
                continue;
            }
            let digit = letters.next().and_then(|digit| digit.to_digit(10));
            let place = digit.and_then(|digit| digit.checked_sub(1));
            let Some(place) = place.and_then(|place| u8::try_from(place).ok()) else {
                continue;
            };
            let level = self.list.level(self.id, place);
            let start = level.map_or(1, |level| level.start);
            let format = level.map_or("decimal", |level| &level.format);
            let count = self.counters.get(usize::from(place)).copied().flatten();
            out += &written(count.unwrap_or(start), format);
        }
        let out = out.trim().to_owned();
        if out.is_empty() || self.level.ends_with_nothing {
            out
        } else {
            out + " "
        }
    }
}

fn written(number: u32, format: &str) -> String {
    let letters = || {
        let Some(before) = number.checked_sub(1) else {
            return String::new();
        };
        let letter = u8::try_from(before % LETTERS).unwrap_or(0) + b'a';
        let times = (before / LETTERS + 1).min(MOST_REPEATED);
        (0..times).map(|_| char::from(letter)).collect()
    };
    let is_roman = (1..=LARGEST_ROMAN_NUMERAL).contains(&number);
    match format {
        "lowerLetter" => letters(),
        "upperLetter" => letters().to_uppercase(),
        "lowerRoman" if is_roman => roman_numeral(number).to_lowercase(),
        "upperRoman" if is_roman => roman_numeral(number).to_uppercase(),
        "decimalZero" => format!("{number:02}"),
        "none" => String::new(),
        _ => number.to_string(),
    }
}

pub fn is_checked_box(element: &Element) -> Option<bool> {
    let properties = element.child("w:sdtPr")?;
    let checkbox = properties.child("w14:checkbox")?;
    let checked = checkbox.child("w14:checked")?;
    let is_off = matches!(checked.attribute("w14:val"), Some("0" | "false" | "off"));
    Some(!is_off && is_on(checked))
}
