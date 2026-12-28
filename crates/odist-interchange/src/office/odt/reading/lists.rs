use super::looks::{Look, length, points};
use super::styles::Styles;
use crate::office::tree::Element;
use odist_core::LIST_LEVEL_COUNT;
use std::collections::HashMap;

const USUAL_BULLET: &str = "•";
const ROOM_PER_LEVEL: f64 = 18.0;

#[derive(Clone, Copy)]
pub struct Item {
    pub list: u32,
    pub level: u8,
}

pub struct Lists<'a> {
    pub numbering: Element,
    last_id: u32,
    outlines: HashMap<u32, u32>,
    by_id: HashMap<&'a str, u32>,
    last_of_style: HashMap<Option<&'a str>, u32>,
    pub outline: Option<u32>,
}

fn number_format(level: &Element) -> &'static str {
    match level.attribute("style:num-format").map(str::trim) {
        None | Some("") => "none",
        Some("a") => "lowerLetter",
        Some("A") => "upperLetter",
        Some("i") => "lowerRoman",
        Some("I") => "upperRoman",
        Some(_) => "decimal",
    }
}

fn level_of(style: Option<&Element>, index: u8) -> Option<&Element> {
    let mut levels = style?.elements();
    levels.find(|level| level.number("text:level") == Some(index + 1))
}

fn indents_of(level: Option<&Element>, index: u8) -> [f64; 2] {
    let Some(level) = level else {
        return [ROOM_PER_LEVEL * f64::from(index + 1), -ROOM_PER_LEVEL];
    };
    let Some(properties) = level.child("style:list-level-properties") else {
        return [0.0; 2];
    };
    let of = |element: &Element, name| length(element, &[name]).and_then(points);
    if let Some(alignment) = properties.child("style:list-level-label-alignment") {
        return ["fo:margin-left", "fo:text-indent"].map(|name| of(alignment, name).unwrap_or(0.0));
    }
    let before = of(properties, "text:space-before").unwrap_or(0.0);
    let label = of(properties, "text:min-label-width").unwrap_or(0.0);
    [before + label, -label]
}

fn write_level(style: Option<&Element>, index: u8) -> Element {
    let level = level_of(style, index);
    let value = |name, value: String| Element::named(name).with("w:val", value);
    let mut own = Element::named("w:lvl").with("w:ilvl", index.to_string());
    let is_number = level.is_some_and(|level| {
        matches!(
            &*level.name,
            "text:list-level-style-number" | "text:outline-level-style"
        )
    });
    if let Some(level) = level.filter(|_| is_number) {
        let start = level.number::<u32>("text:start-value").unwrap_or(1);
        let format = number_format(level);
        let part = |name| level.attribute(name).unwrap_or_default();
        let shown = level.number::<u8>("text:display-levels").unwrap_or(1);
        let from = (index + 1).saturating_sub(shown.max(1)) + 1;
        let numbers: Vec<String> = (from..=index + 1)
            .map(|level| format!("%{level}"))
            .collect();
        let text = [
            part("style:num-prefix"),
            &numbers.join("."),
            part("style:num-suffix"),
        ];
        own.add(value("w:start", start.to_string()));
        own.add(value("w:numFmt", format.to_owned()));
        own.add(value("w:lvlText", text.concat()));
    } else {
        let bullet = level.and_then(|level| level.attribute("text:bullet-char"));
        let bullet = bullet.filter(|bullet| !bullet.is_empty());
        own.add(value("w:numFmt", "bullet".to_owned()));
        own.add(value(
            "w:lvlText",
            bullet.unwrap_or(USUAL_BULLET).to_owned(),
        ));
    }
    let [start, first] = indents_of(level, index);
    let indents = Element::named("w:ind").with("w:start", format!("{start:.2}pt"));
    let indents = indents.with("w:firstLine", format!("{first:.2}pt"));
    own.holding(Element::named("w:pPr").holding(indents))
}

impl<'a> Lists<'a> {
    pub fn new(styles: &Styles<'a>) -> Self {
        let mut lists = Self {
            numbering: Element::named("w:numbering"),
            last_id: 0,
            outlines: HashMap::new(),
            by_id: HashMap::new(),
            last_of_style: HashMap::new(),
            outline: None,
        };
        let has_numbers = styles.outline.is_some_and(|outline| {
            let mut levels = outline.elements();
            levels.any(|level| number_format(level) != "none")
        });
        if has_numbers {
            lists.outline = Some(lists.add(styles.outline));
        }
        lists
    }

    fn add(&mut self, style: Option<&Element>) -> u32 {
        self.last_id += 1;
        let id = self.last_id;
        let mut outline = Element::named("w:abstractNum").with("w:abstractNumId", id.to_string());
        for index in 0..LIST_LEVEL_COUNT {
            outline.add(write_level(style, index));
        }
        self.numbering.add(outline);
        self.add_use(id, None);
        id
    }

    fn add_use(&mut self, outline: u32, start: Option<(u8, u32)>) {
        let id = self.last_id.to_string();
        let mut list = Element::named("w:num").with("w:numId", id);
        list.add(Element::named("w:abstractNumId").with("w:val", outline.to_string()));
        if let Some((level, start)) = start {
            let change = Element::named("w:lvlOverride").with("w:ilvl", level.to_string());
            let start = Element::named("w:startOverride").with("w:val", start.to_string());
            list.add(change.holding(start));
        }
        self.numbering.add(list);
        self.outlines.insert(self.last_id, outline);
    }

    pub fn started_at(&mut self, item: Item, start: u32) -> Item {
        let outline = self.outlines.get(&item.list).copied().unwrap_or(item.list);
        self.last_id += 1;
        self.add_use(outline, Some((item.level, start)));
        Item {
            list: self.last_id,
            ..item
        }
    }

    pub fn begin(&mut self, list: &'a Element, style: Option<&'a str>, styles: &Styles<'a>) -> u32 {
        let continued = list.attribute("text:continue-list");
        let continued = continued.and_then(|id| self.by_id.get(id)).copied();
        let goes_on = list.attribute("text:continue-numbering") == Some("true");
        let last = self.last_of_style.get(&style).copied();
        let known = continued.or(last.filter(|_| goes_on));
        let written = style.and_then(|style| styles.lists.get(style)).copied();
        let id = known.unwrap_or_else(|| self.add(written));
        if let Some(name) = list.attribute("xml:id") {
            self.by_id.insert(name, id);
        }
        self.last_of_style.insert(style, id);
        id
    }
}

pub fn continued(styles: &Styles, style: Option<&str>, level: u8, look: &mut Look) {
    if look.has("w:ind") {
        return;
    }
    let style = style.and_then(|style| styles.lists.get(style)).copied();
    let [start, _] = indents_of(level_of(style, level), level);
    let indents = Element::named("w:ind").with("w:start", format!("{start:.2}pt"));
    look.add(indents.with("w:firstLine", "0"));
}
