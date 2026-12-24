use super::Source;
use crate::link::is_external;
use crate::print_colors::{HIGHLIGHT_COLORS, TEXT_COLORS};
use scribe_core::style::{CharacterLook, FIXED_WIDTH_FONT};
use scribe_core::{AnnotationSet, CharacterStyleRef, LINE_BREAK, Look, Marks, Node, Text};
use std::fmt::Write as _;

const NESTED_TAGS: [(Look, &str); 6] = [
    (Look::SUPERSCRIPT, "sup"),
    (Look::SUBSCRIPT, "sub"),
    (Look::STRIKETHROUGH, "s"),
    (Look::UNDERLINE, "u"),
    (Look::ITALIC, "i"),
    (Look::BOLD, "b"),
];

pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&#39;",
            LINE_BREAK => out += "<br>",
            _ => out.push(letter),
        }
    }
    out
}

pub fn runs_of(node: &Node) -> Vec<(String, Marks)> {
    let mut runs: Vec<(String, Marks)> = Vec::new();
    let mut rest = node.text().map_or("", Text::as_str).chars();
    for run in node.text().map_or(&[][..], Text::runs) {
        let text = rest.by_ref().take(run.length as usize);
        let marks = Marks {
            annotations: AnnotationSet::default(),
            link: run.marks.link.clone().filter(|link| is_external(link)),
            ..run.marks.clone()
        };
        match runs.last_mut() {
            Some((before, same)) if *same == marks => before.extend(text),
            _ => runs.push((text.collect(), marks)),
        }
    }
    runs
}

pub fn run_html(source: &Source<'_>, text: &str, marks: &Marks) -> String {
    let mut out = match &marks.object {
        Some(object) => source.object(object).repeat(text.chars().count()),
        None => escaped(text),
    };
    for (look, tag) in NESTED_TAGS {
        if marks.look.contains(look) {
            out = format!("<{tag}>{out}</{tag}>");
        }
    }
    let style = own_style(marks);
    let language = marks.language.as_deref();
    if language.is_some() || !style.is_empty() {
        let language = language.map(|language| format!(" lang=\"{}\"", escaped(language)));
        let style = if style.is_empty() {
            style
        } else {
            format!(" style=\"{}\"", escaped(&style))
        };
        out = format!("<span{}{style}>{out}</span>", language.unwrap_or_default());
    }
    if let Some(style) = marks.style {
        out = with_character_style(source, out, style);
    }
    match &marks.link {
        Some(link) => format!("<a href=\"{}\">{out}</a>", escaped(link)),
        None => out,
    }
}

fn with_character_style(source: &Source<'_>, content: String, style: CharacterStyleRef) -> String {
    let characters = &source.content.sheet.styles().characters;
    let Some(look) = characters.look(style) else {
        return content;
    };
    let tag = match characters.built_in_base(style) {
        Some(CharacterStyleRef::Emphasis) => "em",
        Some(CharacterStyleRef::Strong) => "strong",
        Some(CharacterStyleRef::Code) => "code",
        Some(CharacterStyleRef::Custom(_)) | None => "span",
    };
    let is_own = matches!(style, CharacterStyleRef::Custom(_));
    let is_changed = characters
        .changes(style)
        .is_some_and(|changes| !changes.is_empty());
    let style = if is_own || is_changed {
        character_style(&look, tag)
    } else {
        String::new()
    };
    match (tag, style.is_empty()) {
        ("span", true) => content,
        (_, true) => format!("<{tag}>{content}</{tag}>"),
        _ => format!("<{tag} style=\"{}\">{content}</{tag}>", escaped(&style)),
    }
}

fn own_style(marks: &Marks) -> String {
    let mut style = String::new();
    if marks.look.contains(Look::ALL_CAPS) {
        style += "text-transform:uppercase;";
    }
    if marks.look.contains(Look::SMALL_CAPS) {
        style += "font-variant:small-caps;";
    }
    if let Some(font) = &marks.font {
        let is_unsafe = |letter: char| matches!(letter, '\'' | '\\') || letter.is_control();
        let family = font.replace(is_unsafe, "");
        style += &if family == FIXED_WIDTH_FONT {
            format!("font-family:{family};")
        } else {
            format!("font-family:'{family}';")
        };
    }
    if let Some(tenths) = marks.size_tenths {
        let _ = write!(style, "font-size:{}pt;", f64::from(tenths) / 10.0);
    }
    if let Some(color) = marks.color {
        let _ = write!(style, "color:{};", TEXT_COLORS.printed(color).text());
    }
    if let Some(color) = marks.highlight {
        let color = HIGHLIGHT_COLORS.printed(color).text();
        let _ = write!(style, "background-color:{color};");
    }
    style
}

pub fn look_style(marks: &Marks) -> String {
    let mut style = own_style(marks);
    if marks.look.contains(Look::BOLD) {
        style += "font-weight:bold;";
    }
    if marks.look.contains(Look::ITALIC) {
        style += "font-style:italic;";
    }
    style
}

fn character_style(look: &CharacterLook, tag: &str) -> String {
    let mut style = own_style(&look.under(&Marks::default()));
    let has = |wanted| look.look.contains(wanted);
    if has(Look::BOLD) != (tag == "strong") {
        style += if has(Look::BOLD) {
            "font-weight:bold;"
        } else {
            "font-weight:normal;"
        };
    }
    if has(Look::ITALIC) != (tag == "em") {
        style += if has(Look::ITALIC) {
            "font-style:italic;"
        } else {
            "font-style:normal;"
        };
    }
    style += match (has(Look::UNDERLINE), has(Look::STRIKETHROUGH)) {
        (true, true) => "text-decoration:underline line-through;",
        (true, false) => "text-decoration:underline;",
        (false, true) => "text-decoration:line-through;",
        (false, false) => "",
    };
    let is_raised = has(Look::SUPERSCRIPT);
    if is_raised || has(Look::SUBSCRIPT) {
        style += if is_raised {
            "vertical-align:super;"
        } else {
            "vertical-align:sub;"
        };
        if look.size_tenths.is_none() {
            style += "font-size:smaller;";
        }
    }
    if look.letter_spacing != 0.0 {
        let _ = write!(style, "letter-spacing:{}pt;", look.letter_spacing);
    }
    style
}
