use super::fields::{Fields, Problem, Read};
use super::names::look_from_name;
use scribe_core::{CharacterStyleRef, ColorChoice, InlineObject, Look, MarkRun, Marks, Text};
use serde_json::Value;
use std::sync::Arc;

const PROBLEM: Problem = "its formatting cannot be read";
const MISMATCH: Problem = "its formatting does not match its text";
const TENTHS: f64 = 10.0;
const ROUNDING_ERROR: f64 = 1e-6;

pub fn read_text(
    content: &str,
    runs: Option<Vec<Value>>,
    read_marks: impl Fn(&mut Fields) -> Read<Marks>,
) -> Read<Text> {
    let Some(runs) = runs else {
        return Ok(Text::plain(content));
    };
    let runs: Read<Vec<MarkRun>> = runs
        .into_iter()
        .map(|run| read_run(run, &read_marks))
        .collect();
    Text::from_runs(content, runs?).ok_or(MISMATCH)
}

fn read_run(run: Value, read_marks: impl Fn(&mut Fields) -> Read<Marks>) -> Read<MarkRun> {
    let mut fields = Fields::of(run).ok_or(PROBLEM)?;
    let length = fields.take("length").as_ref().and_then(Value::as_u64);
    let length = length.and_then(|length| u32::try_from(length).ok());
    let length = length.filter(|length| *length > 0).ok_or(PROBLEM)?;
    let marks = read_marks(&mut fields)?;
    fields.end()?;
    Ok(MarkRun { length, marks })
}

pub fn read_marks(fields: &mut Fields) -> Read<Marks> {
    let shared = |text: Option<String>| text.map(Arc::from);
    Ok(Marks {
        look: read_look(fields)?,
        font: shared(fields.text("font", PROBLEM)?),
        size_tenths: fields.take("size").map(|size| tenths(&size)).transpose()?,
        color: fields.named("color", ColorChoice::from_text, PROBLEM)?,
        highlight: fields.named("highlight", ColorChoice::from_text, PROBLEM)?,
        style: fields.named("style", CharacterStyleRef::from_name, PROBLEM)?,
        link: shared(fields.text("link", PROBLEM)?),
        language: shared(fields.text("language", PROBLEM)?),
        object: fields.take("object").map(read_object).transpose()?,
        annotations: fields.annotations()?,
    })
}

fn read_look(fields: &mut Fields) -> Read<Look> {
    let names = fields.list("marks", PROBLEM)?.unwrap_or_default();
    names.iter().try_fold(Look::default(), |look, name| {
        let added = name.as_str().and_then(look_from_name).ok_or(PROBLEM)?;
        let changed = look.with(added);
        if changed.without(added) == look {
            Ok(changed)
        } else {
            Err(PROBLEM)
        }
    })
}

fn tenths(size: &Value) -> Read<u16> {
    let exact = size.as_f64().ok_or(PROBLEM)? * TENTHS;
    let tenths = exact.round();
    let fits =
        (0.0..=f64::from(u16::MAX)).contains(&tenths) && (exact - tenths).abs() < ROUNDING_ERROR;
    if fits {
        Ok(tenths as u16)
    } else {
        Err(PROBLEM)
    }
}

fn read_object(object: Value) -> Read<Arc<InlineObject>> {
    let mut fields = Fields::of(object).ok_or(PROBLEM)?;
    let kind = fields.text("type", PROBLEM)?.ok_or(PROBLEM)?;
    let data = fields.take("data").unwrap_or_default();
    fields.end()?;
    Ok(Arc::new(InlineObject {
        kind: kind.into(),
        data,
    }))
}
