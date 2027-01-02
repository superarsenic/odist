use super::looks::{Look, add_paragraph, add_text, font_size};
use crate::office::tree::Element;
use std::collections::HashMap;

const LONGEST_CHAIN: usize = 50;
const PARAGRAPH: &str = "paragraph";
const TEXT: &str = "text";
const STANDARD: &str = "Standard";

#[derive(Default)]
pub struct Styles<'a> {
    automatic: HashMap<(&'a str, &'a str), &'a Element>,
    named: HashMap<(&'a str, &'a str), &'a Element>,
    order: Vec<&'a Element>,
    defaults: HashMap<&'a str, &'a Element>,
    fonts: HashMap<&'a str, &'a str>,
    pub lists: HashMap<&'a str, &'a Element>,
    pub outline: Option<&'a Element>,
    pub page: Option<&'a Element>,
    pub tabs_count_from_indent: bool,
}

#[derive(Clone, Default)]
pub struct Shape {
    pub style: Option<String>,
    pub paragraph: Look,
    pub text: Look,
    pub size: Option<f64>,
    pub starts_page: bool,
    pub ends_page: bool,
}

pub struct Found<'a> {
    pub own: Vec<&'a Element>,
    pub named: Option<&'a Element>,
}

fn key(style: &Element) -> Option<(&str, &str)> {
    let family = style.attribute("style:family")?;
    Some((family, style.attribute("style:name")?))
}

pub fn shown_name(style: &Element) -> String {
    let name = style.attribute("style:display-name");
    let name = name.or_else(|| style.attribute("style:name"));
    name.unwrap_or_default().replace("_20_", " ")
}

fn word_name(style: &Element) -> String {
    let own = style.attribute("style:name").unwrap_or_default();
    let shown = shown_name(style);
    let name = shown.to_lowercase();
    let known = match (style.attribute("style:family"), name.as_str()) {
        (Some(PARAGRAPH), _) if own == STANDARD => "normal",
        (Some(PARAGRAPH), "text body" | "body text") => "normal",
        (Some(PARAGRAPH), "footnote") => "footnote text",
        (Some(PARAGRAPH), "endnote") => "endnote text",
        (Some(PARAGRAPH), name) => {
            if let Some(level) = name.strip_prefix("contents ")
                && level.parse::<u8>().is_ok()
            {
                return format!("toc {level}");
            }
            return shown;
        }
        (_, "strong emphasis") => "strong",
        (_, "source text") => "html code",
        (_, "internet link" | "visited internet link" | "index link") => "hyperlink",
        _ => return shown,
    };
    known.to_owned()
}

fn id_of(family: &str, name: &str) -> String {
    format!("{family} {name}")
}

impl<'a> Styles<'a> {
    pub fn read(content: &'a Element, styles: Option<&'a Element>) -> Self {
        let mut all = Self::default();
        let parts = || [Some(content), styles].into_iter().flatten();
        let fonts = parts().filter_map(|part| part.child("office:font-face-decls"));
        for face in fonts.flat_map(|fonts| fonts.all("style:font-face")) {
            let family = face.attribute("svg:font-family");
            if let Some((name, family)) = face.attribute("style:name").zip(family) {
                all.fonts.insert(name, family);
            }
        }
        for part in parts() {
            for style in part
                .child("office:styles")
                .into_iter()
                .flat_map(Element::elements)
            {
                match &*style.name {
                    "style:style" => {
                        if let Some(key) = key(style)
                            && all.named.insert(key, style).is_none()
                        {
                            all.order.push(style);
                        }
                    }
                    "style:default-style" => {
                        if let Some(family) = style.attribute("style:family") {
                            all.defaults.insert(family, style);
                        }
                    }
                    "text:list-style" => all.add_list(style),
                    "text:outline-style" => all.outline = Some(style),
                    _ => {}
                }
            }
        }
        let own = content.child("office:automatic-styles");
        for style in own.into_iter().flat_map(Element::elements) {
            if &*style.name == "text:list-style" {
                all.add_list(style);
            } else if let Some(key) = key(style) {
                all.automatic.insert(key, style);
            }
        }
        all.page = styles.and_then(page_of);
        all
    }

    fn add_list(&mut self, style: &'a Element) {
        if let Some(name) = style.attribute("style:name") {
            self.lists.insert(name, style);
        }
    }

    pub fn find(&self, family: &'a str, name: Option<&'a str>) -> Found<'a> {
        let mut own = Vec::new();
        let mut next = name;
        while let Some(style) = next.and_then(|name| self.automatic.get(&(family, name))) {
            if own.len() >= LONGEST_CHAIN {
                break;
            }
            own.push(*style);
            next = style.attribute("style:parent-style-name");
        }
        own.reverse();
        let named = next
            .and_then(|name| self.named.get(&(family, name)))
            .copied();
        Found { own, named }
    }

    pub fn property(
        &self,
        family: &'a str,
        name: Option<&'a str>,
        properties: &str,
    ) -> Option<&'a Element> {
        let found = self.find(family, name);
        let mut all = found.own.iter().rev().copied().chain(found.named);
        all.find_map(|style| style.child(properties))
    }

    fn size_of(&self, style: Option<&'a Element>) -> Option<f64> {
        let next = |style: &&'a Element| {
            let family = style.attribute("style:family")?;
            let base = style.attribute("style:parent-style-name")?;
            self.named.get(&(family, base)).copied()
        };
        let chain: Vec<&Element> = std::iter::successors(style, next)
            .take(LONGEST_CHAIN)
            .collect();
        let default = self.defaults.get(PARAGRAPH).copied();
        let all = chain.into_iter().chain(default);
        let all: Vec<&Element> = all.collect();
        let mut size = None;
        for style in all.into_iter().rev() {
            let own = style.child("style:text-properties");
            size = own.and_then(|own| font_size(own, size)).or(size);
        }
        size
    }

    fn add_text(&self, look: &mut Look, style: &Element, above: Option<f64>) {
        if let Some(properties) = style.child("style:text-properties") {
            add_text(look, properties, above, |name| {
                self.fonts.get(name).map(|family| (*family).to_owned())
            });
        }
    }

    pub fn paragraph(&self, name: Option<&'a str>) -> Shape {
        let found = self.find(PARAGRAPH, name);
        let mut shape = Shape {
            style: found
                .named
                .and_then(key)
                .map(|(_, name)| id_of(PARAGRAPH, name)),
            size: self.size_of(found.named),
            ..Shape::default()
        };
        for style in found.own.iter().copied().chain(found.named) {
            let page = style.attribute("style:master-page-name");
            shape.starts_page |= page.is_some_and(|page| !page.is_empty());
            let properties = style.child("style:paragraph-properties");
            let after = properties.and_then(|own| own.attribute("fo:break-after"));
            shape.ends_page |= after == Some("page");
        }
        for style in found.own {
            if let Some(properties) = style.child("style:paragraph-properties") {
                add_paragraph(
                    &mut shape.paragraph,
                    properties,
                    self.tabs_count_from_indent,
                );
            }
            self.add_text(&mut shape.text, style, shape.size);
            let own = style.child("style:text-properties");
            shape.size = own
                .and_then(|own| font_size(own, shape.size))
                .or(shape.size);
        }
        shape
    }

    pub fn outline_level(&self, name: Option<&'a str>) -> Option<u8> {
        let named = self.find(PARAGRAPH, name).named;
        let next = |style: &&'a Element| {
            let base = style.attribute("style:parent-style-name")?;
            self.named.get(&(PARAGRAPH, base)).copied()
        };
        let mut chain = std::iter::successors(named, next).take(LONGEST_CHAIN);
        chain.find_map(|style| {
            let level = style.number("style:default-outline-level");
            level.or_else(|| {
                let name = shown_name(style).to_lowercase();
                match name.as_str() {
                    "title" | "subtitle" => Some(0),
                    name => name.strip_prefix("heading ")?.parse().ok(),
                }
            })
        })
    }

    pub fn span(&self, name: &'a str, above: Option<f64>) -> Look {
        let found = self.find(TEXT, Some(name));
        let mut look = Look::default();
        if let Some((_, name)) = found.named.and_then(key) {
            look.value("w:rStyle", id_of(TEXT, name));
        }
        for style in found.own {
            self.add_text(&mut look, style, above);
        }
        look
    }

    pub fn write(&self) -> Element {
        let mut all = Element::named("w:styles");
        if let Some(style) = self.defaults.get(PARAGRAPH) {
            let mut text = Look::default();
            self.add_text(&mut text, style, None);
            let mut paragraph = Look::default();
            if let Some(properties) = style.child("style:paragraph-properties") {
                add_paragraph(&mut paragraph, properties, self.tabs_count_from_indent);
            }
            let text = Element::named("w:rPrDefault").holding(text.into_element("w:rPr"));
            let paragraph = Element::named("w:pPrDefault").holding(paragraph.into_element("w:pPr"));
            let defaults = Element::named("w:docDefaults");
            all.add(defaults.holding(text).holding(paragraph));
        }
        for style in &self.order {
            let Some((family, name)) = key(style) else {
                continue;
            };
            let kind = match family {
                PARAGRAPH => "paragraph",
                TEXT => "character",
                _ => continue,
            };
            let mut own = Element::named("w:style")
                .with("w:type", kind)
                .with("w:styleId", id_of(family, name));
            if family == PARAGRAPH && name == STANDARD {
                own = own.with("w:default", "1");
            }
            own.add(Element::named("w:name").with("w:val", word_name(style)));
            let base = style.attribute("style:parent-style-name");
            if let Some(base) = base {
                own.add(Element::named("w:basedOn").with("w:val", id_of(family, base)));
            }
            let base = base
                .and_then(|base| self.named.get(&(family, base)))
                .copied();
            let above = self.size_of(base);
            if family == PARAGRAPH {
                let mut paragraph = Look::default();
                if let Some(properties) = style.child("style:paragraph-properties") {
                    add_paragraph(&mut paragraph, properties, self.tabs_count_from_indent);
                }
                let level = style.number::<u8>("style:default-outline-level");
                if let Some(level) = level.and_then(|level| level.checked_sub(1)) {
                    paragraph.value("w:outlineLvl", level.to_string());
                }
                own.add(paragraph.into_element("w:pPr"));
            }
            let mut text = Look::default();
            self.add_text(&mut text, style, above);
            own.add(text.into_element("w:rPr"));
            all.add(own);
        }
        all
    }
}

fn page_of(styles: &Element) -> Option<&Element> {
    let pages = styles.child("office:master-styles")?;
    let all: Vec<&Element> = pages.all("style:master-page").collect();
    let is_usual = |page: &&Element| page.attribute("style:name") == Some(STANDARD);
    let page = all
        .iter()
        .copied()
        .find(is_usual)
        .or(all.first().copied())?;
    let name = page.attribute("style:page-layout-name")?;
    let mut layouts = styles
        .child("office:automatic-styles")?
        .all("style:page-layout");
    let layout = layouts.find(|layout| layout.attribute("style:name") == Some(name))?;
    layout.child("style:page-layout-properties")
}
