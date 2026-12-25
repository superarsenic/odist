use crate::licences::{Kind, Part};
use crate::problem::{Problem, at};
use std::fs;
use std::path::{Path, PathBuf};

const FONTS: [&str; 5] = ["ttf", "otf", "ttc", "woff", "woff2"];
const LICENCE: &str = "OFL-1.1";
const LICENCE_ENDING: &str = "-OFL.txt";

pub fn fonts_below(folder: &Path) -> Result<Vec<Part>, Problem> {
    let mut parts: Vec<Part> = Vec::new();
    let mut without_text = Vec::new();
    for font in fonts_in(folder)? {
        let family = family_of(&font);
        if parts.iter().any(|part| part.name == family) {
            continue;
        }
        let text = font.with_file_name(format!("{family}{LICENCE_ENDING}"));
        match fs::read_to_string(&text) {
            Ok(text) => parts.push(Part {
                name: family,
                version: String::new(),
                kind: Kind::Font,
                licence: LICENCE.to_owned(),
                texts: vec![text],
            }),
            Err(_) => without_text.push(font.display().to_string()),
        }
    }
    if without_text.is_empty() {
        Ok(parts)
    } else {
        Err(Problem::WithoutText(without_text))
    }
}

fn family_of(font: &Path) -> String {
    let stem = font.file_stem().unwrap_or_default().to_string_lossy();
    stem.split('-').next().unwrap_or(&stem).to_owned()
}

fn fonts_in(folder: &Path) -> Result<Vec<PathBuf>, Problem> {
    let mut fonts = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).map_err(at(&folder))? {
            let entry = entry.map_err(at(&folder))?;
            let path = entry.path();
            let kind = entry.file_type().map_err(at(&path))?;
            let extension = path.extension().unwrap_or_default();
            if kind.is_dir() {
                folders.push(path);
            } else if FONTS
                .iter()
                .any(|font| extension.eq_ignore_ascii_case(font))
            {
                fonts.push(path);
            }
        }
    }
    fonts.sort();
    Ok(fonts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::root;
    use std::collections::BTreeSet;

    #[test]
    fn every_font_of_the_program_has_a_text() {
        let crates = root().join("crates");
        let parts = fonts_below(&crates).unwrap();
        let named: BTreeSet<&str> = parts.iter().map(|part| part.name.as_str()).collect();
        assert!(named.contains("NotoSans") && named.contains("NotoColorEmoji"));
        for part in &parts {
            let text = part.texts.concat();
            assert!(text.contains("SIL OPEN FONT LICENSE"), "{}", part.name);
        }
    }

    #[test]
    fn a_font_without_a_text_is_refused_by_name() {
        let name = format!("scribe-xtask-fonts-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let fonts = folder.join("some/fonts");
        fs::create_dir_all(&fonts).unwrap();
        for file in ["Known-Bold.ttf", "Known-OFL.txt", "New-Bold.OTF"] {
            fs::write(fonts.join(file), "text").unwrap();
        }
        let refused = fonts_below(&folder);
        fs::remove_file(fonts.join("New-Bold.OTF")).unwrap();
        let accepted = fonts_below(&folder);
        fs::remove_dir_all(&folder).unwrap();
        let Err(Problem::WithoutText(names)) = refused else {
            panic!("a font without a text was accepted");
        };
        assert_eq!(names.len(), 1);
        assert!(names[0].ends_with("New-Bold.OTF"));
        assert_eq!(accepted.unwrap().len(), 1);
    }
}
