use super::look::{ParagraphFormat, TextFormat};
use super::{BOX_LABEL, HYPERLINK, NOTE_MARK, W};
use crate::office::xml::Xml;
use crate::print_colors::TEXT_COLORS;
use odist_core::style::{BoxStyleRef, CharacterLook, ParagraphLook, Styles};
use odist_core::{CharacterStyleRef, ColorChoice, NamedColor, StyleRef, StyleSheet};
use std::collections::{HashMap, HashSet};
use std::fmt::Display;

const LINK_COLOR: ColorChoice = ColorChoice::Named(NamedColor::Blue);

pub struct StyleNames {
    paragraphs: HashMap<StyleRef, String>,
    characters: HashMap<CharacterStyleRef, String>,
    boxes: HashMap<BoxStyleRef, String>,
    shown: HashMap<String, String>,
}

struct Taken {
    shown: HashSet<String>,
    ids: usize,
}

impl Taken {
    fn free(&mut self, wanted: &str) -> String {
        let wanted = wanted.replace([',', ';'], " ");
        let mut name = wanted.clone();
        let mut number = 2;
        while !self.shown.insert(name.to_lowercase()) {
            name = format!("{wanted} {number}");
            number += 1;
        }
        name
    }

    fn id(&mut self) -> String {
        self.ids += 1;
        format!("Odist{}", self.ids)
    }
}

fn known_paragraph(style: StyleRef) -> Option<(String, String)> {
    let same = |name: &str| (name.replace(' ', ""), name.to_owned());
    Some(match style {
        StyleRef::Body => same("Normal"),
        StyleRef::Heading(level) => (format!("Heading{level}"), format!("heading {level}")),
        StyleRef::Title => same("Title"),
        StyleRef::Subtitle => same("Subtitle"),
        StyleRef::Caption => ("Caption".into(), "caption".into()),
        StyleRef::Quote => same("Quote"),
        StyleRef::Footnote => ("FootnoteText".into(), "footnote text".into()),
        StyleRef::Contents(level) => (format!("TOC{level}"), format!("toc {level}")),
        StyleRef::Custom(_) => return None,
    })
}

fn known_character(style: CharacterStyleRef) -> Option<(String, String)> {
    Some(match style {
        CharacterStyleRef::Emphasis => ("Emphasis".into(), "Emphasis".into()),
        CharacterStyleRef::Strong => ("Strong".into(), "Strong".into()),
        CharacterStyleRef::Code => ("HTMLCode".into(), "HTML Code".into()),
        CharacterStyleRef::Custom(_) => return None,
    })
}

impl StyleNames {
    pub fn of(styles: &Styles) -> Self {
        let mut taken = Taken {
            shown: HashSet::new(),
            ids: 0,
        };
        for name in ["default paragraph font", "normal table", "no list"] {
            taken.shown.insert(name.to_owned());
        }
        for name in ["hyperlink", "footnote reference", "box label"] {
            taken.shown.insert(name.to_owned());
        }
        let mut names = Self {
            paragraphs: HashMap::new(),
            characters: HashMap::new(),
            boxes: HashMap::new(),
            shown: HashMap::new(),
        };
        let paragraphs: Vec<_> = styles.paragraphs.keys().collect();
        let characters: Vec<_> = styles.characters.keys().collect();
        for style in &paragraphs {
            if let Some((id, name)) = known_paragraph(*style) {
                taken.shown.insert(name.to_lowercase());
                names.shown.insert(id.clone(), name);
                names.paragraphs.insert(*style, id);
            }
        }
        for style in &characters {
            if let Some((id, name)) = known_character(*style) {
                taken.shown.insert(name.to_lowercase());
                names.shown.insert(id.clone(), name);
                names.characters.insert(*style, id);
            }
        }
        for style in paragraphs {
            if let Some(name) = styles.paragraphs.name(style)
                && !names.paragraphs.contains_key(&style)
            {
                let id = taken.id();
                names.shown.insert(id.clone(), taken.free(&name));
                names.paragraphs.insert(style, id);
            }
        }
        for style in characters {
            if let Some(name) = styles.characters.name(style)
                && !names.characters.contains_key(&style)
            {
                let id = taken.id();
                names.shown.insert(id.clone(), taken.free(&name));
                names.characters.insert(style, id);
            }
        }
        for style in styles.boxes.keys() {
            if let Some(name) = styles.boxes.name(style) {
                let id = taken.id();
                let name = taken.free(&format!("Box {name}"));
                names.shown.insert(id.clone(), name);
                names.boxes.insert(style, id);
            }
        }
        names
    }

    pub fn paragraph(&self, style: StyleRef) -> Option<&str> {
        let shown = self.paragraphs.get(&style).map(String::as_str);
        shown.filter(|_| style != StyleRef::Body)
    }

    pub fn character(&self, style: CharacterStyleRef) -> Option<&str> {
        self.characters.get(&style).map(String::as_str)
    }

    pub fn boxed(&self, style: BoxStyleRef) -> Option<&str> {
        self.boxes.get(&style).map(String::as_str)
    }

    pub fn shown_name(&self, id: &str) -> &str {
        self.shown.get(id).map_or("", String::as_str)
    }

    pub fn xml(&self, sheet: &StyleSheet, language: Option<&str>) -> Xml {
        let styles = sheet.styles();
        let resolved = sheet.resolved();
        let body = resolved.paragraph(StyleRef::Body);
        Xml::document("w:styles", &[("xmlns:w", &W)], |xml| {
            write_defaults(xml, body, language);
            for style in styles.paragraphs.keys() {
                let Some(id) = self.paragraphs.get(&style) else {
                    continue;
                };
                let base = match style {
                    StyleRef::Body => None,
                    _ => Some(styles.paragraphs.based_on(style).unwrap_or_default()),
                };
                self.write_paragraph_style(xml, sheet, (style, id), base);
            }
            self.write_fixed(xml);
            for style in styles.characters.keys() {
                if let Some((id, look)) = self.characters.get(&style).zip(resolved.character(style))
                {
                    let base = styles.characters.based_on(style);
                    let beneath = base.and_then(|base| resolved.character(base)).cloned();
                    let beneath = beneath.unwrap_or_default();
                    self.write_character_style(xml, (style, id), look, base, &beneath);
                }
            }
            let mut boxes: Vec<_> = self.boxes.values().collect();
            boxes.sort_by_key(|id| (id.len(), *id));
            for id in boxes {
                let attributes: [(&str, &dyn Display); 3] = [
                    ("w:type", &"table"),
                    ("w:customStyle", &1),
                    ("w:styleId", id),
                ];
                xml.within("w:style", &attributes, |xml| {
                    xml.leaf("w:name", &[("w:val", &self.shown_name(id))]);
                    xml.leaf("w:basedOn", &[("w:val", &"TableNormal")]);
                });
            }
        })
    }

    fn write_paragraph_style(
        &self,
        xml: &mut Xml,
        sheet: &StyleSheet,
        (style, id): (StyleRef, &str),
        base: Option<StyleRef>,
    ) {
        let resolved = sheet.resolved();
        let look = resolved.paragraph(style);
        let beneath = base.map(|base| resolved.paragraph(base));
        let mut attributes: Vec<(&str, &dyn Display)> = vec![("w:type", &"paragraph")];
        match style {
            StyleRef::Body => attributes.push(("w:default", &1)),
            StyleRef::Custom(_) => attributes.push(("w:customStyle", &1)),
            _ => {}
        }
        attributes.push(("w:styleId", &id));
        xml.within("w:style", &attributes, |xml| {
            xml.leaf("w:name", &[("w:val", &self.shown_name(id))]);
            if let Some(base) = base.and_then(|base| self.paragraphs.get(&base)) {
                xml.leaf("w:basedOn", &[("w:val", base)]);
            }
            if resolved.is_followed_by_body(style)
                && let Some(next) = self.paragraphs.get(&StyleRef::Body)
            {
                xml.leaf("w:next", &[("w:val", next)]);
            }
            xml.leaf("w:qFormat", &[]);
            let format = ParagraphFormat {
                outline_level: style.heading_level().checked_sub(1),
                ..ParagraphFormat::between(look, beneath)
            };
            format.write(xml, |_| {}, |_| {});
            let text = TextFormat::of_paragraph(look, beneath);
            xml.within_if_any("w:rPr", |xml| text.write(xml));
        });
    }

    fn write_character_style(
        &self,
        xml: &mut Xml,
        (style, id): (CharacterStyleRef, &str),
        look: &CharacterLook,
        base: Option<CharacterStyleRef>,
        beneath: &CharacterLook,
    ) {
        let mut attributes: Vec<(&str, &dyn Display)> = vec![("w:type", &"character")];
        if matches!(style, CharacterStyleRef::Custom(_)) {
            attributes.push(("w:customStyle", &1));
        }
        attributes.push(("w:styleId", &id));
        xml.within("w:style", &attributes, |xml| {
            xml.leaf("w:name", &[("w:val", &self.shown_name(id))]);
            let base = base.and_then(|base| self.character(base));
            let base = base.unwrap_or("DefaultParagraphFont");
            xml.leaf("w:basedOn", &[("w:val", &base)]);
            xml.leaf("w:qFormat", &[]);
            let text = TextFormat::of_characters(look, beneath);
            xml.within_if_any("w:rPr", |xml| text.write(xml));
        });
    }

    fn write_fixed(&self, xml: &mut Xml) {
        let mut fixed = |kind: &str, id: &str, name: &str, content: &dyn Fn(&mut Xml)| {
            let mut attributes: Vec<(&str, &dyn Display)> = vec![("w:type", &kind)];
            if matches!(id, "DefaultParagraphFont" | "TableNormal" | "NoList") {
                attributes.push(("w:default", &1));
            }
            attributes.push(("w:styleId", &id));
            xml.within("w:style", &attributes, |xml| {
                xml.leaf("w:name", &[("w:val", &name)]);
                content(xml);
            });
        };
        fixed(
            "character",
            "DefaultParagraphFont",
            "Default Paragraph Font",
            &|_| {},
        );
        fixed("table", "TableNormal", "Normal Table", &|xml| {
            xml.within("w:tblPr", &[], |xml| {
                xml.leaf("w:tblInd", &[("w:w", &0), ("w:type", &"dxa")]);
            });
        });
        fixed("numbering", "NoList", "No List", &|_| {});
        fixed("character", HYPERLINK, "Hyperlink", &|xml| {
            let text = TextFormat {
                color: Some(TEXT_COLORS.printed(LINK_COLOR)),
                underline: Some(true),
                ..TextFormat::default()
            };
            xml.within("w:rPr", &[], |xml| text.write(xml));
        });
        fixed("character", NOTE_MARK, "footnote reference", &|xml| {
            let text = TextFormat {
                is_raised: Some(true),
                ..TextFormat::default()
            };
            xml.within("w:rPr", &[], |xml| text.write(xml));
        });
        fixed("paragraph", BOX_LABEL, "Box Label", &|xml| {
            if let Some(body) = self.paragraphs.get(&StyleRef::Body) {
                xml.leaf("w:basedOn", &[("w:val", body)]);
            }
            let format = ParagraphFormat {
                keep_with_next: Some(true),
                ..ParagraphFormat::default()
            };
            format.write(xml, |_| {}, |_| {});
            let text = TextFormat {
                bold: Some(true),
                ..TextFormat::default()
            };
            xml.within("w:rPr", &[], |xml| text.write(xml));
        });
    }
}

fn write_defaults(xml: &mut Xml, body: &ParagraphLook, language: Option<&str>) {
    let text = TextFormat {
        font: Some(body.font_family.to_string()),
        size: Some(body.font_size),
        language: language.map(str::to_owned),
        ..TextFormat::default()
    };
    xml.within("w:docDefaults", &[], |xml| {
        xml.within("w:rPrDefault", &[], |xml| {
            xml.within("w:rPr", &[], |xml| text.write(xml));
        });
        xml.leaf("w:pPrDefault", &[]);
    });
}
