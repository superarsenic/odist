use scribe_core::NodeKind;
use scribe_interchange::{assets_used_by, from_json, to_json};
use serde_json::Value;
use std::path::PathBuf;

pub const CHAPTERS: usize = 8;

pub fn chapter(number: usize) -> String {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/sample");
    std::fs::read_to_string(folder.join(format!("chapter{number}.json"))).unwrap()
}

#[test]
fn the_sample_project_of_the_cpp_version_is_read_whole() {
    for number in 1..=CHAPTERS {
        let json = chapter(number);
        let import = from_json(json.as_bytes()).unwrap_or_else(|error| panic!("{number}: {error}"));
        let document = &import.document;
        let file: Value = serde_json::from_str(&json).unwrap();
        let blocks = file["blocks"].as_array().unwrap();
        assert_eq!(document.block_count(), blocks.len());
        for (block, node) in blocks.iter().zip(document.blocks()) {
            assert_eq!(block["id"], node.id.to_string());
            assert_eq!(block["style"], *node.style.name());
            let text = node.text().map_or("", |text| text.as_str());
            assert_eq!(block["text"], text);
            for name in ["alignment", "columns", "break", "list"] {
                assert_eq!(
                    block.get(name),
                    node.attributes.get(name),
                    "{name} in {block}"
                );
            }
            for fields in ["format", "attributes"] {
                for (name, value) in block[fields].as_object().into_iter().flatten() {
                    assert_eq!(node.attributes.get(name), Some(value));
                }
            }
            let runs = block["runs"].as_array().map_or(0, Vec::len);
            assert_eq!(
                node.text().map_or(0, |text| text.runs().len()).max(1),
                runs.max(1)
            );
        }
        for container in file["containers"].as_array().into_iter().flatten() {
            let id = scribe_core::Id::parse(container["id"].as_str().unwrap()).unwrap();
            let node = document.node(id).unwrap();
            assert_eq!(container["type"], node.kind.name());
            let attributes = container["attributes"].as_object();
            assert_eq!(
                node.attributes.iter().count(),
                attributes.map_or(0, |held| held.len())
            );
            for (name, value) in attributes.into_iter().flatten() {
                assert_eq!(node.attributes.get(name), Some(value));
            }
        }
        let used = assets_used_by(document).len();
        assert_eq!(used, import.assets.len());
        assert_eq!(
            used,
            file["assets"].as_object().map_or(0, |assets| assets.len())
        );
        let again = to_json(document, &import.assets);
        let again = from_json(again.as_bytes()).unwrap();
        assert_eq!(
            (again.document, again.assets),
            (import.document, import.assets)
        );
        assert!(again.names_its_document && !import.names_its_document);
    }
}

#[test]
fn the_sample_shows_pictures_and_footnotes() {
    let document = from_json(chapter(5).as_bytes()).unwrap().document;
    let pictures = document
        .blocks()
        .filter(|node| node.kind == NodeKind::Image);
    assert_eq!(pictures.count(), 1);
    assert_eq!(document.footnote_marks().len(), 2);
    let notes = document.node(*document.roots().last().unwrap()).unwrap();
    assert_eq!((&notes.kind, notes.children().len()), (&NodeKind::Notes, 2));
}
