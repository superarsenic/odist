use super::format::TextFormat;
use super::lists::is_checked_box;
use super::pictures::Placed;
use super::{LINK_TO_BOOKMARK, Place, Reader, RunFormat, Shape};
use crate::ImportError;
use crate::html::choice_of;
use crate::link::external;
use crate::office::tree::Element;
use crate::print_colors::{HIGHLIGHT_COLORS, TEXT_COLORS};
use odist_core::{
    AnnotationMark, AnnotationRole, AnnotationSet, Id, InlineObject, LINE_BREAK, Look, MarkRun,
    Marks, Node, OBJECT_CHARACTER, Text, attribute,
};
use std::sync::Arc;

const HARD_HYPHEN: char = '\u{2011}';
const SOFT_HYPHEN: char = '\u{AD}';
const CHECKED: [char; 4] = ['\u{2611}', '\u{2612}', '\u{F0FE}', '\u{F0FD}'];

#[derive(Default)]
pub struct Line {
    pub content: String,
    pub length: u32,
    pub runs: Vec<MarkRun>,
    pub pictures: Vec<Placed>,
}

impl Line {
    fn push(&mut self, letter: char, marks: &Marks) {
        self.content.push(letter);
        self.length += 1;
        match self.runs.last_mut() {
            Some(last) if last.marks == *marks => last.length += 1,
            _ => self.runs.push(MarkRun {
                length: 1,
                marks: marks.clone(),
            }),
        }
    }

    pub fn is_blank(&self) -> bool {
        self.content.chars().all(char::is_whitespace)
    }

    pub fn into_text(self) -> Text {
        Text::from_runs(&self.content, self.runs).unwrap_or_default()
    }
}

pub struct Field {
    code: String,
    has_result: bool,
    meaning: Meaning,
}

#[derive(Clone, PartialEq)]
enum Meaning {
    Plain,
    Link(Arc<str>),
    Contents,
    Note(Id),
}

pub struct Around<'p, 'a> {
    pub shape: &'p Shape<'a>,
    pub place: &'p Place,
}

impl<'a> Reader<'a> {
    pub fn is_in_contents(&self) -> bool {
        self.fields
            .iter()
            .any(|field| field.meaning == Meaning::Contents)
    }

    fn is_silent(&self) -> bool {
        self.fields.iter().any(|field| {
            !field.has_result || matches!(field.meaning, Meaning::Contents | Meaning::Note(_))
        })
    }

    pub fn read_inline(
        &mut self,
        parent: &'a Element,
        around: &Around<'_, 'a>,
        link: Option<&Arc<str>>,
    ) -> Result<(), ImportError> {
        for child in parent.elements() {
            self.budget.step()?;
            match &*child.name {
                "w:r" => self.read_run(child, around, link)?,
                "w:hyperlink" => {
                    let own = self.link_of(child, around.place);
                    self.read_inline(child, around, own.as_ref().or(link))?;
                }
                "w:ins" | "w:moveTo" | "w:del" | "w:moveFrom" => {
                    let role = if matches!(&*child.name, "w:ins" | "w:moveTo") {
                        AnnotationRole::Insertion
                    } else {
                        AnnotationRole::Deletion
                    };
                    let mark = self.changes.mark(child, role, None);
                    self.changes.open.push(mark);
                    self.read_inline(child, around, link)?;
                    self.changes.open.pop();
                }
                "w:fldSimple" => {
                    let code = child.attribute("w:instr").unwrap_or_default();
                    self.fields.push(Field {
                        code: code.to_owned(),
                        has_result: false,
                        meaning: Meaning::Plain,
                    });
                    self.begin_result(around);
                    self.read_inline(child, around, link)?;
                    self.fields.pop();
                }
                "w:sdt" => {
                    let checkbox = is_checked_box(child);
                    if checkbox.is_some() && self.line.is_blank() && self.task.is_none() {
                        self.task = checkbox;
                        self.skips_space = true;
                    } else if let Some(content) = child.child("w:sdtContent") {
                        self.read_inline(content, around, link)?;
                    }
                }
                "w:smartTag" | "w:customXml" | "w:bdo" | "w:dir" => {
                    self.read_inline(child, around, link)?;
                }
                "m:oMath" | "m:oMathPara" => {
                    let mut formula = String::new();
                    add_formula(child, &mut formula);
                    let format = self.text_format(None, around.shape);
                    let marks = self.marks_of(&format, around, link);
                    self.add_text(&formula, &marks);
                }
                _ => self.read_mark(child),
            }
        }
        Ok(())
    }

    pub fn read_mark(&mut self, element: &Element) {
        let id = element.attribute("w:id").unwrap_or_default();
        match &*element.name {
            "w:bookmarkStart" => {
                if let Some(name) = element.attribute("w:name") {
                    self.pending_bookmarks.push(name.to_owned());
                    self.open_bookmarks.insert(id.to_owned(), name.to_owned());
                }
            }
            "w:bookmarkEnd" => {
                self.open_bookmarks.remove(id);
            }
            "w:commentRangeStart" => {
                if let Some(comment) = self.remarks.thread(id) {
                    self.open_comments.push(comment);
                }
            }
            "w:commentRangeEnd" => {
                if let Some(comment) = self.remarks.thread(id) {
                    self.open_comments.retain(|open| *open != comment);
                    self.place_comment(comment);
                }
            }
            _ => {}
        }
    }

    fn place_comment(&mut self, comment: Id) {
        if self.placed_comments.contains(&comment) || self.open_comments.contains(&comment) {
            return;
        }
        let mark = AnnotationMark {
            annotation: comment,
            role: AnnotationRole::Range,
        };
        match self.line.runs.last_mut() {
            Some(run) => {
                run.marks.annotations = run.marks.annotations.with(mark);
                self.placed_comments.insert(comment);
            }
            None if !self.loose_comments.contains(&comment) => self.loose_comments.push(comment),
            None => {}
        }
    }

    fn link_of(&self, element: &Element, place: &Place) -> Option<Arc<str>> {
        let relations = self.parts.relations.get(place.relations)?;
        let relation = element.attribute("r:id").and_then(|id| relations.get(id));
        let relation = relation.filter(|relation| relation.is_external);
        if let Some(relation) = relation {
            let anchor = element.attribute("w:anchor");
            let anchor = anchor.filter(|_| !relation.target.contains('#'));
            let anchor = anchor
                .map(|anchor| format!("#{anchor}"))
                .unwrap_or_default();
            return external(&format!("{}{anchor}", relation.target));
        }
        let anchor = element.attribute("w:anchor")?;
        Some(format!("{LINK_TO_BOOKMARK}{anchor}").into())
    }

    fn begin_result(&mut self, around: &Around) {
        let Some(field) = self.fields.last_mut().filter(|field| !field.has_result) else {
            return;
        };
        field.has_result = true;
        let words = words_of(&field.code);
        let kind = words.first().map(|word| word.to_uppercase());
        let mut place = None;
        let mut anchor = None;
        let mut rest = words.iter().skip(1);
        while let Some(word) = rest.next() {
            match word.as_str() {
                "\\l" => anchor = rest.next(),
                "\\o" | "\\t" => {
                    rest.next();
                }
                word if word.starts_with('\\') => {}
                _ => place = place.or(Some(word)),
            }
        }
        match kind.as_deref() {
            Some("HYPERLINK") => {
                let address = place.map(|place| match anchor {
                    Some(anchor) if !place.contains('#') => format!("{place}#{anchor}"),
                    _ => place.clone(),
                });
                let link = address.and_then(|address| external(&address));
                let inside = || Some(format!("{LINK_TO_BOOKMARK}{}", anchor?).into());
                if let Some(link) = link.or_else(|| inside().filter(|_| place.is_none())) {
                    field.meaning = Meaning::Link(link);
                }
            }
            Some("NOTEREF") => {
                let note = place
                    .and_then(|place| self.note_bookmarks.get(place))
                    .copied();
                let Some(note) = note.filter(|_| !around.place.is_in_note) else {
                    return;
                };
                field.meaning = Meaning::Note(note);
                let object = InlineObject::footnote_mark(note);
                self.fields.pop();
                self.add_object(object, &Marks::default());
                self.fields.push(Field {
                    code: String::new(),
                    has_result: true,
                    meaning: Meaning::Note(note),
                });
            }
            Some("TOC") => {
                let has = |wanted: &str| words.iter().any(|word| word.eq_ignore_ascii_case(wanted));
                if has("\\c") || has("\\a") || !around.place.may_hold_contents() {
                    return;
                }
                let levels = words.iter().position(|word| word == "\\o");
                let levels = levels.and_then(|at| words.get(at + 1));
                let deepest = levels.and_then(|levels| levels.rsplit('-').next()?.parse().ok());
                let has_no_pages = has("\\n");
                field.meaning = Meaning::Contents;
                self.contents = Some(contents_node(deepest, !has_no_pages));
            }
            _ => {}
        }
    }

    fn read_run(
        &mut self,
        run: &'a Element,
        around: &Around<'_, 'a>,
        link: Option<&Arc<str>>,
    ) -> Result<(), ImportError> {
        let properties = run.child("w:rPr");
        let format = self.text_format(properties, around.shape);
        let is_hidden = format.shown.is_hidden == Some(true);
        let mut marks = self.marks_of(&format, around, link);
        if let Some(change) = properties.and_then(|all| all.child("w:rPrChange")) {
            let former = self.text_format(change.child("w:rPr"), around.shape);
            let former = self.marks_of(&former, around, None).look_only();
            if former != marks.look_only() {
                let mark = self
                    .changes
                    .mark(change, AnnotationRole::Formatting, Some(former));
                marks.annotations = marks.annotations.with(mark);
            }
        }
        for child in run.elements() {
            match &*child.name {
                "w:fldChar" => match child.attribute("w:fldCharType") {
                    Some("begin") => self.fields.push(Field {
                        code: String::new(),
                        has_result: false,
                        meaning: Meaning::Plain,
                    }),
                    Some("separate") => self.begin_result(around),
                    Some("end") => {
                        self.begin_result(around);
                        self.fields.pop();
                    }
                    _ => {}
                },
                "w:instrText" => {
                    if let Some(field) = self.fields.last_mut().filter(|field| !field.has_result) {
                        field.code += &child.text();
                    }
                }
                _ if is_hidden => {}
                name => self.read_content(name, child, around, &marks)?,
            }
        }
        Ok(())
    }

    fn read_content(
        &mut self,
        name: &str,
        child: &'a Element,
        around: &Around<'_, 'a>,
        marks: &Marks,
    ) -> Result<(), ImportError> {
        match name {
            "w:t" | "w:delText" => {
                let text = child.text();
                if child.attribute("xml:space") == Some("preserve") {
                    self.add_text(&text, marks);
                } else {
                    self.add_text(text.trim_matches([' ', '\t', '\r', '\n']), marks);
                }
            }
            "w:tab" | "w:ptab" => self.add_text("\t", marks),
            "w:br" if child.attribute("w:type") == Some("page") => {
                if !self.is_silent() && around.place.parent.is_none() {
                    self.break_page(around);
                }
            }
            "w:br" if child.attribute("w:type") == Some("column") => {}
            "w:br" | "w:cr" => self.add_text(LINE_BREAK.encode_utf8(&mut [0; 4]), marks),
            "w:noBreakHyphen" => self.add_text(HARD_HYPHEN.encode_utf8(&mut [0; 4]), marks),
            "w:softHyphen" => self.add_text(SOFT_HYPHEN.encode_utf8(&mut [0; 4]), marks),
            "w:sym" => {
                let code = child.attribute("w:char");
                let code = code.and_then(|code| u32::from_str_radix(code, 16).ok());
                let font = child.attribute("w:font").map(Arc::from);
                let marks = Marks {
                    font: font.or_else(|| marks.font.clone()),
                    ..marks.clone()
                };
                if let Some(letter) = code.and_then(char::from_u32) {
                    self.add_text(letter.encode_utf8(&mut [0; 4]), &marks);
                }
            }
            "w:footnoteReference" | "w:endnoteReference" => {
                let kind = usize::from(name == "w:endnoteReference");
                self.mark_note(kind, child, around);
            }
            "w:footnoteRef" | "w:endnoteRef" => self.skips_space = true,
            "w:commentReference" => {
                let id = child.attribute("w:id").unwrap_or_default();
                if let Some(comment) = self.remarks.thread(id) {
                    self.place_comment(comment);
                }
            }
            "w:drawing" | "w:pict" | "w:object" => {
                if !self.is_silent() {
                    self.read_drawing(child, around, marks);
                }
            }
            "mc:AlternateContent" => {
                let shown = child
                    .child("mc:Choice")
                    .filter(|choice| has_drawing(choice));
                let shown = shown.or_else(|| child.child("mc:Fallback"));
                for inside in shown.into_iter().flat_map(Element::elements) {
                    self.read_content(&inside.name, inside, around, marks)?;
                }
            }
            "w:ruby" => {
                if let Some(base) = child.child("w:rubyBase") {
                    self.read_inline(base, around, marks.link.as_ref())?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn mark_note(&mut self, kind: usize, reference: &Element, around: &Around) {
        let Some(number) = reference.attribute("w:id") else {
            return;
        };
        if around.place.is_in_note || self.is_silent() {
            return;
        }
        let known = self
            .notes
            .iter()
            .find(|noted| noted.kind == kind && noted.number == number);
        let id = known.map_or_else(Id::generate, |noted| noted.id);
        if known.is_none() {
            self.notes.push(super::Noted {
                id,
                kind,
                number: number.to_owned(),
            });
        }
        for name in self.open_bookmarks.values() {
            self.note_bookmarks.insert(name.clone(), id);
        }
        self.add_object(InlineObject::footnote_mark(id), &Marks::default());
    }

    pub fn add_object(&mut self, object: InlineObject, marks: &Marks) {
        let marks = Marks {
            object: Some(Arc::new(object)),
            ..marks.clone()
        };
        let marks = self.annotated(&marks);
        self.line.push(OBJECT_CHARACTER, &marks);
        self.skips_space = false;
    }

    fn annotated(&mut self, marks: &Marks) -> Marks {
        if self.changes.open.is_empty() && marks.annotations.is_empty() {
            self.changes.pause();
        }
        let mut found: Vec<AnnotationMark> = marks.annotations.iter().copied().collect();
        found.extend(self.changes.open.iter().copied());
        let loose = std::mem::take(&mut self.loose_comments);
        for comment in self.open_comments.iter().copied().chain(loose) {
            self.placed_comments.insert(comment);
            found.push(AnnotationMark {
                annotation: comment,
                role: AnnotationRole::Range,
            });
        }
        Marks {
            annotations: found.into_iter().collect::<AnnotationSet>(),
            ..marks.clone()
        }
    }

    pub fn add_text(&mut self, text: &str, marks: &Marks) {
        if text.is_empty() || self.is_silent() {
            return;
        }
        let link = self
            .fields
            .iter()
            .rev()
            .find_map(|field| match &field.meaning {
                Meaning::Link(link) => Some(link.clone()),
                _ => None,
            });
        let marks = Marks {
            link: link.or_else(|| marks.link.clone()),
            ..marks.clone()
        };
        let marks = if marks.link.is_some() {
            Marks {
                look: marks.look.without(Look::UNDERLINE),
                color: None,
                ..marks
            }
        } else {
            marks
        };
        let marks = self.annotated(&marks);
        for letter in text.chars() {
            let letter = match letter {
                '\n' | '\r' | '\u{2029}' => ' ',
                OBJECT_CHARACTER => continue,
                letter if letter.is_control() && letter != '\t' => continue,
                letter => letter,
            };
            let is_space = matches!(letter, ' ' | '\t');
            if std::mem::take(&mut self.skips_space) && is_space {
                continue;
            }
            self.line.push(letter, &marks);
        }
    }

    pub fn marks_of(&self, format: &RunFormat, around: &Around, link: Option<&Arc<str>>) -> Marks {
        let RunFormat { shown, style } = format;
        let usual = self.usual.get(&around.shape.style);
        let look = self.sheet.resolved().paragraph(around.shape.style);
        let place = around.place;
        let font = shown.font.as_ref().filter(|font| {
            let is_usual = usual.is_some_and(|usual| usual.font.as_ref() == Some(*font));
            !is_usual && look.font_family != **font && place.boxed.font.as_ref() != Some(*font)
        });
        let size = shown.half_points.filter(|halves| {
            let is_usual = usual.is_some_and(|usual| usual.half_points == Some(*halves));
            !is_usual && (look.font_size * 2.0 - f64::from(*halves)).abs() > 0.5
        });
        let size = size.and_then(|halves| u16::try_from(halves * 5).ok());
        let color = shown.color.flatten();
        let color = color.filter(|color| {
            usual.is_none_or(|usual| usual.color != Some(*color)) && place.color != Some(*color)
        });
        let color = color.and_then(|color| choice_of(color, &TEXT_COLORS));
        let language = shown.language.as_ref().filter(|language| {
            usual.is_none_or(|usual| usual.language.as_ref() != Some(*language))
        });
        let highlight = shown.background.flatten();
        let hidden_look = usual.map(|usual| usual.look).unwrap_or_default();
        Marks {
            look: (shown.look() | place.look)
                .without(hidden_look)
                .without(place.boxed.look),
            font: font.cloned(),
            size_tenths: size.filter(|size| place.boxed.size_tenths != Some(*size)),
            color: color.filter(|color| place.boxed.color != Some(*color)),
            highlight: highlight.and_then(|color| choice_of(color, &HIGHLIGHT_COLORS)),
            style: *style,
            link: link.cloned(),
            language: language.cloned(),
            ..Marks::default()
        }
    }

    pub fn take_checkbox(&mut self) -> Option<bool> {
        self.task.take()
    }
}

pub fn contents_node(levels: Option<u8>, shows_pages: bool) -> Node {
    let node = Node::contents();
    let levels = levels.map(|levels| levels.clamp(1, odist_core::MAX_HEADING_LEVEL));
    let attributes = node
        .attributes
        .with(attribute::CONTENTS_LEVELS, levels.map(Into::into));
    let pages = (!shows_pages).then(|| false.into());
    Node {
        attributes: attributes.with(attribute::CONTENTS_PAGE_NUMBERS, pages),
        ..node
    }
}

pub fn checkbox_in(label: &str) -> Option<bool> {
    let mut letters = label.chars();
    let letter = letters.next().filter(|_| letters.next().is_none())?;
    if CHECKED.contains(&letter) {
        return Some(true);
    }
    matches!(letter, '\u{2610}' | '\u{F0A8}' | '\u{F06F}' | '\u{F071}').then_some(false)
}

fn has_drawing(choice: &Element) -> bool {
    let is_known =
        |element: &Element| matches!(&*element.name, "a:blip" | "w:txbxContent" | "v:imagedata");
    choice.first_within(&is_known).is_some()
}

fn add_formula(around: &Element, out: &mut String) {
    for child in around.elements() {
        if &*child.name == "m:t" {
            out.push_str(&child.text());
        } else {
            add_formula(child, out);
        }
    }
}

fn words_of(code: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut is_quoted = false;
    let mut letters = code.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' if is_quoted => word.extend(letters.next()),
            '"' | '“' | '”' => {
                if is_quoted {
                    words.push(std::mem::take(&mut word));
                }
                is_quoted = !is_quoted;
            }
            letter if letter.is_whitespace() && !is_quoted => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            letter => word.push(letter),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

pub fn is_tiny(format: &TextFormat) -> bool {
    format.half_points.is_some_and(|halves| halves <= 8)
}

#[cfg(test)]
mod tests {
    use super::{checkbox_in, words_of};

    #[test]
    fn field_codes_are_split_into_words() {
        assert_eq!(
            words_of(r#" HYPERLINK "C:\\a b" \l "here" "#),
            ["HYPERLINK", r"C:\a b", "\\l", "here"]
        );
        assert_eq!(
            words_of("TOC \\o \"1-3\" \\h"),
            ["TOC", "\\o", "1-3", "\\h"]
        );
        assert!(words_of(" ").is_empty());
    }

    #[test]
    fn only_a_single_box_is_a_checkbox() {
        assert_eq!(checkbox_in("☐"), Some(false));
        assert_eq!(checkbox_in("☒"), Some(true));
        assert_eq!(checkbox_in("•"), None);
        assert_eq!(checkbox_in("☐☐"), None);
    }
}
