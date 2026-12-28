use super::lists::Item;
use super::looks::Look;
use super::styles::Shape;
use super::{Remark, Translator};
use crate::ImportError;
use crate::image_path::without_percent_signs;
use crate::office::tree::{Child, Element};

const MOST_REPEATED_SPACES: usize = 200;

pub struct Line {
    pub content: Vec<Element>,
    pub shape: Shape,
    pub item: Option<Item>,
    pub heading: Option<u8>,
    pub has_kept: bool,
    pub follows_space: bool,
}

impl Default for Line {
    fn default() -> Self {
        Self {
            content: Vec::new(),
            shape: Shape::default(),
            item: None,
            heading: None,
            has_kept: false,
            follows_space: true,
        }
    }
}

#[derive(Clone, Default)]
pub struct Around {
    look: Look,
    link: Option<Element>,
}

fn spaces_in(element: &Element) -> usize {
    let count = element.number("text:c").unwrap_or(1);
    count.clamp(1, MOST_REPEATED_SPACES)
}

fn is_silent(name: &str) -> bool {
    matches!(
        name,
        "office:annotation"
            | "text:note"
            | "text:ruby-text"
            | "text:hidden-text"
            | "text:script"
            | "text:tracked-changes"
            | "svg:desc"
            | "svg:title"
            | "office:binary-data"
            | "office:event-listeners"
    )
}

pub fn plain_text(around: &Element) -> String {
    let mut text = String::new();
    add_plain_text(around, &mut text);
    text.trim_end().to_owned()
}

fn add_plain_text(around: &Element, text: &mut String) {
    for child in &around.children {
        match child {
            Child::Text(own) => add_collapsed(own, text),
            Child::Element(own) => match &*own.name {
                "text:s" => text.push_str(&" ".repeat(spaces_in(own))),
                "text:tab" => text.push('\t'),
                "text:line-break" => text.push('\n'),
                name if is_silent(name) => {}
                _ => add_plain_text(own, text),
            },
        }
    }
}

fn add_collapsed(own: &str, text: &mut String) {
    for letter in own.chars() {
        let is_space = matches!(letter, ' ' | '\t' | '\r' | '\n');
        if !is_space {
            text.push(letter);
        } else if !text.is_empty() && !text.ends_with([' ', '\n']) {
            text.push(' ');
        }
    }
}

impl<'a> Translator<'a> {
    pub fn read_inline(&mut self, parent: &'a Element, around: &Around) -> Result<(), ImportError> {
        for child in &parent.children {
            self.budget.step()?;
            match child {
                Child::Text(text) => self.add_text(text, around),
                Child::Element(element) => self.read_part(element, around)?,
            }
        }
        Ok(())
    }

    fn read_part(&mut self, part: &'a Element, around: &Around) -> Result<(), ImportError> {
        match &*part.name {
            "text:span" => {
                let style = part.attribute("text:style-name");
                let own = style.map(|style| self.styles.span(style, self.line.shape.size));
                let inside = Around {
                    look: around.look.beneath(&own.unwrap_or_default()),
                    link: around.link.clone(),
                };
                self.read_inline(part, &inside)?;
            }
            "text:a" | "draw:a" => {
                let inside = Around {
                    look: around.look.clone(),
                    link: self.link_to(part),
                };
                self.read_inline(part, &inside)?;
            }
            "text:s" => self.add_letters(&" ".repeat(spaces_in(part)), around),
            "text:tab" => self.add_run(Element::named("w:tab"), around),
            "text:line-break" => self.add_run(Element::named("w:br"), around),
            "text:bookmark"
            | "text:bookmark-start"
            | "text:reference-mark"
            | "text:reference-mark-start" => {
                if let Some(name) = part.attribute("text:name") {
                    self.add_bookmark(name);
                }
            }
            "text:change-start" | "text:change-end" | "text:change" => self.read_change(part)?,
            "text:note" => self.read_note(part, around)?,
            "text:note-ref" => self.refer_to_note(part, around),
            "office:annotation" => self.read_annotation(part),
            "office:annotation-end" => {
                let name = part.attribute("office:name").unwrap_or_default();
                if let Some(id) = self.comment_numbers.get(name) {
                    let end = Element::named("w:commentRangeEnd").with("w:id", id.to_string());
                    self.line.content.push(end);
                }
            }
            name if is_silent(name) => {}
            name if name.starts_with("draw:") => self.read_drawing(part, Some(around))?,
            _ => self.read_inline(part, around)?,
        }
        Ok(())
    }

    fn link_to(&mut self, part: &Element) -> Option<Element> {
        let address = part.attribute("xlink:href")?.trim();
        let link = Element::named("w:hyperlink");
        let Some(inside) = address.strip_prefix('#') else {
            let id = format!("link{}", self.next_id());
            self.relations.add(id.clone(), address, true);
            return Some(link.with("r:id", id));
        };
        let name = without_percent_signs(inside).unwrap_or_else(|| inside.to_owned());
        let name = match name.strip_suffix("|outline") {
            Some(heading) => super::blocks::outline_target(heading),
            None => name,
        };
        Some(link.with("w:anchor", name))
    }

    pub fn add_bookmark(&mut self, name: &str) {
        let id = self.next_id().to_string();
        for (element, name) in [("w:bookmarkStart", Some(name)), ("w:bookmarkEnd", None)] {
            let mut mark = Element::named(element).with("w:id", id.clone());
            if let Some(name) = name {
                mark = mark.with("w:name", name);
            }
            self.line.content.push(mark);
        }
    }

    fn add_text(&mut self, text: &str, around: &Around) {
        let mut shown = String::new();
        for letter in text.chars() {
            let is_space = matches!(letter, ' ' | '\t' | '\r' | '\n');
            if !is_space {
                shown.push(letter);
            } else if !self.line.follows_space {
                shown.push(' ');
            }
            self.line.follows_space = is_space;
        }
        if !shown.is_empty() {
            let is_after_space = self.line.follows_space;
            self.add_letters(&shown, around);
            self.line.follows_space = is_after_space;
        }
    }

    fn add_letters(&mut self, text: &str, around: &Around) {
        let text = Element::of_text("w:t", text).with("xml:space", "preserve");
        self.add_run(text, around);
    }

    pub fn add_run(&mut self, content: Element, around: &Around) {
        let base = &self.line.shape.text;
        let mut look = base.beneath(&around.look).into_element("w:rPr");
        if let Some((_, format)) = self.formats.last() {
            let former = base.clone().into_element("w:rPr");
            look.add(format.clone().holding(former));
        }
        let run = Element::named("w:r").holding(look).holding(content);
        self.add_wrapped(run, around);
    }

    fn add_wrapped(&mut self, mut part: Element, around: &Around) {
        if let Some(link) = &around.link {
            part = link.clone().holding(part);
        }
        if let Some((_, insertion)) = self.insertions.last() {
            part = insertion.clone().holding(part);
        }
        match &self.deletion {
            Some(deletion) => part = deletion.clone().holding(part),
            None => self.line.has_kept = true,
        }
        self.line.follows_space = false;
        self.line.content.push(part);
    }

    fn read_note(&mut self, note: &'a Element, around: &Around) -> Result<(), ImportError> {
        let is_endnote = note.attribute("text:note-class") == Some("endnote");
        let kind = usize::from(is_endnote);
        let id = self.next_id();
        let named = note.attribute("text:id").or(note.attribute("xml:id"));
        if let Some(name) = named {
            self.note_numbers.insert(name, id);
        }
        let mut written = Element::named("w:note").with("w:id", id.to_string());
        if let Some(body) = note.child("text:note-body") {
            let deletion = self.deletion.take();
            let insertions = std::mem::take(&mut self.insertions);
            for block in self.contents_of(body)? {
                written.add(block);
            }
            self.insertions = insertions;
            self.deletion = deletion;
        }
        if let Some(notes) = self.notes.get_mut(kind) {
            notes.add(written);
        }
        let name = if is_endnote {
            "w:endnoteReference"
        } else {
            "w:footnoteReference"
        };
        let mark = |name: &str| Element::named(name).with("w:id", format!("note{id}"));
        let start = mark("w:bookmarkStart").with("w:name", format!("note{id}|note"));
        self.line.content.push(start);
        self.add_run(Element::named(name).with("w:id", id.to_string()), around);
        self.line.content.push(mark("w:bookmarkEnd"));
        Ok(())
    }

    fn refer_to_note(&mut self, reference: &Element, around: &Around) {
        let name = reference.attribute("text:ref-name").unwrap_or_default();
        match self.note_numbers.get(name) {
            Some(id) => {
                let field = Element::named("w:fldSimple")
                    .with("w:instr", format!("NOTEREF \"note{id}|note\""));
                self.add_wrapped(field, around);
            }
            None => self.add_text(&reference.text(), around),
        }
    }

    fn read_annotation(&mut self, annotation: &'a Element) {
        let id = self.next_id();
        let text = |name| {
            annotation
                .child(name)
                .map(Element::text)
                .unwrap_or_default()
        };
        let mut comment = Element::named("w:comment")
            .with("w:id", id.to_string())
            .with("w:author", text("dc:creator"))
            .with("w:date", text("dc:date"));
        let mut lines = Vec::new();
        collect_lines(annotation, &mut lines);
        for line in lines {
            let run = Element::named("w:r").holding(Element::of_text("w:t", line));
            let paragraph = Element::named("w:p").with("w14:paraId", id.to_string());
            comment.add(paragraph.holding(run));
        }
        self.comments.add(comment);
        let either = |names: [&str; 2]| {
            let mut found = names.iter().filter_map(|name| annotation.attribute(name));
            found.next()
        };
        let name = annotation.attribute("office:name");
        self.remarks.push(Remark {
            id,
            name: name.unwrap_or_default().to_owned(),
            parent: either(["loext:parent-name", "office:parent-name"]).map(str::to_owned),
            is_resolved: either(["loext:resolved", "office:resolved"]) == Some("true"),
        });
        let ended = name.filter(|name| self.ends.contains(name));
        let mark = if let Some(name) = ended {
            self.comment_numbers.insert(name, id);
            Element::named("w:commentRangeStart").with("w:id", id.to_string())
        } else {
            let mark = Element::named("w:commentReference").with("w:id", id.to_string());
            Element::named("w:r").holding(mark)
        };
        self.line.content.push(mark);
    }
}

fn collect_lines(around: &Element, lines: &mut Vec<String>) {
    for child in around.elements() {
        match &*child.name {
            "text:p" | "text:h" => lines.push(plain_text(child)),
            _ => collect_lines(child, lines),
        }
    }
}
