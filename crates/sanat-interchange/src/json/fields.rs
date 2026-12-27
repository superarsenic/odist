use sanat_core::{Attributes, Id};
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

    pub fn end(self) -> Read<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err("it has a field that this build does not know")
        }
    }
}
