use super::look::{length, write_paragraph, write_text_look};
use super::{BOX_LABEL, CONTENTS_LINK, HYPERLINK, NOTE_MARK, Writer};
use crate::office::look::{ParagraphFormat, TextFormat};
use crate::office::names::KnownNames;
use crate::office::xml::{Attribute, Xml};
use crate::print_colors::TEXT_COLORS;
use odist_core::style::USUAL_TAB_DISTANCE;
use odist_core::{CharacterStyleRef, ColorChoice, NamedColor, StyleRef};

const LINK_COLOR: ColorChoice = ColorChoice::Named(NamedColor::Blue);
pub const KNOWN: KnownNames = KnownNames {
    paragraph: known_paragraph,
    character: known_character,
    reserved: &[
        "internet link",
        "index link",
        "footnote anchor",
        "box label",
        "header",
        "footer",
    ],
};

fn named(shown: &str) -> (String, String) {
    (shown.replace(' ', "_20_"), shown.to_owned())
}

fn known_paragraph(style: StyleRef) -> Option<(String, String)> {
    Some(match style {
        StyleRef::Body => named("Standard"),
        StyleRef::Heading(level) => named(&format!("Heading {level}")),
        StyleRef::Title => named("Title"),
        StyleRef::Subtitle => named("Subtitle"),
        StyleRef::Caption => named("Caption"),
        StyleRef::Quote => named("Quotations"),
        StyleRef::Footnote => named("Footnote"),
        StyleRef::Contents(level) => named(&format!("Contents {level}")),
        StyleRef::Custom(_) => return None,
    })
}

fn known_character(style: CharacterStyleRef) -> Option<(String, String)> {
    Some(match style {
        CharacterStyleRef::Emphasis => named("Emphasis"),
        CharacterStyleRef::Strong => named("Strong Emphasis"),
        CharacterStyleRef::Code => named("Source Text"),
        CharacterStyleRef::Custom(_) => return None,
    })
}

impl Writer<'_, '_> {
    pub fn write_styles(&self, xml: &mut Xml) {
        let sheet = self.book.sheet;
        let (styles, resolved) = (sheet.styles(), sheet.resolved());
        let body = resolved.paragraph(StyleRef::Body);
        xml.within(
            "style:default-style",
            &[("style:family", &"paragraph")],
            |xml| {
                let distance = length(USUAL_TAB_DISTANCE);
                let lines: [Attribute; 3] = [
                    ("fo:orphans", &"2"),
                    ("fo:widows", &"2"),
                    ("style:tab-stop-distance", &distance),
                ];
                xml.leaf("style:paragraph-properties", &lines);
                let text = TextFormat {
                    font: Some(body.font_family.to_string()),
                    size: Some(body.font_size),
                    language: self.book.language.map(str::to_owned),
                    ..TextFormat::default()
                };
                write_text_look(xml, &text);
            },
        );
        for style in styles.paragraphs.keys() {
            let Some(name) = self.names.paragraph(style) else {
                continue;
            };
            let base = (style != StyleRef::Body)
                .then(|| styles.paragraphs.based_on(style).unwrap_or_default());
            let look = resolved.paragraph(style);
            let beneath = base.map(|base| resolved.paragraph(base));
            let shown = self.names.shown_name(name);
            let level = resolved.built_in_base(style).heading_level();
            let mut attributes = start_of(&name, &shown, &"paragraph");
            let base = base.and_then(|base| self.names.paragraph(base));
            if let Some(base) = &base {
                attributes.push(("style:parent-style-name", base));
            }
            let next = self.names.paragraph(StyleRef::Body);
            let next = next.filter(|_| resolved.is_followed_by_body(style));
            if let Some(next) = &next {
                attributes.push(("style:next-style-name", next));
            }
            if level > 0 {
                attributes.push(("style:default-outline-level", &level));
            }
            xml.within("style:style", &attributes, |xml| {
                write_paragraph(xml, &ParagraphFormat::between(look, beneath), None);
                write_text_look(xml, &TextFormat::of_paragraph(look, beneath));
            });
        }
        for style in styles.characters.keys() {
            let Some((name, look)) = self.names.character(style).zip(resolved.character(style))
            else {
                continue;
            };
            let base = styles.characters.based_on(style);
            let beneath = base.and_then(|base| resolved.character(base)).cloned();
            let shown = self.names.shown_name(name);
            let mut attributes = start_of(&name, &shown, &"text");
            let base = base.and_then(|base| self.names.character(base));
            if let Some(base) = &base {
                attributes.push(("style:parent-style-name", base));
            }
            xml.within("style:style", &attributes, |xml| {
                let beneath = beneath.unwrap_or_default();
                write_text_look(xml, &TextFormat::of_characters(look, &beneath));
            });
        }
        write_fixed(
            xml,
            self.names.paragraph(StyleRef::Body).unwrap_or_default(),
        );
        super::lists::write_list_styles(xml, self.body_size);
        for class in ["footnote", "endnote"] {
            let attributes: [Attribute; 7] = [
                ("text:note-class", &class),
                ("text:citation-style-name", &NOTE_MARK),
                ("text:citation-body-style-name", &NOTE_MARK),
                ("style:num-format", &"1"),
                ("style:num-suffix", &" "),
                ("text:start-value", &0),
                ("text:footnotes-position", &"page"),
            ];
            let shown = if class == "endnote" {
                attributes
                    .split_last()
                    .map_or(&attributes[..], |(_, most)| most)
            } else {
                &attributes[..]
            };
            xml.leaf("text:notes-configuration", shown);
        }
    }
}

fn start_of<'a>(name: &'a &str, shown: &'a &str, family: &'a &str) -> Vec<Attribute<'a>> {
    vec![
        ("style:name", name),
        ("style:display-name", shown),
        ("style:family", family),
    ]
}

fn write_fixed(xml: &mut Xml, body: &str) {
    let link = TextFormat {
        color: Some(TEXT_COLORS.printed(LINK_COLOR)),
        underline: Some(true),
        ..TextFormat::default()
    };
    let mark = TextFormat {
        is_raised: Some(true),
        ..TextFormat::default()
    };
    for (name, look) in [
        (HYPERLINK, link),
        (NOTE_MARK, mark),
        (CONTENTS_LINK, TextFormat::default()),
    ] {
        let shown = name.replace("_20_", " ");
        xml.within(
            "style:style",
            &start_of(&name, &shown.as_str(), &"text"),
            |xml| {
                write_text_look(xml, &look);
            },
        );
    }
    let shown = BOX_LABEL.replace("_20_", " ");
    let shown = shown.as_str();
    let mut attributes = start_of(&BOX_LABEL, &shown, &"paragraph");
    attributes.push(("style:parent-style-name", &body));
    xml.within("style:style", &attributes, |xml| {
        let format = ParagraphFormat {
            keep_with_next: Some(true),
            ..ParagraphFormat::default()
        };
        write_paragraph(xml, &format, None);
        let text = TextFormat {
            bold: Some(true),
            ..TextFormat::default()
        };
        write_text_look(xml, &text);
    });
}
