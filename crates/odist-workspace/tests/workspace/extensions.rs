use crate::computer_settings::Computer;
use odist_core::StyleRef;
use odist_core::style::{BoxStyleRef, FieldContent};
use odist_workspace::{
    ExtensionPackage, ExtensionProblem, InstalledExtensions, MAX_EXTENSION_BYTES,
};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

const STAT_BLOCKS: &[u8] = include_bytes!("../samples/stat-blocks.odist-extension");

fn manifest() -> Value {
    json!({
        "format": "odist-extension", "formatVersion": 1, "id": "odist.stat-blocks",
        "name": "Stat blocks", "version": "1.0", "author": "Odist", "licence": "CC0-1.0"
    })
}

fn with(field: &str, value: Value) -> Vec<u8> {
    let mut manifest = manifest();
    manifest[field] = value;
    manifest.to_string().into_bytes()
}

fn chosen(computer: &Computer, bytes: &[u8]) -> PathBuf {
    let file = computer.0.path().join("downloaded.json");
    fs::write(&file, bytes).unwrap();
    file
}

#[test]
fn an_extension_is_installed_replaced_and_removed() {
    let computer = Computer::new();
    let extensions = InstalledExtensions::in_folder(&computer.data());
    assert!(extensions.list().is_empty());
    let first = extensions.install(&chosen(&computer, &with("extra", json!([1]))));
    assert_eq!(first.unwrap().version, "1.0");
    extensions
        .install(&chosen(&computer, &with("version", json!("1.1"))))
        .unwrap();
    let list = extensions.list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].package.as_ref().unwrap().version, "1.1");
    assert_eq!(list[0].name(), "Stat blocks");
    extensions.remove("odist.stat-blocks").unwrap();
    extensions.remove("odist.stat-blocks").unwrap();
    assert!(extensions.list().is_empty());
}

#[test]
fn a_refused_file_leaves_the_installed_extension_alone() {
    let computer = Computer::new();
    let extensions = InstalledExtensions::in_folder(&computer.data());
    extensions
        .install(&chosen(&computer, &with("version", json!("1.0"))))
        .unwrap();
    let refused = extensions.install(&chosen(&computer, &with("name", json!(""))));
    assert!(matches!(refused, Err(ExtensionProblem::Damaged("name"))));
    assert!(
        extensions
            .install(&computer.data().join("missing"))
            .is_err()
    );
    assert_eq!(
        extensions.list()[0].package.as_ref().unwrap().version,
        "1.0"
    );
}

#[test]
fn only_sound_extensions_are_read() {
    let read = |bytes: &[u8]| ExtensionPackage::read(bytes);
    for text in ["", "[]", "{}", "{\"format\": \"odist-project\"}"] {
        let refused = read(text.as_bytes());
        assert!(
            matches!(refused, Err(ExtensionProblem::NotAnExtension)),
            "{text}"
        );
    }
    let newer = read(&with("formatVersion", json!(3)));
    assert!(matches!(newer, Err(ExtensionProblem::NewerFormat)));
    let included = read(&with("id", json!("odist.vim")));
    assert!(matches!(
        included,
        Err(ExtensionProblem::Included("Vim Mode"))
    ));
    let large = read(&vec![b' '; MAX_EXTENSION_BYTES + 1]);
    assert!(matches!(large, Err(ExtensionProblem::TooLarge)));
    let long = "a".repeat(65);
    for id in [
        "", "odist", "a.b.c", "../a.b", "a/b.c", "A.b", "-a.b", "a.", &long,
    ] {
        let refused = read(&with("id", json!(id)));
        assert!(
            matches!(refused, Err(ExtensionProblem::Damaged("id"))),
            "{id}"
        );
    }
    for field in ["name", "version", "author", "licence"] {
        for wrong in [Value::Null, json!(3), json!("a\nb"), json!("x".repeat(101))] {
            let refused = read(&with(field, wrong));
            assert!(matches!(refused, Err(ExtensionProblem::Damaged(named)) if named == field));
        }
    }
}

#[test]
fn a_damaged_file_is_listed_so_that_it_can_be_removed() {
    let computer = Computer::new();
    let folder = computer.data().join("extensions");
    fs::create_dir_all(&folder).unwrap();
    for name in ["a.broken", "b.renamed"] {
        let file = folder.join(format!("{name}.odist-extension"));
        fs::write(file, with("version", json!("2"))).unwrap();
    }
    fs::write(folder.join("a.broken.odist-extension"), "{").unwrap();
    fs::write(folder.join("notes.txt"), "").unwrap();
    let extensions = InstalledExtensions::in_folder(&computer.data());
    let list = extensions.list();
    let names: Vec<_> = list.iter().map(|one| one.name()).collect();
    assert_eq!(names, ["a.broken", "b.renamed"]);
    assert!(list.iter().all(|one| one.package.is_err()));
    extensions.remove("a.broken").unwrap();
    assert_eq!(extensions.list().len(), 1);
    assert!(extensions.remove("../preferences").is_err());
}

#[test]
fn an_extension_is_on_until_it_is_turned_off() {
    let computer = Computer::new();
    let window = computer.window();
    assert!(window.is_extension_on("a.b"));
    window.turn_extension("a.b", false);
    window.close().unwrap();
    let again = computer.window();
    assert!(!again.is_extension_on("a.b") && again.is_extension_on("a.c"));
    again.forget_extension("a.b");
    assert!(again.is_extension_on("a.b"));
    again.close().unwrap();
}

#[test]
fn the_stat_block_of_the_repository_is_an_extension() {
    let package = ExtensionPackage::read(STAT_BLOCKS).unwrap();
    assert_eq!(package.id, "odist.stat-blocks");
    let block = &package.blocks[0];
    assert_eq!(&*block.id, "odist.stat-blocks/stat-block");
    assert_eq!(block.box_style, Some(BoxStyleRef::Sidebar));
    let names: Vec<&str> = block.fields.iter().map(|field| &*field.name).collect();
    let expected = ["name", "type", "defences", "abilities", "traits", "actions"];
    assert_eq!(names, expected);
    assert_eq!(
        block.fields[0].content,
        FieldContent::Text(StyleRef::Heading(3))
    );
    assert!(matches!(&block.fields[3].content, FieldContent::Values(values) if values.len() == 6));
    assert_eq!(&*block.fields[4].title, "Traits");
}

#[test]
fn blocks_that_are_not_sound_are_refused() {
    let field = json!({"name": "a", "kind": "text"});
    let block = |fields: Value| json!([{"type": "b", "name": "B", "fields": fields}]);
    assert!(ExtensionPackage::read(&with("blocks", block(json!([field])))).is_ok());
    let twice = block(json!([field]));
    let twice = json!([twice[0], twice[0]]);
    for wrong in [
        json!({}),
        json!([1]),
        twice,
        block(json!([])),
        block(json!([field, field])),
        block(json!([{"name": "A b", "kind": "text"}])),
        block(json!([{"name": "a", "kind": "sum"}])),
        block(json!([{"name": "a", "kind": "text", "style": "Huge"}])),
        block(json!([{"name": "a", "kind": "text", "title": ""}])),
        block(json!([{"name": "a", "kind": "values", "values": []}])),
        block(json!([{"name": "a", "kind": "values", "values": vec!["x"; 21]}])),
        json!([{"type": "b", "name": "B", "boxStyle": "custom", "fields": [field]}]),
    ] {
        let refused = ExtensionPackage::read(&with("blocks", wrong.clone()));
        assert!(
            matches!(refused, Err(ExtensionProblem::Damaged("blocks"))),
            "{wrong}"
        );
    }
}

#[test]
fn only_extensions_that_are_on_offer_their_blocks() {
    let computer = Computer::new();
    let extensions = InstalledExtensions::in_folder(&computer.data());
    let window = computer.window();
    assert!(window.used_extensions(&extensions).is_empty());
    extensions.install(&chosen(&computer, STAT_BLOCKS)).unwrap();
    assert!(!window.uses_community_extensions());
    assert!(window.used_extensions(&extensions).is_empty());
    window.use_community_extensions(true);
    assert_eq!(window.used_extensions(&extensions).len(), 1);
    window.turn_extension("odist.stat-blocks", false);
    assert!(window.used_extensions(&extensions).is_empty());
    window.close().unwrap();
}

#[test]
fn code_needs_the_format_that_older_versions_refuse() {
    let with_code = |version: u64, code: Value| {
        let mut manifest = manifest();
        manifest["formatVersion"] = json!(version);
        manifest["code"] = code;
        ExtensionPackage::read(manifest.to_string().as_bytes())
    };
    let package = with_code(2, json!("local a = 1")).unwrap();
    assert_eq!(package.code.as_deref(), Some("local a = 1"));
    let plain = ExtensionPackage::read(&with("formatVersion", json!(2))).unwrap();
    assert_eq!(plain.code, None);
    assert!(matches!(
        with_code(1, json!("local a = 1")),
        Err(ExtensionProblem::Damaged("formatVersion"))
    ));
    assert!(matches!(
        with_code(2, json!(5)),
        Err(ExtensionProblem::Damaged("code"))
    ));
}

#[test]
fn the_files_in_the_guide_can_be_installed() {
    let guide = include_str!("../../../../website/extensions.md").replace("\r\n", "\n");
    let files: Vec<&str> = guide.split("\n```json\n").skip(1).collect();
    let blocks = files.iter().map(|file| {
        let file = file.split("\n```").next().unwrap();
        let package = ExtensionPackage::read(file.as_bytes());
        package
            .unwrap_or_else(|problem| panic!("{problem}: {file}"))
            .blocks
            .len()
    });
    assert_eq!(blocks.collect::<Vec<_>>(), [0, 1]);
}
