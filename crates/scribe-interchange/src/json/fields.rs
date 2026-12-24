use super::names::role_from_name;
use scribe_core::{AnnotationMark, AnnotationSet, Attributes, Id};
use serde_json::{Map, Value};

pub type Problem = &'static str;
pub type Read<T> = Result<T, Problem>;

pub struct Fields(Map<String, Value>);

impl Fields {
    pub fn of(value: Value) -> Option<Self> {
        match value {
            Value::Object(entries) => Some(Self(entries)),
            _ => None,
        }
    }

    pub fn without_nulls(value: Value) -> Option<Self> {
        let mut fields = Self::of(value)?;
        fields.0.retain(|_, value| !value.is_null());
        Some(fields)
    }

    pub fn take(&mut self, name: &str) -> Option<Value> {
        self.0.swap_remove(name)
    }

    pub fn text(&mut self, name: &str, problem: Problem) -> Read<Option<String>> {
        match self.take(name) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text)),
            Some(_) => Err(problem),
        }
    }

    pub fn named<T>(
        &mut self,
        name: &str,
        from_name: impl Fn(&str) -> Option<T>,
        problem: Problem,
    ) -> Read<Option<T>> {
        let text = self.text(name, problem)?;
        text.map(|text| from_name(&text).ok_or(problem)).transpose()
    }

    pub fn id(&mut self, name: &str, problem: Problem) -> Read<Option<Id>> {
        self.named(name, Id::parse, problem)
    }

    pub fn list(&mut self, name: &str, problem: Problem) -> Read<Option<Vec<Value>>> {
        match self.take(name) {
            None => Ok(None),
            Some(Value::Array(values)) => Ok(Some(values)),
            Some(_) => Err(problem),
        }
    }

    pub fn attributes(&mut self, name: &str, problem: Problem) -> Read<Attributes> {
        match self.take(name) {
            None => Ok(Attributes::default()),
            Some(Value::Object(entries)) => Ok(entries.into_iter().collect()),
            Some(_) => Err(problem),
        }
    }

    pub fn annotations(&mut self) -> Read<AnnotationSet> {
        const PROBLEM: Problem = "its annotations cannot be read";
        let names = self.list("annotations", PROBLEM)?.unwrap_or_default();
        let marks: Option<Vec<AnnotationMark>> = names.iter().map(annotation_mark).collect();
        let marks = marks.ok_or(PROBLEM)?;
        let count = marks.len();
        let set: AnnotationSet = marks.into_iter().collect();
        if set.len() == count {
            Ok(set)
        } else {
            Err(PROBLEM)
        }
    }

    pub fn end(self) -> Read<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err("it has a field that this build does not know")
        }
    }

    pub fn into_entries(self) -> Map<String, Value> {
        self.0
    }
}

fn annotation_mark(name: &Value) -> Option<AnnotationMark> {
    let (role, annotation) = name.as_str()?.split_once(':')?;
    Some(AnnotationMark {
        annotation: Id::parse(annotation)?,
        role: role_from_name(role)?,
    })
}
