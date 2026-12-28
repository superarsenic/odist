use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        [$((
            concat!("icons/", $name, ".svg"),
            include_bytes!(concat!("../assets/icons/", $name, ".svg")).as_slice(),
        )),*]
    };
}

const FILES: [(&str, &[u8]); 49] = icons![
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

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let file = FILES.iter().find(|(name, _)| *name == path);
        Ok(file.map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let inside = FILES.iter().filter(|(name, _)| name.starts_with(path));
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
