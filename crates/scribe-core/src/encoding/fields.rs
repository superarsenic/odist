use super::{Read, Unreadable};
use crate::{Attributes, Id};
use serde_json::{Map, Value};

#[derive(Default)]
pub(super) struct Writer(Map<String, Value>);

impl Writer {
    pub(super) fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.0.insert(name.to_owned(), value.into());
        self
    }

    pub(super) fn with_some(self, name: &str, value: Option<impl Into<Value>>) -> Self {
        match value {
            Some(value) => self.with(name, value),
            None => self,
        }
    }

    pub(super) fn with_id(self, name: &str, id: Id) -> Self {
        self.with(name, id.to_string())
    }

    pub(super) fn with_attributes(self, name: &str, attributes: &Attributes) -> Self {
        let entries = attributes.iter();
        let object: Map<String, Value> = entries
            .map(|(name, value)| (name.to_owned(), value.clone()))
            .collect();
        self.with_some(name, (!object.is_empty()).then_some(object))
    }

    pub(super) fn finish(self) -> Value {
        Value::Object(self.0)
    }
}

pub(super) struct Reader {
    entries: Map<String, Value>,
    what: &'static str,
}

impl Reader {
    pub(super) fn of(value: Value, what: &'static str) -> Read<Self> {
        match value {
            Value::Object(entries) => Ok(Self { entries, what }),
            _ => Err(Unreadable::whole(what)),
        }
    }

    pub(super) fn damaged(&self, name: &str) -> Unreadable {
        Unreadable::field(self.what, name)
    }

    pub(super) fn within<T>(&self, name: &str, read: Read<T>) -> Read<T> {
        read.map_err(|error| error.inside(self.what, name))
    }

    pub(super) fn nested<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(Value) -> Read<T>,
    ) -> Read<Option<T>> {
        let read = self.take(name).map(read).transpose();
        self.within(name, read)
    }

    pub(super) fn needed<T>(&mut self, name: &str, read: impl FnOnce(Value) -> Read<T>) -> Read<T> {
        self.nested(name, read)?.ok_or_else(|| self.damaged(name))
    }

    pub(super) fn take(&mut self, name: &str) -> Option<Value> {
        self.entries.swap_remove(name)
    }

    pub(super) fn some<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(&Value) -> Option<T>,
    ) -> Read<Option<T>> {
        let value = self.take(name);
        let read = value.map(|value| read(&value).ok_or_else(|| self.damaged(name)));
        read.transpose()
    }

    pub(super) fn one<T>(&mut self, name: &str, read: impl FnOnce(&Value) -> Option<T>) -> Read<T> {
        self.some(name, read)?.ok_or_else(|| self.damaged(name))
    }

    pub(super) fn text(&mut self, name: &str) -> Read<Option<String>> {
        self.some(name, |value| value.as_str().map(str::to_owned))
    }

    pub(super) fn named<T>(
        &mut self,
        name: &str,
        from_name: impl FnOnce(&str) -> Option<T>,
    ) -> Read<Option<T>> {
        self.some(name, |value| from_name(value.as_str()?))
    }

    pub(super) fn some_id(&mut self, name: &str) -> Read<Option<Id>> {
        self.named(name, Id::parse)
    }

    pub(super) fn id(&mut self, name: &str) -> Read<Id> {
        self.some_id(name)?.ok_or_else(|| self.damaged(name))
    }

    pub(super) fn attributes(&mut self, name: &str) -> Read<Attributes> {
        match self.take(name) {
            None => Ok(Attributes::default()),
            Some(Value::Object(entries)) => Ok(entries.into_iter().collect()),
            Some(_) => Err(self.damaged(name)),
        }
    }

    pub(super) fn end(self) -> Read<()> {
        match self.entries.keys().next() {
            Some(name) => Err(Unreadable::unknown_field(self.what, name)),
            None => Ok(()),
        }
    }
}
