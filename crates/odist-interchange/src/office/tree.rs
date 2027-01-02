use crate::ImportError;
use crate::budget::Budget;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::reader::NsReader;
use std::collections::HashSet;
use std::sync::Arc;

pub const MAX_PART_BYTES: usize = 200_000_000;
const MOST_ELEMENTS: usize = 6_000_000;
const DEEPEST_ELEMENT: usize = 200;

#[derive(Clone, Debug, Default)]
pub struct Element {
    pub name: Arc<str>,
    attributes: Vec<(Arc<str>, Box<str>)>,
    pub children: Vec<Child>,
}

#[derive(Clone, Debug)]
pub enum Child {
    Element(Element),
    Text(String),
}

const OPEN_DOCUMENT: [(&str, &str); 9] = [
    ("config", "config:"),
    ("office", "office:"),
    ("style", "style:"),
    ("text", "text:"),
    ("table", "table:"),
    ("drawing", "draw:"),
    ("xsl-fo-compatible", "fo:"),
    ("svg-compatible", "svg:"),
    ("meta", "meta:"),
];

#[derive(Default)]
struct Names(HashSet<Arc<str>>);

impl Names {
    fn shared(&mut self, name: &str) -> Arc<str> {
        if let Some(known) = self.0.get(name) {
            return known.clone();
        }
        let name: Arc<str> = name.into();
        self.0.insert(name.clone());
        name
    }
}

fn prefix_of(namespace: &[u8]) -> &'static str {
    let Ok(namespace) = std::str::from_utf8(namespace) else {
        return "";
    };
    if let Some(name) = namespace.strip_prefix("urn:oasis:names:tc:opendocument:xmlns:") {
        return OPEN_DOCUMENT
            .iter()
            .find_map(|(known, prefix)| (name.strip_suffix(":1.0")? == *known).then_some(*prefix))
            .unwrap_or_default();
    }
    let end = namespace.rsplit('/').next().unwrap_or_default();
    let is_office = namespace.starts_with("http://schemas.openxmlformats.org/")
        || namespace.starts_with("http://purl.oclc.org/ooxml/");
    match namespace {
        "http://schemas.microsoft.com/office/word/2010/wordml" => "w14:",
        "http://schemas.microsoft.com/office/word/2012/wordml" => "w15:",
        "http://schemas.openxmlformats.org/markup-compatibility/2006" => "mc:",
        "http://purl.org/dc/elements/1.1/" => "dc:",
        "http://www.w3.org/1999/xlink" => "xlink:",
        "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" => "loext:",
        "urn:schemas-microsoft-com:vml" => "v:",
        "http://www.w3.org/XML/1998/namespace" => "xml:",
        _ if is_office && namespace.contains("/wordprocessingml/") => "w:",
        _ if is_office && namespace.contains("/officeDocument/") => match end {
            "relationships" => "r:",
            "math" => "m:",
            "custom-properties" | "customProperties" => "cust:",
            "docPropsVTypes" => "vt:",
            _ => "",
        },
        _ if is_office && namespace.contains("/drawingml/") => match end {
            "main" => "a:",
            "wordprocessingDrawing" => "wp:",
            "picture" => "pic:",
            _ => "",
        },
        _ if is_office && namespace.contains("/package/") && end == "relationships" => "rel:",
        _ => "",
    }
}

impl Element {
    pub fn read(bytes: &[u8], budget: &Budget) -> Result<Self, ImportError> {
        let damaged = || ImportError::DamagedPart("a part of the file");
        let text = decoded(bytes).ok_or_else(damaged)?;
        let mut reader = NsReader::from_str(&text);
        reader.config_mut().expand_empty_elements = true;
        let mut names = Names::default();
        let mut open = vec![Self::default()];
        let mut count = 0;
        loop {
            budget.step()?;
            match reader.read_event().map_err(|_| damaged())? {
                Event::Start(start) => {
                    count += 1;
                    if count > MOST_ELEMENTS {
                        return Err(ImportError::TooLarge);
                    }
                    if open.len() > DEEPEST_ELEMENT {
                        return Err(ImportError::TooComplex);
                    }
                    let element = Self::started(&reader, &start, &mut names);
                    open.push(element.ok_or_else(damaged)?);
                }
                Event::End(_) => {
                    let done = open.pop().ok_or_else(damaged)?;
                    let around = open.last_mut().ok_or_else(damaged)?;
                    around.children.push(Child::Element(done));
                }
                Event::Text(text) => {
                    let text = text.decode().map_err(|_| damaged())?;
                    add_text(&mut open, &text);
                }
                Event::CData(text) => {
                    let text = text.decode().map_err(|_| damaged())?;
                    add_text(&mut open, &text);
                }
                Event::GeneralRef(reference) => {
                    let letter = reference.resolve_char_ref().map_err(|_| damaged())?;
                    let name = reference.decode().map_err(|_| damaged())?;
                    if let Some(letter) = letter {
                        add_text(&mut open, letter.encode_utf8(&mut [0; 4]));
                    } else if let Some(text) = quick_xml::escape::resolve_xml_entity(&name) {
                        add_text(&mut open, text);
                    }
                }
                Event::DocType(_) => return Err(damaged()),
                Event::Eof => break,
                _ => {}
            }
        }
        let root = open.pop().filter(|_| open.is_empty());
        let children = root.ok_or_else(damaged)?.children;
        let mut children = children.into_iter().filter_map(|child| match child {
            Child::Element(element) => Some(element),
            Child::Text(_) => None,
        });
        children.next().ok_or_else(damaged)
    }

    fn started(reader: &NsReader<&[u8]>, start: &BytesStart, names: &mut Names) -> Option<Self> {
        let name = |resolved: ResolveResult, local: &[u8]| {
            let prefix = match resolved {
                ResolveResult::Bound(Namespace(namespace)) => prefix_of(namespace),
                _ => "",
            };
            Some(format!("{prefix}{}", std::str::from_utf8(local).ok()?))
        };
        let resolver = reader.resolver();
        let (space, local) = resolver.resolve_element(start.name());
        let mut attributes = Vec::new();
        for attribute in start.attributes() {
            let attribute = attribute.ok()?;
            let (space, local) = resolver.resolve_attribute(attribute.key);
            let value = attribute.normalized_value(XmlVersion::Implicit1_0).ok()?;
            let name = names.shared(&name(space, local.as_ref())?);
            attributes.push((name, value.into()));
        }
        Some(Self {
            name: names.shared(&name(space, local.as_ref())?),
            attributes,
            children: Vec::new(),
        })
    }

    pub fn named(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn of_text(name: &str, text: impl Into<String>) -> Self {
        Self {
            children: vec![Child::Text(text.into())],
            ..Self::named(name)
        }
    }

    pub fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        let value = value.into().into_boxed_str();
        self.attributes.push((name.into(), value));
        self
    }

    pub fn holding(mut self, child: Self) -> Self {
        self.add(child);
        self
    }

    pub fn add(&mut self, child: Self) {
        self.children.push(Child::Element(child));
    }

    pub fn take_attributes(&mut self, other: Self) {
        for (name, value) in other.attributes {
            match self.attributes.iter_mut().find(|(known, _)| *known == name) {
                Some((_, known)) => *known = value,
                None => self.attributes.push((name, value)),
            }
        }
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        let mut attributes = self.attributes.iter();
        let found = attributes.find(|(known, _)| &**known == name)?;
        Some(&found.1)
    }

    pub fn number<T: std::str::FromStr>(&self, name: &str) -> Option<T> {
        self.attribute(name)?.trim().parse().ok()
    }

    pub fn elements(&self) -> impl DoubleEndedIterator<Item = &Self> {
        self.children.iter().filter_map(|child| match child {
            Child::Element(element) => Some(element),
            Child::Text(_) => None,
        })
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl DoubleEndedIterator<Item = &'a Self> {
        self.elements().filter(move |child| &*child.name == name)
    }

    pub fn child(&self, name: &str) -> Option<&Self> {
        self.elements().find(|child| &*child.name == name)
    }

    pub fn within(&self, path: &[&str]) -> Option<&Self> {
        path.iter()
            .try_fold(self, |around, name| around.child(name))
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        self.add_text_to(&mut out);
        out
    }

    fn add_text_to(&self, out: &mut String) {
        for child in &self.children {
            match child {
                Child::Text(text) => out.push_str(text),
                Child::Element(element) => element.add_text_to(out),
            }
        }
    }

    pub fn first_within(&self, wanted: &dyn Fn(&Self) -> bool) -> Option<&Self> {
        self.elements().find_map(|child| {
            if wanted(child) {
                Some(child)
            } else {
                child.first_within(wanted)
            }
        })
    }
}

fn add_text(open: &mut [Element], text: &str) {
    let Some(around) = open.last_mut().filter(|_| !text.is_empty()) else {
        return;
    };
    if let Some(Child::Text(before)) = around.children.last_mut() {
        before.push_str(text);
    } else {
        around.children.push(Child::Text(text.to_owned()));
    }
}

fn decoded(bytes: &[u8]) -> Option<String> {
    let units = |read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes
            .get(2..)?
            .as_chunks()
            .0
            .iter()
            .map(|pair| read(*pair))
            .collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xFF, 0xFE, ..] => units(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => units(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::Element;
    use crate::ImportError;
    use crate::budget::Budget;

    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

    fn read(xml: &str) -> Result<Element, ImportError> {
        Element::read(xml.as_bytes(), &Budget::usual())
    }

    #[test]
    fn names_follow_the_namespace_and_not_the_prefix() {
        let strict = "http://purl.oclc.org/ooxml/wordprocessingml/main";
        for space in [W, strict] {
            let xml =
                format!("<x:p xmlns:x='{space}' x:a='1 &amp; 2'><x:t>a&#65;&lt;b</x:t></x:p>");
            let read = read(&xml).unwrap();
            assert_eq!(&*read.name, "w:p");
            assert_eq!(read.attribute("w:a"), Some("1 & 2"));
            assert_eq!(read.child("w:t").unwrap().text(), "aA<b");
        }
    }

    #[test]
    fn both_byte_orders_can_be_read() {
        let xml = "<a>é</a>";
        let units: Vec<u16> = xml.encode_utf16().collect();
        let little = units.iter().flat_map(|unit| unit.to_le_bytes());
        let little: Vec<u8> = [0xFF, 0xFE].into_iter().chain(little).collect();
        let big = units.iter().flat_map(|unit| unit.to_be_bytes());
        let big: Vec<u8> = [0xFE, 0xFF].into_iter().chain(big).collect();
        let utf8 = [b"\xEF\xBB\xBF", xml.as_bytes()].concat();
        for bytes in [little, big, utf8] {
            let read = Element::read(&bytes, &Budget::usual()).unwrap();
            assert_eq!(read.text(), "é");
        }
    }

    #[test]
    fn damaged_deep_and_expanding_files_are_refused() {
        let entities = "<!DOCTYPE a [<!ENTITY b 'cc'>]><a>&b;</a>";
        for xml in ["", "<a>", "<a></b>", "<a b='1' b='2'/>", "text", entities] {
            assert!(read(xml).is_err(), "{xml}");
        }
        let deep = format!("{}{}", "<a>".repeat(300), "</a>".repeat(300));
        assert_eq!(read(&deep).unwrap_err(), ImportError::TooComplex);
    }
}
