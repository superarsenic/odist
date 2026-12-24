use scribe_core::{AnnotationRole, Look};

pub const LOOKS: [(Look, &str); 8] = [
    (Look::BOLD, "bold"),
    (Look::ITALIC, "italic"),
    (Look::UNDERLINE, "underline"),
    (Look::ALL_CAPS, "allCaps"),
    (Look::SMALL_CAPS, "smallCaps"),
    (Look::STRIKETHROUGH, "strikethrough"),
    (Look::SUPERSCRIPT, "superscript"),
    (Look::SUBSCRIPT, "subscript"),
];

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
    let found = LOOKS.iter().find(|(_, known)| *known == name);
    found.map(|(look, _)| *look)
}
