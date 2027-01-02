use crate::office::tree::Element;
use crate::office::word::reading::format::{COUNT_FROM_INDENT, REPLACE_OTHERS};
use std::collections::BTreeMap;
use std::sync::Arc;

const LINE_UNITS: f64 = 2.4;
const EIGHTHS: f64 = 8.0;
const POINTS_OF_TWENTIETH: f64 = 20.0;
const USUAL_SIZE: f64 = 12.0;
const LEAST_BOLD: u32 = 600;

#[derive(Clone, Debug, Default)]
pub struct Look(BTreeMap<Arc<str>, Element>);

impl Look {
    pub fn add(&mut self, own: Element) {
        match self.0.get_mut(&own.name) {
            Some(known) => known.take_attributes(own),
            None => {
                self.0.insert(own.name.clone(), own);
            }
        }
    }

    pub fn value(&mut self, name: &str, value: impl Into<String>) {
        self.add(Element::named(name).with("w:val", value));
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn beneath(&self, above: &Self) -> Self {
        let mut both = self.clone();
        for own in above.0.values() {
            both.add(own.clone());
        }
        both
    }

    pub fn into_element(self, name: &str) -> Element {
        let mut all = Element::named(name);
        for own in self.0.into_values() {
            all.add(own);
        }
        all
    }
}

fn is_length(text: &str) -> bool {
    text.starts_with(|letter: char| letter.is_ascii_digit() || matches!(letter, '-' | '.'))
        && !text.ends_with('%')
}

pub fn length<'a>(properties: &'a Element, names: &[&str]) -> Option<&'a str> {
    let found = names.iter().find_map(|name| properties.attribute(name));
    found.map(str::trim).filter(|text| is_length(text))
}

pub fn points(text: &str) -> Option<f64> {
    let twentieths = crate::office::word::reading::format::twentieths(text)?;
    Some(f64::from(twentieths) / POINTS_OF_TWENTIETH)
}

fn percent(text: &str) -> Option<f64> {
    let number = text.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?;
    number.is_finite().then_some(number)
}

pub fn hex(color: &str) -> &str {
    color.trim().strip_prefix('#').unwrap_or("auto")
}

pub fn font_size(properties: &Element, above: Option<f64>) -> Option<f64> {
    let size = properties.attribute("fo:font-size")?;
    match percent(size) {
        Some(percent) => Some(above.unwrap_or(USUAL_SIZE) * percent / 100.0),
        None => points(size),
    }
}

pub fn add_text(
    look: &mut Look,
    properties: &Element,
    above: Option<f64>,
    font_named: impl Fn(&str) -> Option<String>,
) {
    let on = |is_on: bool| if is_on { "1" } else { "0" };
    let value = |name| properties.attribute(name).map(str::trim);
    if let Some(weight) = value("fo:font-weight") {
        let number = weight.parse::<u32>();
        let is_bold = weight == "bold" || number.is_ok_and(|number| number >= LEAST_BOLD);
        look.value("w:b", on(is_bold));
    }
    if let Some(slant) = value("fo:font-style") {
        look.value("w:i", on(slant != "normal"));
    }
    if let Some(letters) = value("fo:text-transform") {
        look.value("w:caps", on(letters == "uppercase"));
    }
    if let Some(letters) = value("fo:font-variant") {
        look.value("w:smallCaps", on(letters == "small-caps"));
    }
    let line = value("style:text-line-through-style").or(value("style:text-line-through-type"));
    if let Some(line) = line {
        look.value("w:strike", on(line != "none"));
    }
    let line = value("style:text-underline-style").or(value("style:text-underline-type"));
    if let Some(line) = line {
        look.value("w:u", if line == "none" { "none" } else { "single" });
    }
    if let Some(position) = value("style:text-position") {
        let place = position.split_whitespace().next().unwrap_or_default();
        let moved = percent(place).unwrap_or(0.0);
        look.value(
            "w:vertAlign",
            if place == "super" || moved > 0.0 {
                "superscript"
            } else if place == "sub" || moved < 0.0 {
                "subscript"
            } else {
                "baseline"
            },
        );
    }
    if let Some(color) = value("fo:color") {
        look.value("w:color", hex(color));
    }
    if value("style:use-window-font-color") == Some("true") {
        look.value("w:color", "auto");
    }
    if let Some(color) = value("fo:background-color") {
        look.add(Element::named("w:shd").with("w:fill", hex(color)));
    }
    let family = value("fo:font-family").map(str::to_owned);
    let family = family.or_else(|| font_named(value("style:font-name")?));
    if let Some(family) = family {
        let first = family.split(',').next().unwrap_or_default();
        let name = first.trim().trim_matches(['\'', '"']);
        look.add(Element::named("w:rFonts").with("w:ascii", name));
    }
    if let Some(size) = font_size(properties, above) {
        look.value("w:sz", format!("{:.0}", size * 2.0));
    }
    if let Some(language) = value("fo:language").filter(|language| *language != "none") {
        let country = value("fo:country").filter(|country| *country != "none");
        look.value(
            "w:lang",
            match country {
                Some(country) => format!("{language}-{country}"),
                None => language.to_owned(),
            },
        );
    }
    if let Some(shown) = value("text:display") {
        look.value("w:vanish", on(shown == "none"));
    }
}

fn tabs_of(stops: &Element, count_from_indent: bool) -> Element {
    let mut tabs = Element::named("w:tabs").with(REPLACE_OTHERS, "1");
    if count_from_indent {
        tabs = tabs.with(COUNT_FROM_INDENT, "1");
    }
    for stop in stops.all("style:tab-stop") {
        let kind = match stop.attribute("style:type") {
            Some("center") => "center",
            Some("right") => "right",
            Some("char") => "decimal",
            _ => "left",
        };
        if let Some(place) = length(stop, &["style:position"]) {
            let tab = Element::named("w:tab").with("w:val", kind);
            tabs.add(tab.with("w:pos", place));
        }
    }
    tabs
}

pub fn add_paragraph(look: &mut Look, properties: &Element, tabs_count_from_indent: bool) {
    if let Some(stops) = properties.child("style:tab-stops") {
        look.replace(tabs_of(stops, tabs_count_from_indent));
    }
    let value = |name| properties.attribute(name).map(str::trim);
    if let Some(alignment) = value("fo:text-align") {
        look.value(
            "w:jc",
            match alignment {
                "center" => "center",
                "end" | "right" => "end",
                "justify" => "both",
                _ => "start",
            },
        );
    }
    for (element, name, names) in [
        ("w:spacing", "w:before", ["fo:margin-top", "fo:margin"]),
        ("w:spacing", "w:after", ["fo:margin-bottom", "fo:margin"]),
        ("w:ind", "w:start", ["fo:margin-left", "fo:margin"]),
        ("w:ind", "w:end", ["fo:margin-right", "fo:margin"]),
        ("w:ind", "w:firstLine", ["fo:text-indent", "fo:text-indent"]),
    ] {
        if let Some(length) = length(properties, &names) {
            look.add(Element::named(element).with(name, length));
        }
    }
    let line = value("fo:line-height").and_then(|height| match percent(height) {
        Some(percent) => Some((format!("{:.0}", percent * LINE_UNITS), "auto")),
        None if height == "normal" => Some(("240".to_owned(), "auto")),
        None => is_length(height).then(|| (height.to_owned(), "exact")),
    });
    let named = |name, rule| Some((length(properties, &[name])?.to_owned(), rule));
    let line = line
        .or_else(|| named("style:line-height-at-least", "atLeast"))
        .or_else(|| named("style:line-spacing", "leading"));
    if let Some((line, rule)) = line {
        let spacing = Element::named("w:spacing").with("w:line", line);
        look.add(spacing.with("w:lineRule", rule));
    }
    let on = |is_on: bool| if is_on { "1" } else { "0" };
    if let Some(keeps) = value("fo:keep-with-next") {
        look.value("w:keepNext", on(keeps == "always"));
    }
    if let Some(breaks) = value("fo:break-before") {
        look.value("w:pageBreakBefore", on(breaks == "page"));
    }
    if let Some(joins) = value("style:contextual-spacing") {
        look.value("w:contextualSpacing", on(joins == "true"));
    }
    if let Some(direction) = value("style:writing-mode").filter(|mode| *mode != "page") {
        look.value("w:bidi", on(direction.starts_with("rl")));
    }
    let borders = ["fo:border", "fo:border-top", "fo:border-bottom"];
    let borders: Vec<&str> = borders.into_iter().filter_map(value).collect();
    if !borders.is_empty() {
        let is_drawn = borders.iter().any(|line| *line != "none");
        let line =
            Element::named("w:bottom").with("w:val", if is_drawn { "single" } else { "nil" });
        look.replace(Element::named("w:pBdr").holding(line));
    }
}

impl Look {
    pub fn replace(&mut self, own: Element) {
        self.0.insert(own.name.clone(), own);
    }
}

pub fn border(name: &str, line: &str) -> Element {
    let own = Element::named(name);
    let mut width = None;
    let mut style = "single";
    let mut color = None;
    for part in line.split_whitespace() {
        if part.starts_with('#') {
            color = Some(hex(part));
        } else if is_length(part) {
            width = points(part);
        } else {
            style = match part {
                "none" | "hidden" => return own.with("w:val", "nil"),
                "double" | "double-thin" => "double",
                "dotted" => "dotted",
                part if part.contains("dash") => "dashed",
                _ => "single",
            };
        }
    }
    own.with("w:val", style)
        .with("w:sz", (width.unwrap_or(0.5) * EIGHTHS).to_string())
        .with("w:color", color.unwrap_or("auto"))
}
