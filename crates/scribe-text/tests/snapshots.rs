mod support;

use scribe_core::Look;
use scribe_text::{
    LayoutStyle, LineSpacing, LineSpacingMode, ObjectBox, ParagraphLayout, SpanStyle,
    TextAlignment, mixed_script_sample,
};
use std::fmt::Write;
use support::*;

const AWAY_FROM_TIES: f32 = 0.013;
const PROSE: &str = "The harbour lay quiet under a thin fog, and the office on the first floor \
    smelled of coffee, wet wool and old paper. Nobody had opened the ledger since Friday.";

fn tenths(value: f32) -> String {
    let rounded = (value * 10.0 + AWAY_FROM_TIES).round() / 10.0;
    format!("{:.1}", rounded + 0.0)
}

fn described(paragraph: &ParagraphLayout, text: &str) -> Result<String, std::fmt::Error> {
    let characters: Vec<char> = text.chars().collect();
    let mut description = String::new();
    for line in paragraph.lines() {
        let shown: String = characters[line.start.0 as usize..line.end.0 as usize]
            .iter()
            .collect();
        writeln!(
            description,
            "{}..{} top {} height {} baseline {} {shown:?}",
            line.start.0,
            line.end.0,
            tenths(line.top),
            tenths(line.height),
            tenths(line.baseline),
        )?;
        for run in &line.runs {
            let glyphs: Vec<String> = run.glyphs.iter().map(|glyph| tenths(glyph.x)).collect();
            writeln!(
                description,
                "    {}..{} x {} width {} size {} glyphs {}",
                run.start.0,
                run.end.0,
                tenths(run.x),
                tenths(run.width),
                tenths(run.size),
                glyphs.join(" "),
            )?;
        }
        for object in &line.objects {
            let area = object.area;
            writeln!(
                description,
                "    object {} x {} y {} width {} height {}",
                object.offset.0,
                tenths(area.x),
                tenths(area.y),
                tenths(area.width),
                tenths(area.height),
            )?;
        }
    }
    Ok(description)
}

#[test]
fn prose_in_every_alignment() {
    for alignment in [
        TextAlignment::Start,
        TextAlignment::Center,
        TextAlignment::End,
        TextAlignment::Justify,
    ] {
        let style = LayoutStyle {
            alignment,
            first_line_indent: 24.0,
            ..LayoutStyle::default()
        };
        let paragraph = build(PROSE, &style, &[], Some(320.0));
        let name = format!("prose_{alignment:?}").to_lowercase();
        insta::assert_snapshot!(name, described(&paragraph, PROSE).unwrap());
    }
}

#[test]
fn every_script() {
    for (index, text) in mixed_script_sample().into_iter().enumerate() {
        let name = format!("script_{index}");
        insta::assert_snapshot!(name, described(&layout(text, 260.0), text).unwrap());
    }
}

#[test]
fn long_gaps() {
    let text = format!("one two{}three{}", " ".repeat(40), " ".repeat(30));
    insta::assert_snapshot!(described(&layout(&text, 130.0), &text).unwrap());
}

#[test]
fn many_looks_and_an_object_with_wide_line_spacing() {
    let text = "Bold, italic, small caps, x2 and \u{FFFC} beside larger words.";
    let object = SpanStyle {
        object: Some(ObjectBox {
            width: 50.0,
            ascent: 40.0,
            descent: 6.0,
        }),
        ..SpanStyle::default()
    };
    let larger = SpanStyle {
        size: Some(24.0),
        letter_spacing: Some(1.0),
        ..SpanStyle::default()
    };
    let spans = [
        span(0, 4, looking(Look::BOLD)),
        span(6, 12, looking(Look::ITALIC)),
        span(14, 24, looking(Look::SMALL_CAPS)),
        span(27, 28, looking(Look::SUPERSCRIPT)),
        span(33, 34, object),
        span(42, 48, larger),
    ];
    let style = LayoutStyle {
        line_spacing: LineSpacing {
            mode: LineSpacingMode::Proportional,
            value: 1.5,
        },
        ..LayoutStyle::default()
    };
    let paragraph = build(text, &style, &spans, Some(240.0));
    insta::assert_snapshot!(described(&paragraph, text).unwrap());
}
