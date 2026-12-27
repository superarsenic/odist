use super::family::{Step, StyleFamily, StyleKind};
use super::paragraph::{LETTER_SPACINGS, limited};
use crate::{CharacterStyleRef, ColorChoice, Look, Marks};
use std::sync::Arc;

pub const FIXED_WIDTH_FONT: &str = "monospace";

pub const TENTHS_OF_A_POINT: f64 = 10.0;

const TEXT_SIZES: [f64; 2] = [4.0, 400.0];

pub fn within_text_sizes(points: f64) -> f64 {
    let [smallest, largest] = TEXT_SIZES;
    points.clamp(smallest, largest)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterLook {
    pub look: Look,
    pub font: Option<Arc<str>>,
    pub size_tenths: Option<u16>,
    pub color: Option<ColorChoice>,
    pub highlight: Option<ColorChoice>,
    pub letter_spacing: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterChanges {
    pub added: Look,
    pub removed: Look,
    pub font: Option<Option<Arc<str>>>,
    pub size_tenths: Option<Option<u16>>,
    pub color: Option<Option<ColorChoice>>,
    pub highlight: Option<Option<ColorChoice>>,
    pub letter_spacing: Option<f64>,
}

impl CharacterChanges {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn applied_to(&self, look: CharacterLook) -> CharacterLook {
        CharacterLook {
            look: look.look.without(self.removed).with(self.added),
            font: self.font.clone().unwrap_or(look.font),
            size_tenths: self.size_tenths.unwrap_or(look.size_tenths),
            color: self.color.unwrap_or(look.color),
            highlight: self.highlight.unwrap_or(look.highlight),
            letter_spacing: self.letter_spacing.unwrap_or(look.letter_spacing),
        }
    }

    fn turning(self, step: &Step<CharacterLook>) -> Self {
        let wanted = step.goal.look;
        let inherited = step.inherited.look;
        let turned = step.now.look.differences_from(wanted);
        let differing = turned.shared_with(wanted.differences_from(inherited));
        let added = self.added.without(turned);
        let removed = self.removed.without(turned);
        let added = added.united_with(differing.shared_with(wanted));
        let removed = removed.united_with(differing.without(wanted));
        let reached = inherited.without(removed).with(added);
        let missing = reached.differences_from(wanted);
        Self {
            added: added.united_with(missing.shared_with(wanted)),
            removed: removed.united_with(missing.without(wanted)),
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CharacterStyleKind {}

pub type CharacterStyles = StyleFamily<CharacterStyleKind>;

impl StyleKind for CharacterStyleKind {
    type Key = CharacterStyleRef;
    type Look = CharacterLook;
    type Changes = CharacterChanges;

    const BUILT_IN: &'static [CharacterStyleRef] = &[
        CharacterStyleRef::Emphasis,
        CharacterStyleRef::Strong,
        CharacterStyleRef::Code,
    ];
    const FALLBACK: Option<CharacterStyleRef> = None;

    fn is_own(key: CharacterStyleRef) -> bool {
        matches!(key, CharacterStyleRef::Custom(_))
    }

    fn built_in_name(key: CharacterStyleRef) -> String {
        key.name().into_owned()
    }

    fn within_limits(changes: CharacterChanges) -> CharacterChanges {
        let added = changes.added.without_contradiction();
        CharacterChanges {
            added,
            removed: changes.removed.without(added),
            size_tenths: changes.size_tenths.map(limited_size),
            letter_spacing: limited(changes.letter_spacing, LETTER_SPACINGS),
            ..changes
        }
    }

    fn layered(above: CharacterChanges, below: &CharacterChanges) -> CharacterChanges {
        let added = below.added.without(above.removed).with(above.added);
        let removed = below
            .removed
            .united_with(below.added.excluded())
            .united_with(above.removed)
            .united_with(above.added.excluded());
        CharacterChanges {
            added,
            removed: removed.without(added),
            font: above.font.or_else(|| below.font.clone()),
            size_tenths: above.size_tenths.or(below.size_tenths),
            color: above.color.or(below.color),
            highlight: above.highlight.or(below.highlight),
            letter_spacing: above.letter_spacing.or(below.letter_spacing),
        }
    }

    fn resolved(
        _: &CharacterStyles,
        base: Option<CharacterStyleRef>,
        chain: &[&CharacterChanges],
    ) -> CharacterLook {
        let look = base.map(built_in_look).unwrap_or_default();
        chain
            .iter()
            .fold(look, |look, changes| changes.applied_to(look))
    }

    fn matched(changes: CharacterChanges, step: &Step<CharacterLook>) -> CharacterChanges {
        let Step {
            now,
            goal,
            inherited,
        } = step;
        let changes = changes.turning(step);
        CharacterChanges {
            font: followed(changes.font, &now.font, &goal.font, &inherited.font),
            size_tenths: followed(
                changes.size_tenths,
                &now.size_tenths,
                &goal.size_tenths,
                &inherited.size_tenths,
            ),
            color: followed(changes.color, &now.color, &goal.color, &inherited.color),
            highlight: followed(
                changes.highlight,
                &now.highlight,
                &goal.highlight,
                &inherited.highlight,
            ),
            letter_spacing: followed(
                changes.letter_spacing,
                &now.letter_spacing,
                &goal.letter_spacing,
                &inherited.letter_spacing,
            ),
            ..changes
        }
    }
}

fn followed<T: Clone + PartialEq>(
    change: Option<T>,
    now: &T,
    goal: &T,
    inherited: &T,
) -> Option<T> {
    if now == goal {
        change
    } else {
        (goal != inherited).then(|| goal.clone())
    }
}

fn built_in_look(style: CharacterStyleRef) -> CharacterLook {
    let of = |look| CharacterLook {
        look,
        ..CharacterLook::default()
    };
    match style {
        CharacterStyleRef::Emphasis => of(Look::ITALIC),
        CharacterStyleRef::Strong => of(Look::BOLD),
        CharacterStyleRef::Code => CharacterLook {
            font: Some(FIXED_WIDTH_FONT.into()),
            ..CharacterLook::default()
        },
        CharacterStyleRef::Custom(_) => CharacterLook::default(),
    }
}

pub(super) fn limited_size(tenths: Option<u16>) -> Option<u16> {
    let [smallest, largest] = TEXT_SIZES.map(|points| (points * TENTHS_OF_A_POINT) as u16);
    tenths
        .filter(|tenths| *tenths > 0)
        .map(|tenths| tenths.clamp(smallest, largest))
}

impl CharacterLook {
    pub fn under(&self, own: &Marks) -> Marks {
        Marks {
            look: self.look.with(own.look),
            font: own.font.clone().or_else(|| self.font.clone()),
            size_tenths: own.size_tenths.or(self.size_tenths),
            color: own.color.or(self.color),
            highlight: own.highlight.or(self.highlight),
            ..own.clone()
        }
    }
}
