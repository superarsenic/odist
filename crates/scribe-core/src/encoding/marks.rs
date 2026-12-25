use super::fields::{Reader, Writer};
use super::{Read, Unreadable};
use crate::style::LOOK_NAMES;
use crate::{
    AnnotationMark, AnnotationRole, AnnotationSet, CharacterStyleRef, ColorChoice, Id,
    InlineObject, Look, MarkRun, Marks, Text,
};
use serde_json::Value;
use std::sync::Arc;

const TENTHS: u16 = 10;
const ROUNDING_ERROR: f64 = 1e-6;
const FORMATTING: &str = "the formatting";
const ANNOTATIONS: &str = "the annotations of a text";
const ROLES: [(AnnotationRole, &str); 4] = [
    (AnnotationRole::Range, "range"),
    (AnnotationRole::Insertion, "insertion"),
    (AnnotationRole::Deletion, "deletion"),
    (AnnotationRole::Formatting, "formatting"),
];

pub fn runs_value(runs: &[MarkRun]) -> Option<Value> {
    let is_plain = runs.iter().all(|run| run.marks == Marks::default());
    let runs = runs.iter().map(|run| {
        let writer = Writer::default().with("length", run.length);
        with_marks(writer, &run.marks).finish()
    });
    (!is_plain).then(|| runs.collect())
}

pub fn marks_value(marks: &Marks) -> Value {
    with_marks(Writer::default(), marks).finish()
}

fn with_marks(writer: Writer, marks: &Marks) -> Writer {
    let looks = LOOK_NAMES.iter();
    let looks: Vec<&str> = looks
        .filter(|(look, _)| marks.look.contains(*look))
        .map(|(_, name)| *name)
        .collect();
    let object = marks.object.as_ref().map(|object| {
        let data = Some(&object.data).filter(|data| !data.is_null());
        Writer::default()
            .with("type", &*object.kind)
            .with_some("data", data.cloned())
            .finish()
    });
    writer
        .with_some("marks", (!looks.is_empty()).then_some(looks))
        .with_some("font", marks.font.as_deref())
        .with_some("size", marks.size_tenths.map(size_value))
        .with_some("color", marks.color.map(ColorChoice::text))
        .with_some("highlight", marks.highlight.map(ColorChoice::text))
        .with_some("style", marks.style.map(CharacterStyleRef::name))
        .with_some("link", marks.link.as_deref())
        .with_some("language", marks.language.as_deref())
        .with_some("object", object)
        .with_some("annotations", annotations_value(&marks.annotations))
}

pub fn annotations_value(annotations: &AnnotationSet) -> Option<Value> {
    let name_of = |role| {
        let mut names = ROLES.iter();
        names
            .find(|(known, _)| *known == role)
            .map_or("", |(_, name)| name)
    };
    let marks = annotations.iter();
    let marks = marks.map(|mark| format!("{}:{}", name_of(mark.role), mark.annotation));
    (!annotations.is_empty()).then(|| marks.collect())
}

pub fn text_from(content: &str, runs: Option<Value>) -> Read<Text> {
    let runs = match runs {
        None => return Ok(Text::plain(content)),
        Some(runs) => runs_from(runs)?,
    };
    Text::from_runs(content, runs).ok_or_else(|| Unreadable::whole(FORMATTING))
}

pub(super) fn runs_from(value: Value) -> Read<Vec<MarkRun>> {
    let Value::Array(runs) = value else {
        return Err(Unreadable::whole(FORMATTING));
    };
    let read = |run| {
        let mut reader = Reader::of(run, FORMATTING)?;
        let length = reader.one("length", |length| {
            u32::try_from(length.as_u64()?)
                .ok()
                .filter(|length| *length > 0)
        })?;
        let marks = read_marks(&mut reader)?;
        reader.end()?;
        Ok(MarkRun { length, marks })
    };
    runs.into_iter().map(read).collect()
}

pub fn marks_from(value: Value) -> Read<Marks> {
    let mut reader = Reader::of(value, FORMATTING)?;
    let marks = read_marks(&mut reader)?;
    reader.end()?;
    Ok(marks)
}

fn read_marks(reader: &mut Reader) -> Read<Marks> {
    let shared = |text: Option<String>| text.map(Arc::from);
    Ok(Marks {
        look: reader.some("marks", look_from)?.unwrap_or_default(),
        font: shared(reader.text("font")?),
        size_tenths: reader.some("size", tenths_from)?,
        color: reader.named("color", ColorChoice::from_text)?,
        highlight: reader.named("highlight", ColorChoice::from_text)?,
        style: reader.named("style", CharacterStyleRef::from_name)?,
        link: shared(reader.text("link")?),
        language: shared(reader.text("language")?),
        object: reader.nested("object", object_from)?,
        annotations: reader.annotations("annotations")?,
    })
}

impl Reader {
    pub(super) fn annotations(&mut self, name: &str) -> Read<AnnotationSet> {
        let read = |value| annotations_from(Some(value));
        self.nested(name, read).map(Option::unwrap_or_default)
    }
}

fn size_value(tenths: u16) -> Value {
    if tenths.is_multiple_of(TENTHS) {
        (tenths / TENTHS).into()
    } else {
        (f64::from(tenths) / f64::from(TENTHS)).into()
    }
}

fn tenths_from(size: &Value) -> Option<u16> {
    let exact = size.as_f64()? * f64::from(TENTHS);
    let tenths = exact.round();
    let fits =
        (0.0..=f64::from(u16::MAX)).contains(&tenths) && (exact - tenths).abs() < ROUNDING_ERROR;
    fits.then_some(tenths as u16)
}

fn look_from(names: &Value) -> Option<Look> {
    let mut names = names.as_array()?.iter();
    names.try_fold(Look::default(), |look, name| {
        let name = name.as_str()?;
        let known = LOOK_NAMES.iter().find(|(_, known)| *known == name);
        let added = known?.0;
        let changed = look.with(added);
        (changed.without(added) == look).then_some(changed)
    })
}

fn object_from(value: Value) -> Read<Arc<InlineObject>> {
    let mut reader = Reader::of(value, "an object in the text")?;
    let kind = reader.one("type", |kind| kind.as_str().map(Arc::from))?;
    let data = reader.take("data").unwrap_or_default();
    reader.end()?;
    Ok(Arc::new(InlineObject { kind, data }))
}

pub fn annotations_from(value: Option<Value>) -> Read<AnnotationSet> {
    let marks = match value {
        None => return Ok(AnnotationSet::default()),
        Some(Value::Array(marks)) => marks,
        Some(_) => return Err(Unreadable::whole(ANNOTATIONS)),
    };
    let read = |mark: &Value| {
        let (role, annotation) = mark.as_str()?.split_once(':')?;
        let known = ROLES.iter().find(|(_, name)| *name == role)?;
        Some(AnnotationMark {
            annotation: Id::parse(annotation)?,
            role: known.0,
        })
    };
    let set: Option<AnnotationSet> = marks.iter().map(read).collect();
    set.filter(|set| set.len() == marks.len())
        .ok_or_else(|| Unreadable::whole(ANNOTATIONS))
}
