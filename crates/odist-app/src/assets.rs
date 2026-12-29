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

const FILES: [(&str, &[u8]); 53] = drawings!["icons":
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
    "link",
    "list-bullet",
    "list-number",
    "list-task",
    "match",
    "minimap",
    "minus",
    "moon",
    "more",
    "contents",
    "dice",
    "note",
    "outdent",
    "page",
    "page-break",
    "plus",
    "quote",
    "redo",
    "revisions",
    "search",
    "sidebar",
    "sliders",
    "strikethrough",
    "sun",
    "table",
    "tag",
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

const BRAND: [(&str, &[u8]); 3] = drawings!["brand": "name", "note", "wordmark"];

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
