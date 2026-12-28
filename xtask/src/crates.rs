use crate::licences::{Kind, Part};
use crate::problem::{Problem, at};
use crate::tools::{PROGRAM, Workspace, output, output_through_a_file, run};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const CONFIGURATION: &str = "xtask/about.toml";
const MANIFEST: &str = "crates/odist-app/Cargo.toml";
const UNREADABLE: Problem = Problem::Output("cargo about");
const NAMES: [&str; 7] = [
    "license",
    "licence",
    "unlicense",
    "copying",
    "copyright",
    "notice",
    "third",
];
const BLANKS: [&str; 3] = ["<year>", "<owner>", "<copyright holders>"];

const SOURCE_WANTED: &str = "MPL-2.0";
const FOUND: &str = "tools/found-licences.json";

type Name = (String, String);

pub fn shipped_crates(workspace: &Workspace) -> Result<Vec<Part>, Problem> {
    let mut fetching = workspace.cargo();
    fetching.args(["fetch", "--locked"]);
    run(fetching)?;
    let mut listing = workspace.cargo();
    listing
        .args(["tree", "--locked", "--offline", "--package", PROGRAM])
        .args(["--target", workspace.triple, "--prefix", "none"])
        .args(["--edges", "normal,no-proc-macro", "--format", "{p}"]);
    let shipped = others_in(&output(listing)?);
    let mut reading = workspace.cargo_about()?;
    reading
        .args(["generate", "--locked", "--offline", "--fail"])
        .args(["--format", "json", "--target", workspace.triple])
        .arg("--config")
        .arg(workspace.root.join(CONFIGURATION))
        .arg("--manifest-path")
        .arg(workspace.root.join(MANIFEST));
    let found = output_through_a_file(reading, &workspace.target_folder.join(FOUND))?;
    let about = serde_json::from_str(&found).map_err(|_| UNREADABLE)?;
    let parts = parts_of(&about, files_of_crate)?;
    all_named(parts, &shipped)
}

fn others_in(tree: &str) -> BTreeSet<Name> {
    let lines = tree.lines().filter(|line| {
        let is_own = line.contains(['/', '\\']);
        !is_own && !line.is_empty()
    });
    let names = lines.filter_map(|line| {
        let mut words = line.split_whitespace();
        let name = words.next()?.to_owned();
        Some((name, words.next()?.strip_prefix('v')?.to_owned()))
    });
    names.collect()
}

fn all_named(parts: Vec<Part>, shipped: &BTreeSet<Name>) -> Result<Vec<Part>, Problem> {
    let known: BTreeSet<Name> = parts
        .iter()
        .map(|part| (part.name.clone(), part.version.clone()))
        .collect();
    let missing = shipped.difference(&known);
    let missing: Vec<String> = missing
        .map(|(name, version)| format!("{name} {version}"))
        .collect();
    if missing.is_empty() {
        Ok(parts)
    } else {
        Err(Problem::WithoutText(missing))
    }
}

#[derive(Default)]
struct Found {
    licences: BTreeSet<String>,
    whole: Vec<String>,
    with_blanks: Vec<String>,
    authors: Vec<String>,
    files: Vec<LegalFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LegalFile {
    is_main: bool,
    text: String,
}

fn parts_of(
    about: &Value,
    files_of: impl Fn(&Path) -> Result<Vec<LegalFile>, Problem>,
) -> Result<Vec<Part>, Problem> {
    let text_at = |value: &Value, name: &str| {
        let text = value.get(name).and_then(Value::as_str);
        text.map(str::to_owned).ok_or(UNREADABLE)
    };
    let list_at = |value: &Value, name: &str| {
        let list = value.get(name).and_then(Value::as_array);
        list.cloned().ok_or(UNREADABLE)
    };
    let mut crates: BTreeMap<Name, Found> = BTreeMap::new();
    for licence in list_at(about, "licenses")? {
        let (id, text) = (text_at(&licence, "id")?, text_at(&licence, "text")?);
        let has_blanks = BLANKS.iter().any(|blank| text.contains(blank));
        for user in list_at(&licence, "used_by")? {
            let about = user.get("crate").ok_or(UNREADABLE)?;
            let name = (text_at(about, "name")?, text_at(about, "version")?);
            if !crates.contains_key(&name) {
                let manifest = text_at(about, "manifest_path")?;
                let folder = Path::new(&manifest).parent().ok_or(UNREADABLE)?;
                let authors = list_at(about, "authors").unwrap_or_default();
                let authors = authors.iter().filter_map(Value::as_str).map(str::to_owned);
                let found = Found {
                    authors: authors.collect(),
                    files: files_of(folder)?,
                    ..Found::default()
                };
                crates.insert(name.clone(), found);
            }
            let found = crates.entry(name).or_default();
            found.licences.insert(id.clone());
            let texts = if has_blanks {
                &mut found.with_blanks
            } else {
                &mut found.whole
            };
            texts.push(text.clone());
        }
    }
    Ok(crates.into_iter().map(part_of).collect())
}

fn part_of(((name, version), found): (Name, Found)) -> Part {
    let mut texts = found.whole;
    let main = found.files.iter().filter(|file| file.is_main);
    let main: Vec<String> = main.map(|file| file.text.clone()).collect();
    if !found.with_blanks.is_empty() && main.is_empty() {
        let holders = if found.authors.is_empty() {
            format!("the authors of {name}")
        } else {
            found.authors.join(", ")
        };
        let filled = found.with_blanks.iter();
        texts.extend(filled.map(|text| with_holders(text, &holders)));
    } else if !found.with_blanks.is_empty() {
        texts.extend(main);
    }
    let others = found.files.into_iter().filter(|file| !file.is_main);
    texts.extend(others.map(|file| file.text));
    if found.licences.contains(SOURCE_WANTED) {
        texts.push(format!(
            "The source code of {name} {version} is at \
             https://crates.io/crates/{name}/{version}"
        ));
    }
    let licences: Vec<String> = found.licences.into_iter().collect();
    Part {
        name,
        version,
        kind: Kind::Crate,
        licence: licences.join(" AND "),
        texts,
    }
}

fn with_holders(text: &str, holders: &str) -> String {
    let lines = text.lines().map(|line| {
        if BLANKS.iter().any(|blank| line.contains(blank)) {
            format!("Copyright (c) {holders}")
        } else {
            line.to_owned()
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn files_of_crate(folder: &Path) -> Result<Vec<LegalFile>, Problem> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(folder).map_err(at(folder))? {
        let entry = entry.map_err(at(folder))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let is_legal = NAMES.iter().any(|start| name.starts_with(start));
        if is_legal && path.is_file() {
            let text = fs::read(&path).map_err(at(&path))?;
            let file = LegalFile {
                is_main: is_main(&name),
                text: String::from_utf8_lossy(&text).into_owned(),
            };
            files.insert(name, file);
        }
    }
    Ok(files.into_values().collect())
}

fn is_main(name: &str) -> bool {
    let stem = [".md", ".txt"]
        .iter()
        .find_map(|ending| name.strip_suffix(ending))
        .unwrap_or(name);
    let is_plain = ["license", "licence", "copying"].contains(&stem);
    is_plain || name.contains("mit") || name.contains("apache")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::root;
    use serde_json::json;

    fn user(name: &str, authors: &[&str]) -> Value {
        json!({ "crate": {
            "name": name,
            "version": "1.0.0",
            "authors": authors,
            "manifest_path": format!("/{name}/Cargo.toml"),
        }})
    }

    fn file(is_main: bool, text: &str) -> LegalFile {
        LegalFile {
            is_main,
            text: text.to_owned(),
        }
    }

    fn texts_of(about: &Value) -> BTreeMap<String, Vec<String>> {
        let parts = parts_of(about, |folder| {
            Ok(match folder.to_str() {
                Some("/filed") => vec![file(true, "own text"), file(false, "notice")],
                Some("/icons") => vec![file(true, "own text"), file(false, "icons")],
                _ => Vec::new(),
            })
        });
        let parts = parts.unwrap().into_iter();
        parts.map(|part| (part.name, part.texts)).collect()
    }

    #[test]
    fn every_crate_gets_the_text_it_brings_or_the_usual_one() {
        let blank = "MIT License\n\nCopyright (c) <year> <copyright holders>\n\nPermission";
        let about = json!({ "licenses": [
            { "id": "Apache-2.0", "text": "apache", "used_by": [user("icons", &[])] },
            { "id": "MIT", "text": blank, "used_by": [
                user("filed", &["Ann"]),
                user("bare", &["Ann <a@b.c>", "Ben"]),
                user("nameless", &[]),
            ]},
        ]});
        let texts = texts_of(&about);
        assert_eq!(texts["icons"], ["apache", "icons"]);
        assert_eq!(texts["filed"], ["own text", "notice"]);
        let by = |holders: &str| format!("MIT License\n\nCopyright (c) {holders}\n\nPermission");
        assert_eq!(texts["bare"], [by("Ann <a@b.c>, Ben")]);
        assert_eq!(texts["nameless"], [by("the authors of nameless")]);
    }

    #[test]
    fn a_crate_under_the_mozilla_licence_says_where_its_source_is() {
        let about = json!({ "licenses": [
            { "id": "MPL-2.0", "text": "mozilla", "used_by": [user("speller", &[])] },
        ]});
        let source = "The source code of speller 1.0.0 is at \
                      https://crates.io/crates/speller/1.0.0";
        assert_eq!(texts_of(&about)["speller"], ["mozilla", source]);
    }

    #[test]
    fn a_shipped_crate_nobody_named_is_refused() {
        let about = json!({ "licenses": [
            { "id": "MIT", "text": "text", "used_by": [user("known", &[])] },
        ]});
        let tree = "odist-app v0.1.0 (C:\\odist\\crates\\odist-app)\n\
                    own v0.1.0 (/odist/crates/own)\nknown v1.0.0\nknown v1.0.0 (*)\n";
        let shipped = others_in(tree);
        assert_eq!(shipped.len(), 1);
        let parts = parts_of(&about, |_| Ok(Vec::new())).unwrap();
        assert_eq!(all_named(parts.clone(), &shipped).unwrap(), parts);
        let shipped = others_in("known v1.0.0\nknown v2.0.0\nnew v0.3.0+b.1\n");
        let Err(Problem::WithoutText(names)) = all_named(parts, &shipped) else {
            panic!("a crate without a text was accepted");
        };
        assert_eq!(names, ["known 2.0.0", "new 0.3.0+b.1"]);
    }

    #[test]
    fn notices_and_licences_of_pictures_are_no_main_texts() {
        for name in [
            "license",
            "license-mit",
            "licence.txt",
            "license-apache-2.0",
        ] {
            assert!(is_main(name), "{name}");
        }
        for name in ["license-lucide", "notice", "copyright", "third_party.md"] {
            assert!(!is_main(name), "{name}");
        }
    }

    #[test]
    fn the_same_licences_are_accepted_here_and_by_the_licence_check() {
        let accepted = |file: &str, name: &str| -> BTreeSet<String> {
            let text = fs::read_to_string(root().join(file)).unwrap();
            let list = text.split_once(&format!("{name} = [")).unwrap().1;
            let list = list.split_once(']').unwrap().0;
            list.split('"')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect()
        };
        assert_eq!(
            accepted(CONFIGURATION, "accepted"),
            accepted("deny.toml", "allow")
        );
    }
}
