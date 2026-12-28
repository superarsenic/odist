use crate::office::xml::Xml;
use crate::print_colors::{HIGHLIGHT_COLORS, TEXT_COLORS};
use odist_core::style::{
    CharacterLook, FIXED_WIDTH_FONT, LineSpacing, LineSpacingRule, ParagraphLook,
};
use odist_core::{Alignment, Look, Marks, Rgb};

pub const FIXED_WIDTH_IN_WORD: &str = "Courier New";
const TWENTIETHS: f64 = 20.0;
const LINE_UNITS: f64 = 240.0;
const LINE_TO_FONT_SIZE: f64 = 1.2;

pub fn twentieths(points: f64) -> i64 {
    (points * TWENTIETHS).round() as i64
}

pub fn hex(color: Rgb) -> String {
    color.text().trim_start_matches('#').to_uppercase()
}

fn font_in_word(name: &str) -> &str {
    if name == FIXED_WIDTH_FONT {
        FIXED_WIDTH_IN_WORD
    } else {
        name
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Indents {
    pub start: f64,
    pub end: f64,
    pub first_line: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ParagraphFormat {
    pub style: Option<String>,
    pub keep_with_next: Option<bool>,
    pub starts_page: Option<bool>,
    pub list: Option<(u32, u8)>,
    pub has_line_below: bool,
    pub number_at: Option<f64>,
    pub spacing: Option<(f64, f64, LineSpacing, f64)>,
    pub indents: Option<Indents>,
    pub joins_same_style: bool,
    pub alignment: Option<Alignment>,
    pub outline_level: Option<u8>,
}

impl ParagraphFormat {
    pub fn between(look: &ParagraphLook, beneath: Option<&ParagraphLook>) -> Self {
        let differs =
            |is_same: &dyn Fn(&ParagraphLook) -> bool| beneath.is_none_or(|b| !is_same(b));
        let has_other_spacing = differs(&|beneath| {
            beneath.space_before == look.space_before
                && beneath.space_after == look.space_after
                && beneath.line_spacing == look.line_spacing
        });
        let has_other_indents = differs(&|beneath| indents_of(beneath) == indents_of(look));
        Self {
            keep_with_next: differs(&|beneath| beneath.keep_with_next == look.keep_with_next)
                .then_some(look.keep_with_next),
            starts_page: differs(&|beneath| beneath.starts_page == look.starts_page)
                .then_some(look.starts_page),
            spacing: has_other_spacing.then_some((
                look.space_before,
                look.space_after,
                look.line_spacing,
                look.font_size,
            )),
            indents: has_other_indents.then(|| indents_of(look)),
            alignment: differs(&|beneath| beneath.alignment.shown() == look.alignment.shown())
                .then_some(look.alignment.shown()),
            ..Self::default()
        }
    }

    pub fn write(
        &self,
        xml: &mut Xml,
        mark: impl FnOnce(&mut Xml),
        section: impl FnOnce(&mut Xml),
    ) {
        xml.within_if_any("w:pPr", |xml| {
            if let Some(style) = &self.style {
                xml.leaf("w:pStyle", &[("w:val", style)]);
            }
            switch(xml, "w:keepNext", self.keep_with_next);
            switch(xml, "w:pageBreakBefore", self.starts_page);
            if let Some((number, level)) = self.list {
                xml.within("w:numPr", &[], |xml| {
                    xml.leaf("w:ilvl", &[("w:val", &level)]);
                    xml.leaf("w:numId", &[("w:val", &number)]);
                });
            }
            if self.has_line_below {
                xml.within("w:pBdr", &[], |xml| {
                    xml.leaf(
                        "w:bottom",
                        &[
                            ("w:val", &"single"),
                            ("w:sz", &6),
                            ("w:space", &1),
                            ("w:color", &"808080"),
                        ],
                    );
                });
            }
            if let Some(place) = self.number_at {
                xml.within("w:tabs", &[], |xml| {
                    xml.leaf(
                        "w:tab",
                        &[
                            ("w:val", &"right"),
                            ("w:leader", &"dot"),
                            ("w:pos", &twentieths(place)),
                        ],
                    );
                });
            }
            if let Some((before, after, line, size)) = self.spacing {
                let (line, rule) = line_in_word(line, size);
                xml.leaf(
                    "w:spacing",
                    &[
                        ("w:before", &twentieths(before)),
                        ("w:after", &twentieths(after)),
                        ("w:line", &line),
                        ("w:lineRule", &rule),
                    ],
                );
            }
            if let Some(indents) = self.indents {
                write_indents(xml, indents);
            }
            if self.joins_same_style {
                xml.leaf("w:contextualSpacing", &[]);
            }
            if let Some(alignment) = self.alignment {
                let name = match alignment {
                    Alignment::Start | Alignment::ExplicitStart => "left",
                    Alignment::Center => "center",
                    Alignment::End => "right",
                    Alignment::Justify => "both",
                };
                xml.leaf("w:jc", &[("w:val", &name)]);
            }
            if let Some(level) = self.outline_level {
                xml.leaf("w:outlineLvl", &[("w:val", &level)]);
            }
            xml.within_if_any("w:rPr", mark);
            section(xml);
        });
    }
}

pub fn write_indents(xml: &mut Xml, indents: Indents) {
    let first = twentieths(indents.first_line);
    let (name, first) = if first < 0 {
        ("w:hanging", -first)
    } else {
        ("w:firstLine", first)
    };
    xml.leaf(
        "w:ind",
        &[
            ("w:left", &twentieths(indents.start)),
            ("w:right", &twentieths(indents.end)),
            (name, &first),
        ],
    );
}

fn indents_of(look: &ParagraphLook) -> Indents {
    Indents {
        start: look.indent_start,
        end: look.indent_end,
        first_line: look.first_line_indent,
    }
}

fn line_in_word(line: LineSpacing, font_size: f64) -> (i64, &'static str) {
    let lines = |lines: f64| (lines * LINE_UNITS).round() as i64;
    match line.rule {
        LineSpacingRule::Proportional => (lines(line.value), "auto"),
        LineSpacingRule::AtLeast => (twentieths(line.value), "atLeast"),
        LineSpacingRule::Exactly => (twentieths(line.value), "exact"),
        LineSpacingRule::Leading => {
            let whole = 1.0 + line.value / (font_size * LINE_TO_FONT_SIZE);
            (lines(whole), "auto")
        }
    }
}

fn switch(xml: &mut Xml, tag: &str, is_on: Option<bool>) {
    match is_on {
        Some(true) => xml.leaf(tag, &[]),
        Some(false) => xml.leaf(tag, &[("w:val", &0)]),
        None => {}
    }
}

#[derive(Clone, Debug, Default)]
pub struct TextFormat {
    pub style: Option<String>,
    pub font: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub all_caps: Option<bool>,
    pub small_caps: Option<bool>,
    pub is_struck: Option<bool>,
    pub color: Option<Rgb>,
    pub letter_spacing: Option<f64>,
    pub size: Option<f64>,
    pub underline: Option<bool>,
    pub background: Option<Rgb>,
    pub is_raised: Option<bool>,
    pub language: Option<String>,
}

impl TextFormat {
    pub fn of_paragraph(look: &ParagraphLook, beneath: Option<&ParagraphLook>) -> Self {
        let own = |value: fn(&ParagraphLook) -> bool| {
            let is_same = beneath.is_some_and(|beneath| value(beneath) == value(look));
            (!is_same).then(|| value(look))
        };
        let is_other = |is_same: bool| beneath.is_none() || !is_same;
        let same = |value: fn(&ParagraphLook) -> f64| {
            beneath.is_some_and(|beneath| value(beneath) == value(look))
        };
        let has_same_font = beneath.is_some_and(|beneath| beneath.font_family == look.font_family);
        Self {
            font: is_other(has_same_font).then(|| look.font_family.to_string()),
            bold: own(|look| look.bold),
            italic: own(|look| look.italic),
            underline: own(|look| look.underline),
            all_caps: own(|look| look.all_caps),
            small_caps: own(|look| look.small_caps),
            letter_spacing: is_other(same(|look| look.letter_spacing))
                .then_some(look.letter_spacing),
            size: is_other(same(|look| look.font_size)).then_some(look.font_size),
            ..Self::default()
        }
    }

    pub fn of_characters(look: &CharacterLook, beneath: &CharacterLook) -> Self {
        let own = |wanted: Look| {
            let is_on = look.look.contains(wanted);
            (is_on != beneath.look.contains(wanted)).then_some(is_on)
        };
        let marks = look.under(&Marks::default());
        let format = Self::of_marks(&marks);
        Self {
            bold: own(Look::BOLD),
            italic: own(Look::ITALIC),
            underline: own(Look::UNDERLINE),
            all_caps: own(Look::ALL_CAPS),
            small_caps: own(Look::SMALL_CAPS),
            is_struck: own(Look::STRIKETHROUGH),
            letter_spacing: (look.letter_spacing != beneath.letter_spacing)
                .then_some(look.letter_spacing),
            ..format
        }
    }

    pub fn of_marks(marks: &Marks) -> Self {
        let has = |look| marks.look.contains(look).then_some(true);
        let is_raised = if marks.look.contains(Look::SUPERSCRIPT) {
            Some(true)
        } else {
            marks.look.contains(Look::SUBSCRIPT).then_some(false)
        };
        Self {
            style: None,
            font: marks.font.as_deref().map(str::to_owned),
            bold: has(Look::BOLD),
            italic: has(Look::ITALIC),
            all_caps: has(Look::ALL_CAPS),
            small_caps: has(Look::SMALL_CAPS),
            is_struck: has(Look::STRIKETHROUGH),
            color: marks.color.map(|color| TEXT_COLORS.printed(color)),
            letter_spacing: None,
            size: marks.size_tenths.map(|tenths| f64::from(tenths) / 10.0),
            underline: has(Look::UNDERLINE),
            background: marks.highlight.map(|color| HIGHLIGHT_COLORS.printed(color)),
            is_raised,
            language: marks.language.as_deref().map(str::to_owned),
        }
    }

    pub fn write(&self, xml: &mut Xml) {
        if let Some(style) = &self.style {
            xml.leaf("w:rStyle", &[("w:val", style)]);
        }
        if let Some(font) = &self.font {
            let font = font_in_word(font);
            xml.leaf(
                "w:rFonts",
                &[
                    ("w:ascii", &font),
                    ("w:hAnsi", &font),
                    ("w:eastAsia", &font),
                    ("w:cs", &font),
                ],
            );
        }
        switch(xml, "w:b", self.bold);
        switch(xml, "w:bCs", self.bold);
        switch(xml, "w:i", self.italic);
        switch(xml, "w:iCs", self.italic);
        switch(xml, "w:caps", self.all_caps);
        switch(xml, "w:smallCaps", self.small_caps);
        switch(xml, "w:strike", self.is_struck);
        if let Some(color) = self.color {
            xml.leaf("w:color", &[("w:val", &hex(color))]);
        }
        if let Some(spacing) = self.letter_spacing {
            xml.leaf("w:spacing", &[("w:val", &twentieths(spacing))]);
        }
        if let Some(size) = self.size {
            let halves = (size * 2.0).round() as i64;
            xml.leaf("w:sz", &[("w:val", &halves)]);
            xml.leaf("w:szCs", &[("w:val", &halves)]);
        }
        if let Some(is_underlined) = self.underline {
            let line = if is_underlined { "single" } else { "none" };
            xml.leaf("w:u", &[("w:val", &line)]);
        }
        if let Some(color) = self.background {
            xml.leaf(
                "w:shd",
                &[
                    ("w:val", &"clear"),
                    ("w:color", &"auto"),
                    ("w:fill", &hex(color)),
                ],
            );
        }
        if let Some(is_raised) = self.is_raised {
            let place = if is_raised {
                "superscript"
            } else {
                "subscript"
            };
            xml.leaf("w:vertAlign", &[("w:val", &place)]);
        }
        if let Some(language) = &self.language {
            xml.leaf("w:lang", &[("w:val", language)]);
        }
    }
}
