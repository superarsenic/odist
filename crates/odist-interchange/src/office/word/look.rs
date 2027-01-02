use crate::office::look::{Indents, ParagraphFormat, TextFormat};
use crate::office::xml::Xml;
use odist_core::style::{FIXED_WIDTH_FONT, LineSpacing, LineSpacingRule, TabKind};
use odist_core::{Alignment, Rgb};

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

impl ParagraphFormat {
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
            xml.within_if_any("w:tabs", |xml| {
                if let Some(tabs) = &self.tabs {
                    for stop in tabs.cleared() {
                        let place = twentieths(stop.at);
                        xml.leaf("w:tab", &[("w:val", &"clear"), ("w:pos", &place)]);
                    }
                    for stop in tabs.added() {
                        let kind = match stop.kind {
                            TabKind::Start => "left",
                            TabKind::Center => "center",
                            TabKind::End => "right",
                            TabKind::Decimal => "decimal",
                        };
                        let place = twentieths(stop.at);
                        xml.leaf("w:tab", &[("w:val", &kind), ("w:pos", &place)]);
                    }
                }
                if let Some(place) = self.number_at {
                    xml.leaf(
                        "w:tab",
                        &[
                            ("w:val", &"right"),
                            ("w:leader", &"dot"),
                            ("w:pos", &twentieths(place)),
                        ],
                    );
                }
            });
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

impl TextFormat {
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
