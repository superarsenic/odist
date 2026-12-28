use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

macro_rules! drawings {
    ($folder:literal: $($name:literal),* $(,)?) => {
        [$((
            concat!($folder, "/", $name, ".svg"),
            include_bytes!(concat!("../assets/", $folder, "/", $name, ".svg")).as_slice(),
        )),*]
    };
}

const FILES: [(&str, &[u8]); 49] = drawings!["icons":
    "align-center",
    "align-end",
    "align-justify",
    "align-start",
    "block",
    "check",
    "chevron-down",
    "chevron-right",
    "chevron-up",
    "clear-format",
    "comment",
    "facing-pages",
    "file",
    "fit-width",
    "folder",
    "gear",
    "image",
    "indent",
    "list-bullet",
    "list-number",
    "list-task",
    "match",
    "minus",
    "moon",
    "more",
    "contents",
    "download",
    "note",
    "outdent",
    "page",
    "page-break",
    "plus",
    "quote",
    "redo",
    "revisions",
    "sidebar",
    "sliders",
    "strikethrough",
    "sun",
    "table",
    "text",
    "trash",
    "underline",
    "undo",
    "warning",
    "window-close",
    "window-maximize",
    "window-minimize",
    "window-restore",
];

const BRAND: [(&str, &[u8]); 61] = drawings!["brand":
    "metallic-odist-light",
    "flat-odist-light",
    "metallic-odist-dark",
    "flat-odist-dark",
    "metallic-sapphire-light",
    "flat-sapphire-light",
    "metallic-sapphire-dark",
    "flat-sapphire-dark",
    "metallic-steelblue-light",
    "flat-steelblue-light",
    "metallic-steelblue-dark",
    "flat-steelblue-dark",
    "metallic-nord-light",
    "flat-nord-light",
    "metallic-nord-dark",
    "flat-nord-dark",
    "metallic-solarized-light",
    "flat-solarized-light",
    "metallic-solarized-dark",
    "flat-solarized-dark",
    "metallic-gruvbox-light",
    "flat-gruvbox-light",
    "metallic-gruvbox-dark",
    "flat-gruvbox-dark",
    "metallic-rosepine-light",
    "flat-rosepine-light",
    "metallic-rosepine-dark",
    "flat-rosepine-dark",
    "metallic-oxocarbon-light",
    "flat-oxocarbon-light",
    "metallic-oxocarbon-dark",
    "flat-oxocarbon-dark",
    "metallic-naysayer-light",
    "flat-naysayer-light",
    "metallic-naysayer-dark",
    "flat-naysayer-dark",
    "metallic-vague-light",
    "flat-vague-light",
    "metallic-vague-dark",
    "flat-vague-dark",
    "metallic-catppuccin-light",
    "flat-catppuccin-light",
    "metallic-catppuccin-dark",
    "flat-catppuccin-dark",
    "metallic-everforest-light",
    "flat-everforest-light",
    "metallic-everforest-dark",
    "flat-everforest-dark",
    "metallic-kanagawa-light",
    "flat-kanagawa-light",
    "metallic-kanagawa-dark",
    "flat-kanagawa-dark",
    "metallic-contrast-light",
    "flat-contrast-light",
    "metallic-contrast-dark",
    "flat-contrast-dark",
    "metallic-warmcontrast-light",
    "flat-warmcontrast-light",
    "metallic-warmcontrast-dark",
    "flat-warmcontrast-dark",
    "wordmark",
];

fn files() -> impl Iterator<Item = &'static (&'static str, &'static [u8])> {
    FILES.iter().chain(&BRAND)
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let file = files().find(|(name, _)| *name == path);
        Ok(file.map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let inside = files().filter(|(name, _)| name.starts_with(path));
        Ok(inside.map(|(name, _)| (*name).into()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_in_the_folder_can_be_loaded() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons");
        for file in std::fs::read_dir(folder).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            let path = format!("icons/{name}");
            assert!(Assets.load(&path).unwrap().is_some(), "{path}");
        }
    }
}
