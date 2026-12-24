use scribe_core::{
    Alignment, AnnotationRole, ColorChoice, Content, Document, Id, ListKind, Look, Marks,
    NamedColor, NodeKind, ParagraphBreak, StyleRef, Text, attribute,
};
use scribe_interchange::{Assets, ImportError, from_json, to_json};
use serde_json::{Value, json};

fn file(blocks: &[Value], containers: &[Value]) -> Value {
    json!({ "format": "scribe-document", "version": 18, "blocks": blocks, "containers": containers })
}

fn read(file: &Value) -> Result<Document, ImportError> {
    from_json(file.to_string().as_bytes()).map(|import| import.document)
}

fn block(text: &str, more: Value) -> Value {
    let mut block = json!({ "id": Id::generate().to_string(), "style": "Body", "text": text });
    for (name, value) in more.as_object().unwrap() {
        block[name] = value.clone();
    }
    block
}

fn container(id: Id, kind: &str, more: Value) -> Value {
    let mut container = json!({ "id": id.to_string(), "type": kind });
    for (name, value) in more.as_object().unwrap() {
        container[name] = value.clone();
    }
    container
}

fn first(more: Value) -> Result<Document, ImportError> {
    read(&file(&[block("ab", more)], &[]))
}

#[test]
fn versions_1_to_18_are_read() {
    for version in 1..=18 {
        let mut old = file(&[block("hi", json!({}))], &[]);
        old["version"] = version.into();
        assert_eq!(read(&old).unwrap().plain_text(), "hi");
    }
    for version in [
        json!(0),
        json!(-1),
        json!(19),
        json!("1"),
        json!(1.5),
        Value::Null,
    ] {
        let mut old = file(&[block("hi", json!({}))], &[]);
        old["version"] = version;
        assert!(read(&old).is_err(), "{old}");
    }
}

#[test]
fn the_fields_of_a_paragraph_become_attributes() {
    let format = json!({"spaceAfter": 7.25, "lineSpacingMode": "atLeast", "lineSpacing": 14, "keepWithNext": false});
    let document = first(json!({
        "style": "Heading 2",
        "alignment": "center",
        "columns": 2,
        "break": "page-section",
        "list": {"kind": "number", "level": 2, "start": 5},
        "format": format,
    }))
    .unwrap();
    let node = document.first_block().unwrap();
    assert_eq!(node.kind, NodeKind::Paragraph);
    assert_eq!(node.style, StyleRef::Heading(2));
    assert_eq!(node.alignment(), Alignment::Center);
    assert_eq!(node.columns(), Some(2));
    assert_eq!(node.own_break(), Some(ParagraphBreak::PageSection));
    let list = node.list().unwrap();
    assert_eq!(
        (list.kind, list.level, list.start),
        (ListKind::Number, 2, Some(5))
    );
    for (name, value) in format.as_object().unwrap() {
        assert_eq!(node.attributes.get(name), Some(value), "{name}");
    }
    let plain =
        first(json!({"alignment": "start", "columns": 0, "list": {"kind": "none"}, "break": null}));
    assert!(plain.unwrap().first_block().unwrap().attributes.is_empty());
}

#[test]
fn runs_become_marks() {
    let note = Id::generate();
    let annotation = Id::generate();
    let marks = json!({
        "length": 1,
        "marks": ["bold", "allCaps"],
        "font": "Inter",
        "size": 14.5,
        "color": "red",
        "highlight": "#000001",
        "style": "Code",
        "link": "https://a.b/",
        "object": {"type": "footnote-mark", "data": {"note": note.to_string()}},
        "annotations": [format!("deletion:{annotation}")],
    });
    let mut old = file(
        &[block("\u{FFFC}b", json!({"runs": [marks, {"length": 1}]}))],
        &[],
    );
    old["annotations"] = json!([{
        "id": annotation.to_string(), "kind": "change", "author": Id::generate().to_string(),
        "created": 5, "text": "t", "formerLook": {"length": 1, "marks": ["italic"]}, "data": {"a": 1},
    }]);
    let document = read(&old).unwrap();
    let text = document.first_block().unwrap().text().unwrap().clone();
    let marks = &text.runs()[0].marks;
    assert_eq!(marks.look, Look::BOLD | Look::ALL_CAPS);
    assert_eq!(
        (marks.font.as_deref(), marks.size_tenths),
        (Some("Inter"), Some(145))
    );
    assert_eq!(marks.color, Some(ColorChoice::Named(NamedColor::Red)));
    assert_eq!(marks.highlight.unwrap().text(), "#000001");
    assert_eq!(marks.style.unwrap().name(), "Code");
    assert_eq!(marks.link.as_deref(), Some("https://a.b/"));
    assert_eq!(marks.object.as_ref().unwrap().footnote(), Some(note));
    assert_eq!(marks.annotations[0].role, AnnotationRole::Deletion);
    let record = document.annotation(annotation).unwrap();
    assert_eq!((record.created_ms, &*record.text), (5, "t"));
    assert_eq!(record.former_look.as_ref().unwrap().look, Look::ITALIC);
    assert_eq!(record.data, json!({"a": 1}));
}

#[test]
fn unknown_blocks_keep_every_field() {
    let (statblock, field) = (Id::generate(), Id::generate());
    let values = json!({"armour": 15, "speed": 30.5, "flying": true, "notes": null, "moves": ["bite", {"dice": "2d6"}], "size": "Large"});
    let blocks = [
        block("before", json!({})),
        block("A scaly beast", json!({"parent": field.to_string()})),
        block(
            "",
            json!({
                "type": "acme.ttrpg/portrait", "parent": statblock.to_string(), "alignment": "end",
                "attributes": {"asset": "dragon", "alignment": "left"},
                "preserved": {"meta": {"acme.id": 7}, "style": "Monster", "overrides": {"indent": 2}},
            }),
        ),
        block("verse", json!({"type": "verse"})),
    ];
    let containers = [
        container(
            field,
            "field",
            json!({"parent": statblock.to_string(), "attributes": {"name": "description"}}),
        ),
        container(
            statblock,
            "acme.ttrpg/statblock",
            json!({"attributes": values}),
        ),
    ];
    let document = read(&file(&blocks, &containers)).unwrap();
    let whole = document.node(statblock).unwrap();
    assert_eq!(whole.kind.name(), "acme.ttrpg/statblock");
    let kept: Value = whole
        .attributes
        .iter()
        .map(|(name, value)| (name.to_owned(), value.clone()))
        .collect();
    assert_eq!(kept, values);
    assert_eq!(whole.children().len(), 2);
    let portrait = document.block_at(2).unwrap();
    assert_eq!(portrait.content, Content::Leaf);
    assert_eq!(portrait.alignment(), Alignment::End);
    assert_eq!(portrait.attributes.get("asset"), Some(&json!("dragon")));
    assert_eq!(portrait.attributes.get("indent"), Some(&json!(2)));
    assert_eq!(portrait.meta.get("acme.id"), Some(&json!(7)));
    assert_eq!(portrait.meta.get("alignment"), Some(&json!("left")));
    assert_eq!(portrait.meta.get("style"), Some(&json!("Monster")));
    let verse = document.block_at(3).unwrap();
    assert_eq!((verse.kind.name(), verse.text_length()), ("verse", 5));
}

#[test]
fn footnotes_move_into_the_notes() {
    let [one, two] = [Id::generate(), Id::generate()];
    let blocks = [
        block("text", json!({})),
        block("first", json!({"parent": one.to_string()})),
        block("second", json!({"parent": two.to_string()})),
    ];
    let notes = [
        container(two, "footnote", json!({})),
        container(one, "footnote", json!({})),
    ];
    let document = read(&file(&blocks, &notes)).unwrap();
    let last = document.node(*document.roots().last().unwrap()).unwrap();
    assert_eq!(last.kind, NodeKind::Notes);
    assert_eq!(last.children(), [one, two]);
    let in_front = [blocks[1].clone(), blocks[0].clone()];
    assert!(read(&file(&in_front, &notes[1..])).is_err());
}

#[test]
fn damaged_tables_are_refused() {
    let ids = [
        Id::generate(),
        Id::generate(),
        Id::generate(),
        Id::generate(),
    ];
    let inside = |id: Id| json!({"parent": id.to_string()});
    let containers = [
        container(ids[0], "table", json!({"attributes": {"widths": "1 2"}})),
        container(ids[1], "row", inside(ids[0])),
        container(ids[2], "cell", inside(ids[1])),
        container(ids[3], "cell", inside(ids[1])),
    ];
    let [left, right] = [block("a", inside(ids[2])), block("b", inside(ids[3]))];
    let blocks = [left, right, block("after", json!({}))];
    let document = read(&file(&blocks, &containers)).unwrap();
    let table = document.table(ids[0]).unwrap();
    assert_eq!((table.row_count(), table.column_count()), (1, 2));

    let without = |index: usize| {
        let mut fewer = containers.to_vec();
        fewer.remove(index);
        file(&blocks, &fewer)
    };
    let with = |index: usize, changed: Value| {
        let mut other = containers.to_vec();
        other[index] = changed;
        file(&blocks, &other)
    };
    let split = [blocks[0].clone(), blocks[2].clone(), blocks[1].clone()];
    let mut repeated = containers.to_vec();
    repeated.push(containers[0].clone());
    let mut unused = containers.to_vec();
    unused.push(container(Id::generate(), "callout", json!({})));
    for damaged in [
        without(0),
        without(1),
        without(3),
        with(1, container(ids[1], "cell", inside(ids[0]))),
        with(0, container(ids[0], "table", inside(ids[1]))),
        with(0, container(ids[0], "table", inside(ids[0]))),
        with(0, container(ids[0], "paragraph", json!({}))),
        with(0, container(ids[0], "", json!({}))),
        with(0, container(ids[0], "table", json!({"attributes": 5}))),
        with(
            0,
            container(ids[0], "table", json!({"annotations": ["range:x"]})),
        ),
        with(0, json!(7)),
        file(&split, &containers),
        file(&blocks, &repeated),
        file(&blocks, &unused),
        file(&blocks[2..], &containers),
    ] {
        assert!(read(&damaged).is_err(), "{damaged}");
    }
}

#[test]
fn what_the_cpp_version_refuses_is_refused() {
    assert!(first(json!({})).is_ok());
    for more in [
        json!({"id": "nope"}),
        json!({"id": null}),
        json!({"style": "Epigraph"}),
        json!({"style": null}),
        json!({"text": 5}),
        json!({"text": null}),
        json!({"type": "table"}),
        json!({"type": "paragraph"}),
        json!({"type": ""}),
        json!({"type": 5}),
        json!({"parent": "x"}),
        json!({"alignment": "spiral"}),
        json!({"break": "chapter"}),
        json!({"break": 4}),
        json!({"columns": 9}),
        json!({"columns": -1}),
        json!({"columns": "2"}),
        json!({"attributes": 5}),
        json!({"preserved": 5}),
        json!({"preserved": {"colour": {}}}),
        json!({"annotations": 7}),
        json!({"runs": "bold"}),
        json!({"runs": [7]}),
        json!({"runs": [{"length": 1}]}),
        json!({"runs": [{"length": -1}, {"length": 3}]}),
    ] {
        assert!(first(more.clone()).is_err(), "{more}");
    }
    for list in [
        json!({"kind": "odd"}),
        json!({"level": 2}),
        json!("number"),
        json!({"kind": "none", "level": 1}),
        json!({"kind": "number", "level": 9}),
        json!({"kind": "number", "level": "2"}),
        json!({"kind": "bullet", "start": 5}),
        json!({"kind": "bullet", "checked": true}),
        json!({"kind": "task", "checked": 1}),
        json!({"kind": "number", "start": -1}),
        json!({"kind": "number", "start": 65536}),
    ] {
        assert!(first(json!({ "list": list })).is_err(), "{list}");
    }
    for format in [
        json!(4),
        json!({"spaceAfter": "7"}),
        json!({"spaceAfter": 900}),
        json!({"indentStart": -1}),
        json!({"lineSpacing": 14}),
        json!({"lineSpacingMode": "exactly"}),
        json!({"lineSpacingMode": "loose", "lineSpacing": 2}),
        json!({"lineSpacingMode": "proportional", "lineSpacing": 14}),
        json!({"keepWithNext": 1}),
        json!({"glow": 1}),
    ] {
        assert!(first(json!({ "format": format })).is_err(), "{format}");
    }
    for marks in [
        json!({"marks": "bold"}),
        json!({"marks": ["blink"]}),
        json!({"marks": ["superscript", "subscript"]}),
        json!({"font": 5}),
        json!({"size": 0}),
        json!({"size": 4000}),
        json!({"size": "big"}),
        json!({"color": "reddish"}),
        json!({"style": "Loud"}),
        json!({"link": 1}),
        json!({"link": ""}),
        json!({"link": "a\nb"}),
        json!({"link": "a".repeat(8193)}),
        json!({"object": {"type": "scribe.core/thing"}}),
        json!({"annotations": ["loud:x"]}),
    ] {
        let mut run = marks.clone();
        run["length"] = 2.into();
        assert!(first(json!({ "runs": [run] })).is_err(), "{marks}");
    }
    let object = |object: Value| {
        let run = json!({"length": 1, "object": object});
        read(&file(&[block("\u{FFFC}", json!({ "runs": [run] }))], &[]))
    };
    assert!(object(json!({"type": "a/b", "data": {"n": 1}})).is_ok());
    for damaged in [
        json!({"type": "table"}),
        json!({"type": "a/b", "data": 5}),
        json!({}),
        json!(4),
    ] {
        assert!(object(damaged.clone()).is_err(), "{damaged}");
    }
}

#[test]
fn a_list_of_paragraphs_is_needed() {
    let twice = block("", json!({}));
    for blocks in [
        vec![],
        vec![json!(7)],
        vec![twice.clone(), twice.clone()],
        vec![twice, json!(7)],
    ] {
        assert!(read(&file(&blocks, &[])).is_err());
    }
}

#[test]
fn details_are_kept_and_checked() {
    let with = |details: Value| {
        let mut old = file(&[block("a", json!({}))], &[]);
        old["details"] = details;
        read(&old)
    };
    let document = with(json!({"author": "Zoë \"Z\"", "custom/Status": "Draft"})).unwrap();
    assert_eq!(
        document.details().get("custom/Status"),
        Some(&json!("Draft"))
    );
    for damaged in [
        json!({"custom/Status": 5}),
        json!({"": "a"}),
        json!({"custom/": "a"}),
        json!({"a": ""}),
        json!({"a\n": "b"}),
        json!({"a": "b".repeat(10_001)}),
        json!([]),
    ] {
        assert!(with(damaged).is_err());
    }
}

#[test]
fn an_imported_document_is_kept_by_the_new_format() {
    let document = first(json!({"list": {"kind": "bullet"}})).unwrap();
    let json = to_json(&document, &Assets::new());
    assert_eq!(from_json(json.as_bytes()).unwrap().document, document);
    let node = document.first_block().unwrap();
    assert!(node.attributes.get(attribute::LIST).is_some());
}

#[test]
fn fields_the_cpp_version_does_not_know_are_ignored_as_it_does() {
    let runs = json!([{"length": 2, "marks": ["bold"], "language": "fr", "glow": true}]);
    let document = first(json!({"runs": runs, "glow": 1})).unwrap();
    let node = document.first_block().unwrap();
    let bold = Text::marked("ab", Marks::of(Look::BOLD));
    assert_eq!(node.text(), Some(&bold));
    assert!(node.attributes.is_empty() && node.meta.is_empty());
}

#[test]
fn an_empty_font_is_no_font() {
    let document = first(json!({"runs": [{"length": 2, "font": "", "marks": ["bold"]}]})).unwrap();
    let text = document.first_block().unwrap().text().unwrap().clone();
    assert_eq!(text.runs()[0].marks, Marks::of(Look::BOLD));
}

#[test]
fn records_of_annotations_drop_unknown_fields_but_keep_the_limits_of_looks() {
    let with = |look: Value| {
        let mut old = file(&[block("hi", json!({}))], &[]);
        old["annotations"] = json!([{
            "id": Id::generate().to_string(), "kind": "change", "author": Id::generate().to_string(),
            "created": 5, "glow": 1, "formerLook": look,
        }]);
        read(&old)
    };
    assert!(with(json!({"size": 40, "shine": true})).is_ok());
    for look in [json!({"size": 401}), json!({"link": ""}), json!(7)] {
        assert!(with(look.clone()).is_err(), "{look}");
    }
}
