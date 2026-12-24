use scribe_core::style::LOOK_NAMES;
use scribe_core::{AnnotationRole, Look};

const ROLES: [AnnotationRole; 4] = [
    AnnotationRole::Range,
    AnnotationRole::Insertion,
    AnnotationRole::Deletion,
    AnnotationRole::Formatting,
];

pub fn role_name(role: AnnotationRole) -> &'static str {
    match role {
        AnnotationRole::Range => "range",
        AnnotationRole::Insertion => "insertion",
        AnnotationRole::Deletion => "deletion",
        AnnotationRole::Formatting => "formatting",
    }
}

pub fn role_from_name(name: &str) -> Option<AnnotationRole> {
    ROLES.into_iter().find(|role| role_name(*role) == name)
}

pub fn look_from_name(name: &str) -> Option<Look> {
    let found = LOOK_NAMES.iter().find(|(_, known)| *known == name);
    found.map(|(look, _)| *look)
}
