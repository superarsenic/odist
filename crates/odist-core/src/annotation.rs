use crate::{Id, Marks};
use serde_json::Value;
use std::collections::HashSet;
use std::ops::Deref;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reviewer {
    pub id: Id,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnotationRole {
    Range,
    Insertion,
    Deletion,
    Formatting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AnnotationMark {
    pub annotation: Id,
    pub role: AnnotationRole,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnnotationSet(Arc<[AnnotationMark]>);

impl AnnotationSet {
    #[must_use]
    pub fn with(&self, mark: AnnotationMark) -> Self {
        [mark].into_iter().chain(self.iter().copied()).collect()
    }

    #[must_use]
    pub fn without(&self, annotation: Id) -> Self {
        self.iter()
            .copied()
            .filter(|mark| mark.annotation != annotation)
            .collect()
    }

    #[must_use]
    pub fn united_with(&self, other: &Self) -> Self {
        if other.is_empty() {
            return self.clone();
        }
        self.iter().chain(other.iter()).copied().collect()
    }

    pub fn holds(&self, annotation: Id) -> bool {
        self.iter().any(|mark| mark.annotation == annotation)
    }

    #[must_use]
    pub(crate) fn ranges(&self) -> Self {
        let marks = self.iter().copied();
        marks
            .filter(|mark| mark.role == AnnotationRole::Range)
            .collect()
    }

    #[must_use]
    pub fn ranges_shared_with(&self, other: &Self) -> Self {
        self.iter()
            .copied()
            .filter(|mark| mark.role == AnnotationRole::Range && other.contains(mark))
            .collect()
    }
}

impl FromIterator<AnnotationMark> for AnnotationSet {
    fn from_iter<I: IntoIterator<Item = AnnotationMark>>(marks: I) -> Self {
        let mut seen = HashSet::new();
        let mut unique: Vec<AnnotationMark> = marks
            .into_iter()
            .filter(|mark| seen.insert(mark.annotation))
            .collect();
        unique.sort_by_key(|mark| mark.annotation);
        Self(unique.into())
    }
}

impl Deref for AnnotationSet {
    type Target = [AnnotationMark];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    pub id: Id,
    pub kind: Arc<str>,
    pub author: Id,
    pub created_ms: i64,
    pub parent: Option<Id>,
    pub text: Arc<str>,
    pub former_look: Option<Arc<Marks>>,
    pub data: Value,
}

impl Annotation {
    pub fn is_valid(&self) -> bool {
        self.id != Id::NIL
            && !self.kind.is_empty()
            && self.parent != Some(self.id)
            && (self.data.is_null() || self.data.is_object())
            && self
                .former_look
                .as_ref()
                .is_none_or(|look| **look == look.look_only())
    }
}

#[cfg(test)]
mod tests {
    use super::{AnnotationMark, AnnotationRole, AnnotationSet};
    use crate::Id;

    fn mark(role: AnnotationRole) -> AnnotationMark {
        AnnotationMark {
            annotation: Id::generate(),
            role,
        }
    }

    #[test]
    fn a_set_keeps_one_entry_for_each_annotation_whatever_the_order() {
        let a = mark(AnnotationRole::Range);
        let b = mark(AnnotationRole::Deletion);
        let set = AnnotationSet::from_iter([b, a, b]);
        assert_eq!(set, AnnotationSet::from_iter([a, b]));
        assert_eq!(set.len(), 2);
        let changed = AnnotationMark {
            role: AnnotationRole::Insertion,
            ..a
        };
        assert_eq!(set.with(changed), AnnotationSet::from_iter([changed, b]));
        let none = set.without(a.annotation).without(b.annotation);
        assert_eq!(none, AnnotationSet::default());
    }

    #[test]
    fn only_ranges_on_both_sides_are_shared() {
        let range = mark(AnnotationRole::Range);
        let deletion = mark(AnnotationRole::Deletion);
        let set = AnnotationSet::from_iter([range, deletion]);
        assert_eq!(
            set.ranges_shared_with(&set),
            AnnotationSet::from_iter([range])
        );
        let other = AnnotationSet::from_iter([deletion]);
        assert!(set.ranges_shared_with(&other).is_empty());
    }
}
