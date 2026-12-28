use super::Reader;
use super::format::{Line, ParagraphFormat, TextFormat};
use crate::ImportError;
use crate::office::tree::Element;
use odist_core::{Alignment, Look, Rgb, StyleRef};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Usual {
    pub font: Option<Arc<str>>,
    pub half_points: Option<i32>,
    pub color: Option<Rgb>,
    pub language: Option<Arc<str>>,
    pub look: Look,
    pub alignment: Alignment,
    pub before: i32,
    pub after: i32,
    pub line: Option<Line>,
    pub start: i32,
    pub end: i32,
    pub first_line: i32,
}

struct Most<T>(Vec<(T, usize)>);

impl<T> Default for Most<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: PartialEq + Default> Most<T> {
    fn add(&mut self, value: T, weight: usize) {
        match self.0.iter_mut().find(|(known, _)| *known == value) {
            Some((_, sum)) => *sum += weight,
            None => self.0.push((value, weight)),
        }
    }

    fn found(self) -> T {
        let mut best = (T::default(), 0);
        for entry in self.0 {
            if entry.1 > best.1 {
                best = entry;
            }
        }
        best.0
    }
}

#[derive(Default)]
struct Tally {
    font: Most<Option<Arc<str>>>,
    half_points: Most<Option<i32>>,
    color: Most<Option<Rgb>>,
    language: Most<Option<Arc<str>>>,
    look: Most<Look>,
    alignment: Most<Alignment>,
    before: Most<i32>,
    after: Most<i32>,
    line: Most<Option<Line>>,
    start: Most<i32>,
    end: Most<i32>,
    first_line: Most<i32>,
}

impl Tally {
    fn add_paragraph(&mut self, format: &ParagraphFormat, weight: usize) {
        self.alignment.add(format.shown_alignment(), weight);
        self.before.add(format.before.unwrap_or(0), weight);
        self.after.add(format.after.unwrap_or(0), weight);
        self.line.add(format.line, weight);
        self.start.add(format.start.unwrap_or(0), weight);
        self.end.add(format.end.unwrap_or(0), weight);
        self.first_line.add(format.first_line.unwrap_or(0), weight);
    }

    fn add_text(&mut self, format: &TextFormat, weight: usize) {
        self.font.add(format.font.clone(), weight);
        self.half_points.add(format.half_points, weight);
        self.color.add(format.color.flatten(), weight);
        self.language.add(format.language.clone(), weight);
        self.look.add(format.look(), weight);
    }

    fn usual(self, style: StyleRef) -> Usual {
        let is_body = style == StyleRef::Body;
        let alignment = self.alignment.found();
        Usual {
            font: self.font.found(),
            half_points: self.half_points.found(),
            color: self.color.found().filter(|_| !is_body),
            language: self.language.found(),
            look: if is_body {
                Look::default()
            } else {
                self.look.found()
            },
            alignment: match alignment {
                Alignment::Center | Alignment::End if is_body => Alignment::Start,
                alignment => alignment,
            },
            before: self.before.found(),
            after: self.after.found(),
            line: self.line.found(),
            start: self.start.found(),
            end: self.end.found(),
            first_line: self.first_line.found(),
        }
    }
}

impl<'a> Reader<'a> {
    pub fn find_usual(&mut self, body: &'a Element) -> Result<(), ImportError> {
        let mut tallies: HashMap<StyleRef, Tally> = HashMap::new();
        self.tally(body, false, &mut tallies)?;
        for notes in self.parts.notes.iter().flatten() {
            for note in notes.elements() {
                self.tally(note, true, &mut tallies)?;
            }
        }
        let usual = tallies.into_iter();
        self.usual = usual
            .map(|(style, tally)| (style, tally.usual(style)))
            .collect();
        Ok(())
    }

    fn tally(
        &self,
        around: &'a Element,
        is_in_note: bool,
        tallies: &mut HashMap<StyleRef, Tally>,
    ) -> Result<(), ImportError> {
        for child in around.elements() {
            self.budget.step()?;
            match &*child.name {
                "w:p" => {
                    let shape = self.shape_of(child, is_in_note);
                    let mut runs = Vec::new();
                    collect_runs(child, &mut runs);
                    let tally = tallies.entry(shape.style).or_default();
                    let mut length = 0;
                    for run in runs {
                        let letters: usize = run.all("w:t").map(|text| text.text().len()).sum();
                        if letters > 0 {
                            let text = self.text_format(run.child("w:rPr"), &shape);
                            tally.add_text(&text.shown, letters);
                            length += letters;
                        }
                    }
                    if length > 0 && shape.list.is_none() {
                        tally.add_paragraph(&shape.format, length);
                    }
                }
                "w:sdt" | "w:sdtContent" | "w:customXml" | "w:ins" | "w:moveTo" => {
                    self.tally(child, is_in_note, tallies)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn collect_runs<'a>(around: &'a Element, runs: &mut Vec<&'a Element>) {
    for child in around.elements() {
        match &*child.name {
            "w:r" => runs.push(child),
            "w:pPr" | "w:del" | "w:moveFrom" => {}
            _ => collect_runs(child, runs),
        }
    }
}
