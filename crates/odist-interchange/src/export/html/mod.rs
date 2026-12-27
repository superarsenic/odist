mod inline;
mod lists;
mod table;

use super::content::ContentOf;
use super::contents::{Listed, NestedEntry};
use crate::asset::Assets;
use crate::base64;
use crate::print_colors::{SHADING_COLORS, TEXT_COLORS};
use inline::{escaped, look_style, run_html, runs_of};
use lists::Lists;
use odist_core::Picture;
use odist_core::style::{BoxEdge, BoxLook, LineSpacingRule};
use odist_core::{
    Alignment, ColorChoice, Document, InlineObject, LINE_BREAK, ListKind, Marks, Node, NodeKind,
    Rgb, StyleSheet, Text, attribute,
};
use serde_json::Value;
use std::fmt::Write as _;
use std::sync::Arc;

const OWN_COLOR_STRENGTH: f64 = 0.13;
const WIDTH: &str = "width";
const HEIGHT: &str = "height";
const POSITION: &str = "position";
const IMAGE_WIDTHS: [u64; 2] = [5, 100];
const INLINE_IMAGE_HEIGHTS: [u64; 2] = [25, 4000];
const FULL_HEIGHT: u64 = 100;

pub fn to_html(document: &Document, sheet: &StyleSheet, images: &Assets) -> String {
    let listed = Listed::own(document, sheet);
    let body = to_html_fragment(document, sheet, images, &listed);
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"></head><body>\n{body}</body></html>\n"
    )
}

pub fn to_html_fragment(
    document: &Document,
    sheet: &StyleSheet,
    images: &Assets,
    listed: &Listed,
) -> String {
    let source = Source {
        content: ContentOf::new(document, sheet),
        images,
        listed,
    };
    let body = source.html_of(&source.content.body());
    body + &source.footnotes()
}

struct Source<'a> {
    content: ContentOf<'a>,
    images: &'a Assets,
    listed: &'a Listed,
}

impl Source<'_> {
    fn html_of(&self, items: &[&Arc<Node>]) -> String {
        let mut out = String::new();
        let mut lists = Lists::default();
        let mut is_quoting = false;
        for node in items {
            if self.content.is_quote(node) != is_quoting {
                is_quoting = !is_quoting;
                out += &lists.close_all();
                out += if is_quoting {
                    "<blockquote>\n"
                } else {
                    "</blockquote>\n"
                };
            }
            if let Some(item) = node.list().filter(|_| !node.is_container()) {
                let number = self.content.numbers.list_number(node.id);
                out += &lists.start(item, number);
                let label = if item.kind == ListKind::Task {
                    item.label(number) + " "
                } else {
                    String::new()
                };
                out += &self.block(node, &label);
                continue;
            }
            out += &lists.close_all();
            if let Some(table) = self.content.document.table(node.id) {
                out += &self.table(&table);
            } else if node.is_field() {
                out += &self.field(node);
            } else if node.is_framed() {
                out += &self.callout(node);
            } else if node.kind == NodeKind::Image {
                out += &self.picture(node);
            } else if node.kind == NodeKind::Contents {
                out += &self.contents(node);
            } else if node.kind == NodeKind::HorizontalLine {
                out += &self.line(node);
            } else {
                out += &self.block(node, "");
            }
        }
        out += &lists.close_all();
        if is_quoting {
            out += "</blockquote>\n";
        }
        out
    }

    fn children_of(&self, node: &Node) -> String {
        let children = node.children().iter().copied();
        self.html_of(&self.content.items(children))
    }

    fn break_style(&self, node: &Node) -> &'static str {
        let first = self.content.document.roots().first();
        let own = self.content.break_before(node);
        let starts_page = own.is_some_and(|kind| kind.starts_page());
        if starts_page && first != Some(&node.id) {
            "page-break-before:always;"
        } else {
            ""
        }
    }

    fn block(&self, node: &Node, label: &str) -> String {
        let tag = match self.content.heading_level(node.style) {
            0 => "p".to_owned(),
            level => format!("h{level}"),
        };
        let mut content: String = runs_of(node)
            .iter()
            .map(|(text, marks)| run_html(self, text, marks))
            .collect();
        let text = node.text().map_or("", Text::as_str);
        if text.is_empty() || text.ends_with(LINE_BREAK) {
            content += "<br>";
        }
        let page_break = self.break_style(node);
        let style = paragraph_style(node);
        format!(
            "<{tag} style=\"white-space:pre-wrap;{page_break}{style}\">{label}{content}</{tag}>\n"
        )
    }

    fn embedded(&self, picture: &Picture, style: &str) -> String {
        let description = escaped(&picture.description);
        let Some(asset) = self.images.get(&picture.asset) else {
            return description;
        };
        format!(
            "<img src=\"data:{};base64,{}\" alt=\"{description}\" style=\"{style}\">",
            escaped(&asset.media_type),
            base64::encode(&asset.bytes)
        )
    }

    fn contents(&self, node: &Node) -> String {
        let mut out = String::new();
        let mut open = 0;
        for NestedEntry { depth, entry } in self.listed.entries_of(node) {
            if open > depth {
                out += &"</li></ul>".repeat(open - depth - 1);
                out += "</li>\n<li>";
            } else {
                out += "<ul>\n<li>";
            }
            out += &escaped(&entry.title);
            open = depth + 1;
        }
        out + &"</li></ul>\n".repeat(open)
    }

    fn line(&self, node: &Node) -> String {
        match self.break_style(node) {
            "" => "<hr>\n".to_owned(),
            page_break => format!("<hr style=\"{page_break}\">\n"),
        }
    }

    fn picture(&self, node: &Node) -> String {
        let Some(picture) = Picture::of_block(node).filter(Picture::is_valid) else {
            return String::new();
        };
        let width = percent(node.attributes.get(WIDTH), IMAGE_WIDTHS);
        let width = match width {
            Some(percent) => format!("width:{percent}%"),
            None => format!("width:{}px;max-width:100%", picture.pixel_width),
        };
        let content = self.embedded(&picture, &width);
        if content.is_empty() {
            return content;
        }
        let page_break = self.break_style(node);
        let style = paragraph_style(node);
        format!("<p style=\"{page_break}{style}\">{content}</p>\n")
    }

    fn object(&self, object: &InlineObject) -> String {
        let numbers = &self.content.numbers;
        if let Some(number) = object.footnote().and_then(|note| numbers.footnote(note)) {
            return format!(
                "<sup id=\"footnote-mark-{number}\"><a href=\"#footnote-{number}\">{number}</a></sup>"
            );
        }
        let Some(picture) = Picture::of_object(object).filter(Picture::is_valid) else {
            return String::new();
        };
        let height = percent(object.data.get(HEIGHT), INLINE_IMAGE_HEIGHTS);
        let whole = height.unwrap_or(FULL_HEIGHT);
        let position = object.data.get(POSITION).and_then(Value::as_str);
        let place = if position == Some("center") {
            "middle"
        } else {
            "baseline"
        };
        let style = format!(
            "height:{}.{:02}em;vertical-align:{place}",
            whole / FULL_HEIGHT,
            whole % FULL_HEIGHT
        );
        self.embedded(&picture, &style)
    }

    fn field(&self, field: &Node) -> String {
        let label = self.content.sheet.resolved().callout(field).label;
        let label = label.map_or_else(String::new, |label| {
            format!("<p><b>{}</b></p>\n", escaped(&label))
        });
        label + &self.children_of(field)
    }

    fn callout(&self, callout: &Node) -> String {
        let shown = self.content.sheet.resolved().callout(callout);
        let named = |name| callout.attributes.get(name).and_then(Value::as_str);
        let kind = named(attribute::CALLOUT_KIND).filter(|kind| !kind.is_empty());
        let mut out = format!(
            "<div data-callout=\"{}\" style=\"{}{}{}{}padding:8pt 12pt;margin:6pt 0;\">\n",
            escaped(kind.unwrap_or("note")),
            self.break_style(callout),
            edge_style(&shown.look),
            background_style(
                &shown.look,
                named(attribute::CALLOUT_COLOR)
                    .and_then(ColorChoice::from_text)
                    .is_some()
            ),
            escaped(&look_style(&shown.look.text_within(Marks::default()))),
        );
        if let Some(label) = &shown.label {
            let label = escaped(label);
            out += &match shown.look.label_color {
                Some(color) => format!(
                    "<p><b><span style=\"color:{};\">{label}</span></b></p>\n",
                    TEXT_COLORS.printed(color).text()
                ),
                None => format!("<p><b>{label}</b></p>\n"),
            };
        }
        out + &self.children_of(callout) + "</div>\n"
    }

    fn footnotes(&self) -> String {
        let mut out = String::new();
        let notes = self.content.document.notes();
        for note in notes.map_or(&[][..], |notes| notes.children()) {
            let number = self.content.numbers.footnote(*note);
            let node = self.content.document.node(*note);
            if let Some((number, node)) = number.zip(node) {
                let _ = writeln!(
                    out,
                    "<li id=\"footnote-{number}\" value=\"{number}\">{}<a href=\"#footnote-mark-{number}\">\u{21A9}</a></li>",
                    self.children_of(node)
                );
            }
        }
        if out.is_empty() {
            return out;
        }
        format!("<hr>\n<ol>\n{out}</ol>\n")
    }
}

fn percent(value: Option<&Value>, [least, most]: [u64; 2]) -> Option<u64> {
    let percent = value.and_then(Value::as_u64)?;
    (percent > 0).then(|| percent.clamp(least, most))
}

fn paragraph_style(node: &Node) -> String {
    let mut style = match node.alignment().shown() {
        Alignment::Center => "text-align:center;",
        Alignment::End => "text-align:right;",
        Alignment::Justify => "text-align:justify;",
        Alignment::Start | Alignment::ExplicitStart => "",
    }
    .to_owned();
    let own = |name| node.attributes.get(name);
    let number = |name| own(name).and_then(Value::as_f64);
    for (property, name) in [
        ("margin-top", attribute::SPACE_BEFORE),
        ("margin-bottom", attribute::SPACE_AFTER),
        ("margin-inline-start", attribute::INDENT_START),
        ("margin-inline-end", attribute::INDENT_END),
        ("text-indent", attribute::FIRST_LINE_INDENT),
    ] {
        if let Some(points) = number(name) {
            let _ = write!(style, "{property}:{points}pt;");
        }
    }
    let rule = own(attribute::LINE_SPACING_MODE).and_then(Value::as_str);
    let rule = rule.and_then(LineSpacingRule::from_name);
    if let Some((rule, value)) = rule.zip(number(attribute::LINE_SPACING)) {
        style += &match rule {
            LineSpacingRule::Proportional => format!("line-height:{value};"),
            LineSpacingRule::AtLeast | LineSpacingRule::Exactly => {
                format!("line-height:{value}pt;")
            }
            LineSpacingRule::Leading => String::new(),
        };
    }
    if own(attribute::KEEP_WITH_NEXT).and_then(Value::as_bool) == Some(true) {
        style += "break-after:avoid;";
    }
    style
}

fn edge_style(look: &BoxLook) -> String {
    let color = look.edge_color.map(|color| TEXT_COLORS.printed(color));
    let color = color.map_or_else(|| "currentcolor".to_owned(), Rgb::text);
    match look.edge {
        BoxEdge::None => String::new(),
        BoxEdge::Start => format!("border-left:3pt solid {color};"),
        BoxEdge::Sides => {
            format!("border-left:3pt solid {color};border-right:3pt solid {color};")
        }
        BoxEdge::Box => format!("border:1pt solid {color};"),
    }
}

fn background_style(look: &BoxLook, is_own_color: bool) -> String {
    let softened = |channel: u8| {
        let distance = (255.0 - f64::from(channel)) * OWN_COLOR_STRENGTH;
        (255.0 - distance).round() as u8
    };
    let color = match look.background {
        None => return String::new(),
        Some(ColorChoice::Exact(color)) if is_own_color => Rgb {
            red: softened(color.red),
            green: softened(color.green),
            blue: softened(color.blue),
        },
        Some(color) => SHADING_COLORS.printed(color),
    };
    format!("background-color:{};", color.text())
}
