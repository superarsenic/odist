use super::package::ExtensionPackage;
use crate::preferences::Switch;
use odist_core::style::BlockType;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IncludedExtension {
    pub id: &'static str,
    pub name: &'static str,
    pub switch: Switch,
    pub(super) package: Option<&'static str>,
}

pub const INCLUDED_EXTENSIONS: &[IncludedExtension] = &[
    IncludedExtension {
        id: "odist.vim",
        name: "Vim Mode",
        switch: Switch::VimExtension,
        package: None,
    },
    IncludedExtension {
        id: "odist.review",
        name: "Review",
        switch: Switch::ReviewExtension,
        package: None,
    },
    IncludedExtension {
        id: "odist.revisions",
        name: "Revisions",
        switch: Switch::RevisionsExtension,
        package: None,
    },
    IncludedExtension {
        id: "odist.ttrpg",
        name: "TTRPG",
        switch: Switch::TtrpgExtension,
        package: Some(include_str!("ttrpg.odist-extension")),
    },
    IncludedExtension {
        id: "odist.tags",
        name: "Tags",
        switch: Switch::TagsExtension,
        package: None,
    },
];

static TTRPG_BLOCKS: LazyLock<Vec<BlockType>> = LazyLock::new(|| {
    let mut packages = INCLUDED_EXTENSIONS
        .iter()
        .filter(|one| one.switch == Switch::TtrpgExtension);
    let package = packages.next().and_then(IncludedExtension::package);
    package.map_or_else(Vec::new, |package| package.blocks)
});

pub fn ttrpg_blocks() -> &'static [BlockType] {
    &TTRPG_BLOCKS
}

impl IncludedExtension {
    pub(super) fn package(&self) -> Option<ExtensionPackage> {
        ExtensionPackage::parse(self.package?.as_bytes()).ok()
    }
}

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

    #[test]
    fn packages_that_come_with_odist_can_be_read() {
        for extension in INCLUDED_EXTENSIONS
            .iter()
            .filter(|one| one.package.is_some())
        {
            let package = extension.package().unwrap();
            assert_eq!(
                (&*package.id, &*package.name),
                (extension.id, extension.name)
            );
        }
        let names: Vec<&str> = ttrpg_blocks().iter().map(|block| &*block.name).collect();
        assert_eq!(
            names,
            [
                "Stat block",
                "Spell",
                "Magic item",
                "Character",
                "Location",
                "Faction",
                "Trap"
            ]
        );
    }
}
