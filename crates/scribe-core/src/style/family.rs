use std::fmt::Debug;

const UNNAMED: &str = "New style";

pub trait StyleKind: Sized {
    type Key: Copy + Debug + Eq + 'static;
    type Look: Clone + Debug + PartialEq;
    type Changes: Clone + Debug + Default + PartialEq;

    const BUILT_IN: &'static [Self::Key];
    const FALLBACK: Option<Self::Key>;

    fn is_own(key: Self::Key) -> bool;
    fn built_in_name(key: Self::Key) -> String;
    fn within_limits(changes: Self::Changes) -> Self::Changes;
    fn layered(above: Self::Changes, below: &Self::Changes) -> Self::Changes;
    fn resolved(
        styles: &StyleFamily<Self>,
        base: Option<Self::Key>,
        chain: &[&Self::Changes],
    ) -> Self::Look;
    fn matched(changes: Self::Changes, step: &Step<Self::Look>) -> Self::Changes;
}

pub struct Step<Look> {
    pub now: Look,
    pub goal: Look,
    pub inherited: Look,
}

#[derive(Clone, Debug, PartialEq)]
struct BuiltIn<K: StyleKind> {
    changes: K::Changes,
    is_removed: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Own<K: StyleKind> {
    key: K::Key,
    name: String,
    base: Option<K::Key>,
    changes: K::Changes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyleFamily<K: StyleKind> {
    built_in: Vec<BuiltIn<K>>,
    own: Vec<Own<K>>,
}

impl<K: StyleKind> Default for StyleFamily<K> {
    fn default() -> Self {
        let unchanged = |_: &K::Key| BuiltIn {
            changes: K::Changes::default(),
            is_removed: false,
        };
        Self {
            built_in: K::BUILT_IN.iter().map(unchanged).collect(),
            own: Vec::new(),
        }
    }
}

impl<K: StyleKind> StyleFamily<K> {
    pub fn keys(&self) -> impl Iterator<Item = K::Key> {
        let built_in = K::BUILT_IN.iter().copied();
        let own = self.own.iter().map(|style| style.key);
        built_in.filter(|key| self.contains(*key)).chain(own)
    }

    pub fn removed_built_ins(&self) -> impl Iterator<Item = K::Key> {
        let built_in = K::BUILT_IN.iter().copied();
        built_in.filter(|key| !self.contains(*key))
    }

    pub fn contains(&self, key: K::Key) -> bool {
        self.own_style(key).is_some()
            || self
                .built_in_style(key)
                .is_some_and(|style| !style.is_removed)
    }

    pub fn name(&self, key: K::Key) -> Option<String> {
        match self.own_style(key) {
            Some(own) => Some(own.name.clone()),
            None => (!K::is_own(key)).then(|| K::built_in_name(key)),
        }
    }

    pub fn based_on(&self, key: K::Key) -> Option<K::Key> {
        self.own_style(key)?.base
    }

    pub fn built_in_base(&self, key: K::Key) -> Option<K::Key> {
        let mut root = Some(key);
        while let Some(own) = root.and_then(|key| self.own_style(key)) {
            root = own.base;
        }
        root.filter(|key| !K::is_own(*key))
    }

    pub fn can_base_on(&self, key: K::Key, base: Option<K::Key>) -> bool {
        if self.own_style(key).is_none() {
            return false;
        }
        let Some(base) = base else {
            return K::FALLBACK.is_none();
        };
        self.contains(base) && self.lineage(base).all(|step| step.key != key)
    }

    pub fn changes(&self, key: K::Key) -> Option<&K::Changes> {
        match self.own_style(key) {
            Some(own) => Some(&own.changes),
            None => self.built_in_style(key).map(|style| &style.changes),
        }
    }

    pub fn look(&self, key: K::Key) -> Option<K::Look> {
        self.contains(key)
            .then(|| K::resolved(self, self.built_in_base(key), &self.chain(key)))
    }

    fn inherited(&self, key: K::Key) -> K::Look {
        let mut chain = self.chain(key);
        chain.pop();
        K::resolved(self, self.built_in_base(key), &chain)
    }

    fn chain(&self, key: K::Key) -> Vec<&K::Changes> {
        let mut chain: Vec<&K::Changes> = self.lineage(key).map(|own| &own.changes).collect();
        let base = self.built_in_base(key);
        chain.extend(base.and_then(|base| self.changes(base)));
        chain.reverse();
        chain
    }

    fn lineage(&self, key: K::Key) -> impl Iterator<Item = &Own<K>> {
        std::iter::successors(self.own_style(key), |own| {
            own.base.and_then(|base| self.own_style(base))
        })
    }

    pub fn set_changes(&mut self, key: K::Key, changes: K::Changes) -> bool {
        if !self.contains(key) {
            return false;
        }
        let changes = K::within_limits(changes);
        if let Some(own) = self.own.iter_mut().find(|own| own.key == key) {
            own.changes = changes;
        } else if let Some(style) = self.built_in_style_mut(key) {
            style.changes = changes;
        }
        true
    }

    pub fn set_look(&mut self, key: K::Key, goal: &K::Look) -> bool {
        const PASSES_UNTIL_DERIVED_VALUES_SETTLE: usize = 2;
        for _ in 0..PASSES_UNTIL_DERIVED_VALUES_SETTLE {
            let (Some(now), Some(changes)) = (self.look(key), self.changes(key)) else {
                return false;
            };
            let step = Step {
                now,
                goal: goal.clone(),
                inherited: self.inherited(key),
            };
            let changes = K::matched(changes.clone(), &step);
            self.set_changes(key, changes);
        }
        true
    }

    pub fn add(&mut self, key: K::Key, name: &str, base: Option<K::Key>) -> bool {
        if !K::is_own(key) || self.contains(key) {
            return false;
        }
        let base = base.filter(|base| self.contains(*base)).or(K::FALLBACK);
        self.own.push(Own {
            key,
            name: self.free_name(name, key),
            base,
            changes: K::Changes::default(),
        });
        true
    }

    pub fn remove(&mut self, key: K::Key) -> bool {
        if K::FALLBACK == Some(key) || !self.contains(key) {
            return false;
        }
        if let Some(style) = self.built_in_style_mut(key) {
            style.is_removed = true;
            return true;
        }
        let Some(index) = self.own.iter().position(|own| own.key == key) else {
            return false;
        };
        let removed = self.own.remove(index);
        for child in self.own.iter_mut().filter(|own| own.base == Some(key)) {
            child.base = removed.base;
            child.changes = K::layered(child.changes.clone(), &removed.changes);
        }
        true
    }

    pub fn restore(&mut self, key: K::Key) -> bool {
        let removed = self
            .built_in_style_mut(key)
            .filter(|style| style.is_removed);
        removed.map(|style| style.is_removed = false).is_some()
    }

    pub fn rename(&mut self, key: K::Key, name: &str) -> bool {
        let name = (!name.trim().is_empty()).then(|| self.free_name(name, key));
        let own = self.own.iter_mut().find(|own| own.key == key);
        let renamed = own.zip(name).map(|(own, name)| own.name = name);
        renamed.is_some()
    }

    pub fn set_based_on(&mut self, key: K::Key, base: Option<K::Key>) -> bool {
        if !self.can_base_on(key, base) {
            return false;
        }
        let own = self.own.iter_mut().find(|own| own.key == key);
        own.map(|own| own.base = base).is_some()
    }

    pub fn revert_built_ins(&mut self) {
        self.built_in = Self::default().built_in;
    }

    fn free_name(&self, wanted: &str, key: K::Key) -> String {
        numbered_until_free(wanted, |name| {
            K::BUILT_IN.iter().any(|key| K::built_in_name(*key) == name)
                || self
                    .own
                    .iter()
                    .any(|own| own.key != key && own.name == name)
        })
    }

    fn own_style(&self, key: K::Key) -> Option<&Own<K>> {
        self.own.iter().find(|own| own.key == key)
    }

    fn built_in_style(&self, key: K::Key) -> Option<&BuiltIn<K>> {
        self.built_in.get(built_in_index::<K>(key)?)
    }

    fn built_in_style_mut(&mut self, key: K::Key) -> Option<&mut BuiltIn<K>> {
        self.built_in.get_mut(built_in_index::<K>(key)?)
    }
}

fn built_in_index<K: StyleKind>(key: K::Key) -> Option<usize> {
    K::BUILT_IN.iter().position(|known| *known == key)
}

pub(super) fn numbered_until_free(wanted: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let wanted = wanted.trim();
    let base = if wanted.is_empty() { UNNAMED } else { wanted };
    let mut name = base.to_owned();
    let mut number = 2;
    while is_taken(&name) {
        name = format!("{base} {number}");
        number += 1;
    }
    name
}

macro_rules! cascading {
    ($look:ident, $changes:ident { $($field:ident: $type:ty),* $(,)? }) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct $look {
            $(pub $field: $type,)*
        }

        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $changes {
            $(pub $field: Option<$type>,)*
        }

        impl $changes {
            pub fn is_empty(&self) -> bool {
                *self == Self::default()
            }

            pub(crate) fn over(self, below: &Self) -> Self {
                Self {
                    $($field: self.$field.or_else(|| below.$field.clone()),)*
                }
            }

            pub(crate) fn applied_to(&self, look: $look) -> $look {
                $look {
                    $($field: self.$field.clone().unwrap_or(look.$field),)*
                }
            }

            fn matched(
                self,
                step: &$crate::style::family::Step<$look>,
                follows_what_is_inherited: bool,
            ) -> Self {
                let $crate::style::family::Step { now, goal, inherited } = step;
                Self {
                    $($field: if now.$field == goal.$field {
                        self.$field
                    } else if follows_what_is_inherited && goal.$field == inherited.$field {
                        None
                    } else {
                        Some(goal.$field.clone())
                    },)*
                }
            }
        }
    };
}

pub(super) use cascading;
