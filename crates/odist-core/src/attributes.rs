use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attributes(Arc<BTreeMap<String, Value>>);

impl Attributes {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value))
    }

    #[must_use]
    pub fn with(&self, name: &str, value: Option<Value>) -> Self {
        if self.get(name) == value.as_ref() {
            return self.clone();
        }
        let mut changed = self.clone();
        let entries = Arc::make_mut(&mut changed.0);
        match value {
            Some(value) => entries.insert(name.to_owned(), value),
            None => entries.remove(name),
        };
        changed
    }
}

impl FromIterator<(String, Value)> for Attributes {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(entries: I) -> Self {
        Self(Arc::new(entries.into_iter().collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::Attributes;
    use serde_json::json;

    #[test]
    fn changing_a_copy_leaves_the_original_alone() {
        let original = Attributes::default().with("columns", Some(json!(2)));
        let changed = original.with("columns", None);
        assert_eq!(original.get("columns"), Some(&json!(2)));
        assert!(changed.is_empty());
    }
}
