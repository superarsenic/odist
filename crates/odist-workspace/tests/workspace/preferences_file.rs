use crate::computer_settings::Computer;
use odist_core::Id;
use odist_workspace::{LightOrDark, PreferencesFile, PreferencesFileError, Switch};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

struct TestFile(PathBuf);

impl TestFile {
    fn new() -> Self {
        let name = format!("odist-preferences-{}.json", Id::generate());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        fs::remove_file(&self.0).ok();
    }
}

#[test]
fn an_import_makes_preferences_like_those_that_were_exported() {
    let file = TestFile::new();
    let first = Computer::new();
    let one = first.window();
    one.set_palette("nord");
    one.set_own_colors(&[0x0012_ab34]);
    one.turn(Switch::Toolbar, false);
    one.turn_extension("acme.blocks", false);
    one.exported().write(&file.0).unwrap();

    let second = Computer::new();
    let other = second.window();
    other.set_light_or_dark(LightOrDark::Dark);
    other.set_palette("gruvbox");
    let read = PreferencesFile::read(&file.0).unwrap();
    other.import(&read);
    assert_eq!(other.exported(), one.exported());
    other.close().unwrap();
    let again = second.window();
    assert_eq!(again.palette().as_deref(), Some("nord"));
    assert_eq!(again.own_colors(), [0x0012_ab34]);
    assert_eq!(again.light_or_dark(), LightOrDark::System);
    assert!(!again.is_on(Switch::Toolbar));
    assert!(!again.is_extension_on("acme.blocks"));
}

#[test]
fn a_preferences_file_neither_enables_nor_disables_community_extensions() {
    let file = TestFile::new();
    let computer = Computer::new();
    let window = computer.window();
    let foreign = |on: bool| {
        let content = json!({
            "format": "odist-preferences",
            "version": 1,
            "preferences": { "communityExtensions": on },
        });
        fs::write(&file.0, content.to_string()).unwrap();
        PreferencesFile::read(&file.0).unwrap()
    };
    window.import(&foreign(true));
    assert!(!window.uses_community_extensions());
    window.use_community_extensions(true);
    window.exported().write(&file.0).unwrap();
    let text = fs::read_to_string(&file.0).unwrap();
    assert!(!text.contains("community"));
    window.import(&PreferencesFile::read(&file.0).unwrap());
    window.import(&foreign(false));
    assert!(window.uses_community_extensions());
}

#[test]
fn projects_and_the_author_neither_leave_nor_enter_the_computer() {
    let file = TestFile::new();
    let project = std::env::temp_dir();
    let computer = Computer::new();
    let window = computer.window();
    window.set_author_name("Ada Lovelace");
    window.set_own_words(&["Strahd"].into_iter().collect());
    window.remember_project(&project);
    let id = window.author_id();
    window.exported().write(&file.0).unwrap();
    let text = fs::read_to_string(&file.0).unwrap();
    for private in ["Ada", "author", "recentProject", "projectView", "Strahd"] {
        assert!(!text.contains(private), "{private}");
    }
    let foreign = json!({
        "format": "odist-preferences",
        "version": 1,
        "preferences": {
            "author/name": "Somebody",
            "author/agentId": "x",
            "recentProject/elsewhere": 5,
            "interface/palette": "nord",
        },
    });
    fs::write(&file.0, foreign.to_string()).unwrap();
    window.import(&PreferencesFile::read(&file.0).unwrap());
    assert_eq!(window.palette().as_deref(), Some("nord"));
    assert_eq!(window.author_name(), "Ada Lovelace");
    assert!(window.own_words().has("Strahd"));
    assert_eq!(window.author_id(), id);
    assert_eq!(window.recent_projects().len(), 1);
}

#[test]
fn other_files_are_refused() {
    let file = TestFile::new();
    let missing = PreferencesFile::read(&file.0);
    assert!(matches!(missing, Err(PreferencesFileError::Io(_))));
    for text in [
        "",
        "{ oops",
        "[]",
        r#"{"version": 1, "preferences": {}}"#,
        r#"{"format": "odist-preferences", "preferences": {}}"#,
        r#"{"format": "odist-preferences", "version": 1}"#,
        r#"{"format": "odist-preferences", "version": 1, "preferences": []}"#,
        r#"{"format": "odist-preferences", "version": 1, "preferences": {}, "keys": 3}"#,
    ] {
        fs::write(&file.0, text).unwrap();
        let read = PreferencesFile::read(&file.0);
        let is_refused = matches!(read, Err(PreferencesFileError::NotPreferences));
        assert!(is_refused, "{text}");
    }
    let newer = r#"{"format": "odist-preferences", "version": 2, "settings": 1}"#;
    fs::write(&file.0, newer).unwrap();
    let read = PreferencesFile::read(&file.0);
    assert!(matches!(read, Err(PreferencesFileError::Newer)));
}
