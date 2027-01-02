use crate::office::look::{ParagraphFormat, TextFormat};
use crate::office::xml::{Attribute, Xml};
use odist_core::Alignment;
use odist_core::style::{FIXED_WIDTH_FONT, LineSpacingRule, TabKind};

const FIXED_WIDTH: &str = "Courier New";
const THIRDS: f64 = 3.0;

pub fn length(points: f64) -> String {
    format!("{points:.2}pt")
}

#[derive(Default)]
pub struct Properties(Vec<(&'static str, String)>);

impl Properties {
    pub fn add(&mut self, name: &'static str, value: impl Into<String>) {
        self.0.push((name, value.into()));
    }

    pub fn add_if(&mut self, name: &'static str, value: Option<impl Into<String>>) {
        if let Some(value) = value {
            self.add(name, value);
        }
    }

    pub fn write(&self, xml: &mut Xml, tag: &str, content: &Xml) {
        if self.0.is_empty() && content.is_empty() {
            return;
        }
        let attributes: Vec<Attribute> = self
            .0
            .iter()
            .map(|(name, value)| (*name, value as &dyn std::fmt::Display))
            .collect();
        if content.is_empty() {
            xml.leaf(tag, &attributes);
        } else {
            xml.within(tag, &attributes, |xml| xml.add(content));
        }
    }
}

pub fn border(width: f64, style: &str, color: &str) -> String {
    format!("{} {style} {color}", length(width))
}

pub fn double_line(width: f64) -> String {
    let part = length(width / THIRDS);
    format!("{part} {part} {part}")
}

pub fn write_paragraph(xml: &mut Xml, format: &ParagraphFormat, first_page: Option<u32>) {
    let mut own = Properties::default();
    if let Some((before, after, line, _)) = format.spacing {
        own.add("fo:margin-top", length(before));
        own.add("fo:margin-bottom", length(after));
        match line.rule {
            LineSpacingRule::Proportional => {
                own.add("fo:line-height", format!("{:.0}%", line.value * 100.0));
            }
            LineSpacingRule::Exactly => own.add("fo:line-height", length(line.value)),
            LineSpacingRule::AtLeast => own.add("style:line-height-at-least", length(line.value)),
            LineSpacingRule::Leading => own.add("style:line-spacing", length(line.value)),
        }
    }
    if let Some(indents) = format.indents {
        own.add("fo:margin-left", length(indents.start));
        own.add("fo:margin-right", length(indents.end));
        own.add("fo:text-indent", length(indents.first_line));
        own.add("style:auto-text-indent", "false");
    }
    own.add_if(
        "fo:text-align",
        format.alignment.map(|alignment| match alignment {
            Alignment::Start | Alignment::ExplicitStart => "start",
            Alignment::Center => "center",
            Alignment::End => "end",
            Alignment::Justify => "justify",
        }),
    );
    let one_of = |is_on: bool, on: &'static str| if is_on { on } else { "auto" };
    let keeps = format.keep_with_next.map(|keeps| one_of(keeps, "always"));
    own.add_if("fo:keep-with-next", keeps);
    let breaks = format.starts_page.map(|starts| one_of(starts, "page"));
    own.add_if("fo:break-before", breaks);
    own.add_if("style:page-number", first_page.map(|page| page.to_string()));
    if format.joins_same_style {
        own.add("style:contextual-spacing", "true");
    }
    if format.has_line_below {
        own.add("fo:padding", length(1.0));
        own.add("fo:border-bottom", border(0.75, "solid", "#808080"));
        own.add("style:join-border", "false");
    }
    let mut tabs = Xml::default();
    if let Some(own) = format.tabs.as_ref().filter(|_| format.number_at.is_none()) {
        if own.stops.all().is_empty() && !own.beneath.all().is_empty() {
            tabs.leaf("style:tab-stops", &[]);
        }
        tabs.within_if_any("style:tab-stops", |xml| {
            for stop in own.stops.all() {
                let kind = match stop.kind {
                    TabKind::Start => "left",
                    TabKind::Center => "center",
                    TabKind::End => "right",
                    TabKind::Decimal => "char",
                };
                let place = length(stop.at - own.indent);
                let mut attributes: Vec<Attribute> =
                    vec![("style:position", &place), ("style:type", &kind)];
                if stop.kind == TabKind::Decimal {
                    attributes.push(("style:char", &"."));
                }
                xml.leaf("style:tab-stop", &attributes);
            }
        });
    }
    if let Some(place) = format.number_at {
        tabs.within("style:tab-stops", &[], |xml| {
            let attributes: [Attribute; 4] = [
                ("style:position", &length(place)),
                ("style:type", &"right"),
                ("style:leader-style", &"dotted"),
                ("style:leader-text", &"."),
            ];
            xml.leaf("style:tab-stop", &attributes);
        });
    }
    own.write(xml, "style:paragraph-properties", &tabs);
}

pub fn write_text_look(xml: &mut Xml, format: &TextFormat) {
    let mut own = Properties::default();
    if let Some(font) = &format.font {
        let font = if font == FIXED_WIDTH_FONT {
            FIXED_WIDTH
        } else {
            font
        };
        let quoted = format!("'{}'", font.replace('\'', ""));
        let is_named = quoted.len() > 2;
        for name in [
            "fo:font-family",
            "style:font-family-asian",
            "style:font-family-complex",
        ] {
            own.add_if(name, is_named.then(|| quoted.clone()));
        }
    }
    let mut switch = |names: &[&'static str], is_on: Option<bool>, on: &str, off: &str| {
        for name in names {
            own.add_if(name, is_on.map(|is_on| if is_on { on } else { off }));
        }
    };
    let weights = [
        "fo:font-weight",
        "style:font-weight-asian",
        "style:font-weight-complex",
    ];
    switch(&weights, format.bold, "bold", "normal");
    let slants = [
        "fo:font-style",
        "style:font-style-asian",
        "style:font-style-complex",
    ];
    switch(&slants, format.italic, "italic", "normal");
    switch(&["fo:text-transform"], format.all_caps, "uppercase", "none");
    switch(
        &["fo:font-variant"],
        format.small_caps,
        "small-caps",
        "normal",
    );
    switch(
        &["style:text-line-through-style"],
        format.is_struck,
        "solid",
        "none",
    );
    switch(
        &["style:text-line-through-type"],
        format.is_struck,
        "single",
        "none",
    );
    switch(
        &["style:text-underline-style"],
        format.underline,
        "solid",
        "none",
    );
    switch(
        &["style:text-position"],
        format.is_raised,
        "super 58%",
        "sub 58%",
    );
    if format.underline == Some(true) {
        own.add("style:text-underline-width", "auto");
        own.add("style:text-underline-color", "font-color");
    }
    own.add_if("fo:color", format.color.map(|color| color.text()));
    own.add_if(
        "fo:background-color",
        format.background.map(|color| color.text()),
    );
    own.add_if("fo:letter-spacing", format.letter_spacing.map(length));
    if let Some(size) = format.size {
        for name in [
            "fo:font-size",
            "style:font-size-asian",
            "style:font-size-complex",
        ] {
            own.add(name, length(size));
        }
    }
    if let Some((language, country)) = format.language.as_deref().and_then(language_of) {
        own.add("fo:language", language);
        own.add("fo:country", country);
    }
    own.write(xml, "style:text-properties", &Xml::default());
}

fn language_of(tag: &str) -> Option<(&str, &str)> {
    let mut parts = tag.split('-');
    let is_word = |part: &str, lengths: std::ops::RangeInclusive<usize>| {
        lengths.contains(&part.len()) && part.bytes().all(|letter| letter.is_ascii_alphabetic())
    };
    let language = parts.next().filter(|part| is_word(part, 2..=8))?;
    let country = parts.find(|part| is_word(part, 2..=2));
    Some((language, country.unwrap_or("none")))
}
