use serde_json::Value;
use std::collections::BTreeMap;

pub type Data = BTreeMap<String, Value>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub title: String,
    pub words: Option<usize>,
    pub data: Data,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub chapter: Option<Place>,
    pub project: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Chapter,
    Project,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Keep {
        scope: Scope,
        key: String,
        value: Option<Value>,
    },
    ShowTab,
}

impl Facts {
    pub(crate) fn place(&self, scope: Scope) -> Option<&Place> {
        match scope {
            Scope::Chapter => self.chapter.as_ref(),
            Scope::Project => Some(&self.project),
        }
    }

    pub(crate) fn place_mut(&mut self, scope: Scope) -> Option<&mut Place> {
        match scope {
            Scope::Chapter => self.chapter.as_mut(),
            Scope::Project => Some(&mut self.project),
        }
    }
}
