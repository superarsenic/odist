use crate::computer_settings::Computer;
use odist_core::style::Styles;
use odist_core::{PageSetup, StyleRef};
use odist_workspace::{ProjectTemplate, TemplateError};
use serde_json::{Value, json};
use std::fs;

fn template() -> ProjectTemplate {
    let mut styles = Styles::default();
    let mut look = styles.paragraphs.look(StyleRef::Body).unwrap();
    look.italic = true;
    styles.paragraphs.set_look(StyleRef::Body, &look);
    ProjectTemplate {
        styles,
        setup: PageSetup {
            landscape: true,
            columns: 2,
            ..PageSetup::default()
        },
    }
}

#[test]
fn a_template_is_read_as_it_was_written() {
    let computer = Computer::new();
    let file = computer.0.path().join("look.odist-template");
    template().write(&file).unwrap();
    assert_eq!(ProjectTemplate::read(&file).unwrap(), template());
}

#[test]
fn other_files_are_refused_with_a_reason() {
    let computer = Computer::new();
    let file = computer.0.path().join("look.odist-template");
    let read = |text: &str| {
        fs::write(&file, text).unwrap();
        ProjectTemplate::read(&file)
    };
    template().write(&file).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let with = |field: &str, value: Value| {
        let mut changed = written.clone();
        changed[field] = value;
        changed.to_string()
    };
    for wrong in [
        "text".to_owned(),
        "[]".to_owned(),
        with("format", json!("odist-preferences")),
        with("version", json!("1")),
        with("styles", json!([])),
        with("pageSetup", Value::Null),
    ] {
        let refused = read(&wrong);
        assert!(
            matches!(refused, Err(TemplateError::NotATemplate)),
            "{wrong}"
        );
    }
    let newer = read(&with("version", json!(2)));
    assert!(matches!(newer, Err(TemplateError::Newer)));
    fs::remove_file(&file).unwrap();
    assert!(matches!(
        ProjectTemplate::read(&file),
        Err(TemplateError::Io(_))
    ));
}
