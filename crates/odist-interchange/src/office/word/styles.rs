use super::{BOX_LABEL, HYPERLINK, NOTE_MARK, W};
use crate::office::look::{ParagraphFormat, TextFormat};
use crate::office::names::{KnownNames, StyleNames};
use crate::office::xml::Xml;
use crate::print_colors::TEXT_COLORS;
use odist_core::style::{CharacterLook, ParagraphLook};
use odist_core::{CharacterStyleRef, ColorChoice, NamedColor, StyleRef, StyleSheet};
use std::fmt::Display;

const LINK_COLOR: ColorChoice = ColorChoice::Named(NamedColor::Blue);

const RESERVED: [&str; 6] = [
    "default paragraph font",
    "normal table",
    "no list",
    "hyperlink",
    "footnote reference",
    "box label",
];
pub const KNOWN: KnownNames = KnownNames {
    paragraph: known_paragraph,
    character: known_character,
    reserved: &RESERVED,
};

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
    pub fn xml(&self, sheet: &StyleSheet, language: Option<&str>) -> Xml {
        let styles = sheet.styles();
        let resolved = sheet.resolved();
        let body = resolved.paragraph(StyleRef::Body);
        Xml::document("w:styles", &[("xmlns:w", &W)], |xml| {
            write_defaults(xml, body, language);
            for style in styles.paragraphs.keys() {
                let Some(id) = self.paragraph(style) else {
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
                if let Some((id, look)) = self.character(style).zip(resolved.character(style)) {
                    let base = styles.characters.based_on(style);
                    let beneath = base.and_then(|base| resolved.character(base)).cloned();
                    let beneath = beneath.unwrap_or_default();
                    self.write_character_style(xml, (style, id), look, base, &beneath);
                }
            }
            for id in self.all_boxes() {
                let attributes: [(&str, &dyn Display); 3] = [
                    ("w:type", &"table"),
                    ("w:customStyle", &1),
                    ("w:styleId", &id),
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
            if let Some(base) = base.and_then(|base| self.paragraph(base)) {
                xml.leaf("w:basedOn", &[("w:val", &base)]);
            }
            if resolved.is_followed_by_body(style)
                && let Some(next) = self.paragraph(StyleRef::Body)
            {
                xml.leaf("w:next", &[("w:val", &next)]);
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
            if let Some(body) = self.paragraph(StyleRef::Body) {
                xml.leaf("w:basedOn", &[("w:val", &body)]);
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
        xml.within("w:pPrDefault", &[], |xml| {
            xml.within("w:pPr", &[], |xml| xml.leaf("w:widowControl", &[]));
        });
    });
}
