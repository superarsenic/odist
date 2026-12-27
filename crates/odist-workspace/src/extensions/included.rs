use crate::preferences::Switch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IncludedExtension {
    pub id: &'static str,
    pub name: &'static str,
    pub switch: Switch,
}

pub const INCLUDED_EXTENSIONS: &[IncludedExtension] = &[
    IncludedExtension {
        id: "odist.vim",
        name: "Vim Mode",
        switch: Switch::VimExtension,
    },
    IncludedExtension {
        id: "odist.review",
        name: "Review",
        switch: Switch::ReviewExtension,
    },
    IncludedExtension {
        id: "odist.revisions",
        name: "Revisions",
        switch: Switch::RevisionsExtension,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_are_off_at_first_and_can_be_turned_on_by_a_command() {
        for extension in INCLUDED_EXTENSIONS {
            assert!(!extension.switch.is_on_at_first(), "{}", extension.name);
            assert!(extension.switch.command().is_some(), "{}", extension.name);
        }
    }
}
