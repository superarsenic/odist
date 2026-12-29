use crate::bundle::{DEPLOYMENT_VARIABLE, OLDEST_MACOS, bundle, sign};
use crate::crates::shipped_crates;
use crate::fonts::fonts_below;
use crate::home::leave_out_home;
use crate::licences::{Kind, Licences, Part};
use crate::problem::{Problem, at};
use crate::program::check_libraries;
use crate::rust_library::rust_library;
use crate::tools::{PROGRAM, Workspace, run};
use std::env::consts::EXE_SUFFIX;
use std::fs;
use std::path::{Path, PathBuf};

const BUNDLE_ICON: &str = "crates/odist-app/assets/brand/odist.icns";
const LICENCE_DATA: &str = "licences.json";
const LICENCE_TEXTS: &str = "licences.txt";
const LICENCE_VARIABLE: &str = "ODIST_LICENCES";
const OWN_NAME: &str = "Odist";
const OWN_LICENCE: &str = "LICENSE";
const LAYOUT_LICENCE: &str = "xtask/licences/xkeyboard-config.txt";
#[cfg(test)]
const OWN_SCHEMES: [&str; 5] = ["odist", "steelblue", "sapphire", "contrast", "warmcontrast"];
const SCHEME_LICENCES: &str = "xtask/licences/schemes";
const SCHEMES: [(&str, &str); 10] = [
    ("nord", "Nord"),
    ("solarized", "Solarized"),
    ("gruvbox", "Gruvbox"),
    ("rosepine", "Rosé Pine"),
    ("oxocarbon", "Oxocarbon"),
    ("naysayer", "Naysayer"),
    ("vague", "Vague"),
    ("catppuccin", "Catppuccin"),
    ("everforest", "Everforest"),
    ("kanagawa", "Kanagawa"),
];
const LAYOUT_VERSION: &str = "2.49";
const DICTIONARIES: &str = "crates/odist-spell/dictionaries";
const SPELLING: [(&str, &str, &str, &str); 12] = [
    ("de", "German", "2017-01-09", "GPL-3.0"),
    ("en", "English", "2020.12.07", "MIT and BSD"),
    ("es", "Spanish", "", "GPL-3.0-or-later"),
    ("fr", "French", "7.7", "MPL-2.0"),
    ("it", "Italian", "", "GPL-3.0"),
    ("nl", "Dutch", "2.20.21", "BSD-3-Clause"),
    ("pl", "Polish", "2026-05-11", "Apache-2.0"),
    ("pt-BR", "Portuguese (Brazil)", "", "LGPL-3.0"),
    ("pt-PT", "Portuguese (Portugal)", "", "MPL-1.1"),
    ("ro", "Romanian", "3.3.10", "GPL-2.0-or-later"),
    ("ru", "Russian", "2012-08-24", "BSD"),
    ("uk", "Ukrainian", "6.7.5", "MPL-1.1"),
];
const UNWINDING: &str = "profile.release.panic=\"unwind\"";
const BYTES_PER_MEGABYTE: f64 = 1_000_000.0;

pub fn package(out: Option<PathBuf>) -> Result<(), Problem> {
    let workspace = Workspace::find()?;
    let licences = licences_of(&workspace)?;
    let data = workspace.target_folder.join("licences");
    write(&data, &licences)?;
    let mut building = workspace.cargo();
    building
        .args(["build", "--release", "--locked", "--package", PROGRAM])
        .args(["--config", UNWINDING])
        .env(DEPLOYMENT_VARIABLE, OLDEST_MACOS)
        .env(LICENCE_VARIABLE, data.join(LICENCE_DATA));
    leave_out_home(&mut building);
    run(building)?;
    let built = workspace.target_folder.join("release");
    let built = built.join(format!("{PROGRAM}{EXE_SUFFIX}"));
    let program = fs::read(&built).map_err(at(&built))?;
    let libraries = check_libraries(&program)?;
    let out = out.unwrap_or_else(|| workspace.root.join("dist").join(std::env::consts::OS));
    write(&out, &licences)?;
    let target = if cfg!(target_os = "macos") {
        let bundle = bundle(
            &built,
            &out.join(LICENCE_TEXTS),
            &workspace.root.join(BUNDLE_ICON),
            &out,
        )?;
        sign(&bundle)?;
        bundle
    } else {
        let target = out.join(format!("odist{EXE_SUFFIX}"));
        fs::copy(&built, &target).map_err(at(&target))?;
        target
    };
    let size = program.len() as f64 / BYTES_PER_MEGABYTE;
    println!("{}: {size:.1} MB", target.display());
    println!("needs {}", libraries.join(", "));
    Ok(())
}

pub fn write_licences(out: Option<PathBuf>) -> Result<(), Problem> {
    let workspace = Workspace::find()?;
    let out = out.unwrap_or_else(|| workspace.target_folder.join("licences"));
    write(&out, &licences_of(&workspace)?)
}

fn licences_of(workspace: &Workspace) -> Result<Licences, Problem> {
    let mut parts = shipped_crates(workspace)?;
    parts.push(odist(&workspace.root)?);
    parts.extend(fonts_below(&workspace.root.join("crates"))?);
    parts.push(rust_library(workspace)?);
    parts.push(keyboard_layouts(&workspace.root)?);
    parts.extend(spelling_dictionaries(&workspace.root)?);
    parts.extend(colour_schemes(&workspace.root)?);
    Licences::of(parts)
}

fn odist(root: &Path) -> Result<Part, Problem> {
    let file = root.join(OWN_LICENCE);
    Ok(Part {
        name: OWN_NAME.to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        kind: Kind::Library,
        licence: env!("CARGO_PKG_LICENSE").to_owned(),
        texts: vec![fs::read_to_string(&file).map_err(at(&file))?],
    })
}

fn keyboard_layouts(root: &Path) -> Result<Part, Problem> {
    let file = root.join(LAYOUT_LICENCE);
    Ok(Part {
        name: "Keyboard layouts from xkeyboard-config".to_owned(),
        version: LAYOUT_VERSION.to_owned(),
        kind: Kind::Data,
        licence: "MIT and similar".to_owned(),
        texts: vec![fs::read_to_string(&file).map_err(at(&file))?],
    })
}

fn spelling_dictionaries(root: &Path) -> Result<Vec<Part>, Problem> {
    let parts = SPELLING.iter().map(|(folder, language, version, licence)| {
        let file = root.join(DICTIONARIES).join(folder).join("LICENCE.txt");
        Ok(Part {
            name: format!("Spelling dictionary {language}"),
            version: (*version).to_owned(),
            kind: Kind::Data,
            licence: (*licence).to_owned(),
            texts: vec![fs::read_to_string(&file).map_err(at(&file))?],
        })
    });
    parts.collect()
}

fn colour_schemes(root: &Path) -> Result<Vec<Part>, Problem> {
    let parts = SCHEMES.iter().map(|(id, label)| {
        let file = root.join(SCHEME_LICENCES).join(format!("{id}.txt"));
        Ok(Part {
            name: format!("Colour scheme {label}"),
            version: String::new(),
            kind: Kind::Data,
            licence: "MIT".to_owned(),
            texts: vec![fs::read_to_string(&file).map_err(at(&file))?],
        })
    });
    parts.collect()
}

fn write(folder: &Path, licences: &Licences) -> Result<(), Problem> {
    fs::create_dir_all(folder).map_err(at(folder))?;
    for (name, content) in [
        (LICENCE_DATA, licences.to_json()),
        (LICENCE_TEXTS, licences.to_text()),
    ] {
        let file = folder.join(name);
        fs::write(&file, content).map_err(at(&file))?;
    }
    let (parts, texts) = licences.count();
    println!("{}: {parts} parts, {texts} texts", folder.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::root;

    #[test]
    fn odist_itself_is_listed_with_its_own_licence() {
        let part = odist(&root()).unwrap();
        assert_eq!(part.licence, "GPL-3.0-or-later");
        assert!(part.texts[0].contains("GNU GENERAL PUBLIC LICENSE"));
        assert!(part.texts[0].contains("END OF TERMS AND CONDITIONS"));
    }

    #[test]
    fn the_keyboard_layouts_have_a_text() {
        let part = keyboard_layouts(&root()).unwrap();
        assert!(part.texts[0].contains("Permission"));
    }

    #[test]
    fn every_spelling_dictionary_has_a_text_with_its_version_and_source() {
        for part in spelling_dictionaries(&root()).unwrap() {
            let text = &part.texts[0];
            let version = format!("Version {}", part.version);
            assert!(text.contains(version.trim()) || part.version.is_empty());
            assert!(text.contains("http"), "{}", part.name);
        }
        let folders = fs::read_dir(root().join(DICTIONARIES)).unwrap();
        let mut folders: Vec<String> = folders
            .map(|folder| folder.unwrap().file_name().into_string().unwrap())
            .collect();
        folders.sort();
        assert_eq!(folders, SPELLING.map(|(folder, ..)| folder));
    }

    #[test]
    fn every_colour_scheme_from_elsewhere_has_a_text() {
        for part in colour_schemes(&root()).unwrap() {
            assert!(part.texts[0].contains("Copyright (c)"), "{}", part.name);
            assert!(part.texts[0].contains("Permission is hereby granted"));
        }
        let palettes = root().join("crates/odist-app/src/theme/palettes.rs");
        let palettes = fs::read_to_string(palettes).unwrap();
        let ids = palettes
            .lines()
            .filter_map(|line| line.trim().strip_prefix("id: \"")?.strip_suffix("\","))
            .filter(|id| !OWN_SCHEMES.contains(id));
        let known = SCHEMES.iter().map(|(id, _)| *id);
        assert_eq!(ids.collect::<Vec<_>>(), known.collect::<Vec<_>>());
    }

    #[test]
    fn no_profile_ends_the_program_at_a_panic() {
        for file in ["Cargo.toml", ".cargo/config.toml"] {
            let text = fs::read_to_string(root().join(file)).unwrap();
            let mut lines = text.lines().map(str::trim_start);
            assert!(!lines.any(|line| line.starts_with("panic")), "{file}");
            assert!(!text.contains("panic=abort"), "{file}");
        }
    }
}
