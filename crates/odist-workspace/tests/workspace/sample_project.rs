use crate::folder::Folder;
use odist_commands::{
    COMMANDS, Command, DEFAULT_LEADER, Leader, System, advice_for, best_matches, key_for, spelled,
};
use odist_core::edit::{Versions, show_version};
use odist_core::style::Styles;
use odist_core::{
    ChapterHeadings, Document, Headings, MarkRun, Node, Position, Selection, StyleRef, StyleSheet,
    Text,
};
use odist_interchange::{Assets, assets_used_by, to_json};
use odist_search::{Options, Pattern};
use odist_spell::{Wanted, count_unknown};
use odist_store::{DocumentStore, PROJECT_FILE_NAME, ProjectFile, Settings, SettingsKind};
use odist_workspace::{
    INCLUDED_EXTENSIONS, ProjectPath, ProjectPlace, SampleProject, Spelling, chapters_in, decoded,
    write_sample_project,
};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

const KEYS_WITHOUT_A_COMMAND: [&str; 4] = ["Enter", "Esc", "Tab", "Shift+Tab"];

const KEYS: &[(&str, &str)] = &[
    ("Alt+0", "editor.style.apply.body"),
    ("Alt+1", "editor.style.apply.heading1"),
    ("Alt+6", "editor.style.apply.heading6"),
    ("Alt+Enter", "editor.contents.open"),
    ("Alt+Enter", "editor.link.open"),
    ("Alt+Enter", "editor.list.check"),
    ("Alt+Q", "editor.style.apply.quote"),
    ("Alt+Shift+Down", "editor.section.moveDown"),
    ("Alt+Shift+Down", "editor.table.moveRowDown"),
    ("Alt+Shift+Left", "editor.table.moveColumnLeft"),
    ("Alt+Shift+Right", "editor.table.moveColumnRight"),
    ("Alt+Shift+T", "editor.style.apply.subtitle"),
    ("Alt+Shift+Up", "editor.section.moveUp"),
    ("Alt+Shift+Up", "editor.table.moveRowUp"),
    ("Alt+T", "editor.style.apply.title"),
    ("Ctrl+,", "editor.format.subscript"),
    ("Ctrl+-", "view.zoomOut"),
    ("Ctrl+.", "editor.format.superscript"),
    ("Ctrl+0", "view.zoomReset"),
    ("Ctrl+1", "workspace.chapter1"),
    ("Ctrl+=", "view.zoomIn"),
    ("Ctrl+Alt+,", "app.preferences"),
    ("Ctrl+Alt+0", "view.zoomFitWidth"),
    ("Ctrl+Alt+B", "editor.callout.choose"),
    ("Ctrl+Alt+C", "view.centerPages"),
    ("Ctrl+Alt+Down", "view.split.down"),
    ("Ctrl+Alt+Enter", "editor.comment.answer"),
    ("Ctrl+Alt+F", "editor.format.font"),
    ("Ctrl+Alt+I", "workspace.chapterDetails"),
    ("Ctrl+Alt+K", "editor.character.choose"),
    ("Ctrl+Alt+L", "view.pageless.toggle"),
    ("Ctrl+Alt+M", "editor.paragraph.outdent"),
    ("Ctrl+Alt+N", "editor.comment.add"),
    ("Ctrl+Alt+O", "view.outline.focus"),
    ("Ctrl+Alt+P", "workspace.switchProject"),
    ("Ctrl+Alt+R", "editor.revision.create"),
    ("Ctrl+Alt+Right", "view.split.right"),
    ("Ctrl+Alt+S", "editor.styles.edit"),
    ("Ctrl+Alt+Shift+E", "editor.change.track"),
    ("Ctrl+Alt+Shift+F", "editor.findInProject"),
    ("Ctrl+Alt+Shift+L", "view.pageSetup.toggle"),
    ("Ctrl+Alt+Shift+P", "view.whitePages.toggle"),
    ("Ctrl+Alt+Shift+V", "editor.vim.toggle"),
    ("Ctrl+Alt+T", "editor.table.insert"),
    ("Ctrl+Alt+U", "editor.style.update"),
    ("Ctrl+Alt+V", "editor.pasteOriginal"),
    ("Ctrl+B", "editor.format.bold"),
    ("Ctrl+Enter", "editor.break.page"),
    ("Ctrl+F", "editor.find"),
    ("Ctrl+H", "editor.replace"),
    ("Ctrl+I", "editor.format.italic"),
    ("Ctrl+K", "editor.link.edit"),
    ("Ctrl+M", "editor.paragraph.indent"),
    ("Ctrl+N", "workspace.newChapter"),
    ("Ctrl+P", "palette.navigate"),
    ("Ctrl+S", "document.checkpoint"),
    ("Ctrl+Shift+,", "editor.format.smaller"),
    ("Ctrl+Shift+.", "editor.format.larger"),
    ("Ctrl+Shift+7", "editor.list.number"),
    ("Ctrl+Shift+8", "editor.list.bullet"),
    ("Ctrl+Shift+9", "editor.list.task"),
    ("Ctrl+Shift+A", "editor.format.allCaps"),
    ("Ctrl+Shift+B", "view.statusBar.toggle"),
    ("Ctrl+Shift+D", "view.theme.toggle"),
    ("Ctrl+Shift+Del", "workspace.deleteChapter"),
    ("Ctrl+Shift+E", "editor.align.center"),
    ("Ctrl+Shift+F", "view.sidebar.toggle"),
    ("Ctrl+Shift+H", "editor.format.highlight.yellow"),
    ("Ctrl+Shift+J", "editor.align.justify"),
    ("Ctrl+Shift+K", "editor.format.smallCaps"),
    ("Ctrl+Shift+L", "editor.align.start"),
    ("Ctrl+Shift+M", "view.menuBar.toggle"),
    ("Ctrl+Shift+N", "view.lineNumbers.toggle"),
    ("Ctrl+Shift+O", "palette.headings"),
    ("Ctrl+Shift+P", "palette.commands"),
    ("Ctrl+Shift+R", "editor.align.end"),
    ("Ctrl+Shift+V", "editor.pastePlain"),
    ("Ctrl+Shift+W", "view.split.close"),
    ("Ctrl+Shift+X", "editor.format.strikethrough"),
    ("Ctrl+Shift+Z", "editor.redo"),
    ("Ctrl+Tab", "workspace.nextChapter"),
    ("Ctrl+U", "editor.format.underline"),
    ("Ctrl+W", "workspace.closeChapter"),
    ("Ctrl+Z", "editor.undo"),
    ("Ctrl+\\", "editor.format.clear"),
    ("F11", "view.distractionFree.toggle"),
    ("F2", "workspace.renameChapter"),
    ("F3", "editor.findNext"),
    ("F6", "view.split.next"),
    ("F7", "editor.spelling.suggest"),
    ("Shift+Enter", "editor.lineBreak"),
    ("Shift+F3", "editor.findPrevious"),
];

const LONGEST_PICTURE_ENTRY: usize = 160;

const LEADER_KEYS: &[(&str, &str)] = &[("Space f b", "editor.format.bold")];

const FEATURES: &[&str] = &[
    r#""bold""#,
    r#""italic""#,
    r#""underline""#,
    r#""strikethrough""#,
    r#""allCaps""#,
    r#""smallCaps""#,
    r#""superscript""#,
    r#""subscript""#,
    r#""size":9"#,
    r#""size":18"#,
    r##""color":"#008080""##,
    r#""color":"red""#,
    r#""color":"orange""#,
    r#""color":"yellow""#,
    r#""color":"green""#,
    r#""color":"blue""#,
    r#""color":"purple""#,
    r#""color":"grey""#,
    r#""highlight":"yellow""#,
    r#""highlight":"green""#,
    r#""highlight":"blue""#,
    r#""style":"Emphasis""#,
    r#""style":"Strong""#,
    r#""style":"Code""#,
    r#""center""#,
    r#""end""#,
    r#""justify""#,
    r#""Quote""#,
    r#""Caption""#,
    r#""Heading 2""#,
    r#""bullet""#,
    r#""number""#,
    r#""task""#,
    r#""continuation""#,
    r#""note""#,
    r#""tip""#,
    r#""warning""#,
    r#""sidebar""#,
    r#""read-aloud""#,
    r#""For the editor""#,
    r#""blue-header""#,
    r#""grey-lines""#,
    r#""blue-lines""#,
    r#""green-stripes""#,
    r#""rows total""#,
    r#"SUM(ABOVE)"#,
    r#""colspan""#,
    r#""rowspan""#,
    r#""direction""#,
    r#""valign""#,
    r#""shading""#,
    r#""padding""#,
    "dashed 1.50",
    "double 2.25",
    "https://www.gutenberg.org",
    "footnote-mark",
    r#""columns":2"#,
    r#""page""#,
    r#""section""#,
    "custom/Status",
];

struct Sample {
    _folder: Folder,
    project: SampleProject,
    chapters: Vec<(ProjectPath, Document, Assets)>,
    settings: Settings,
    styles: Styles,
}

fn settings_of(project: &Path) -> Settings {
    let work = Folder::new();
    let file = project.join(PROJECT_FILE_NAME);
    ProjectFile::open(&file, work.path(), SettingsKind::Project)
        .unwrap()
        .settings()
}

const AS_WRITTEN: Spelling = Spelling {
    key: str::to_owned,
    advice: str::to_owned,
};
const FOR_A_MAC: Spelling = Spelling {
    key: |key| key_for(System::Mac, key),
    advice: |text| advice_for(System::Mac, text),
};

fn sample() -> Sample {
    spelled_sample(AS_WRITTEN)
}

fn spelled_sample(spelling: Spelling) -> Sample {
    let folder = Folder::new();
    let project = write_sample_project(folder.path(), spelling).unwrap();
    let read = |chapter: &ProjectPath| {
        let store = DocumentStore::open(&chapter.inside(&project.folder)).unwrap();
        let document = store.document().clone();
        let used = assets_used_by(&document).into_iter();
        let assets = used.map(|id| (id.to_owned(), store.asset(id).unwrap().unwrap()));
        let assets = assets.collect();
        (chapter.clone(), document, assets)
    };
    let settings = settings_of(&project.folder);
    Sample {
        chapters: project.chapters.iter().map(read).collect(),
        styles: Styles::from_settings(&settings),
        settings,
        project,
        _folder: folder,
    }
}

impl Sample {
    fn paragraphs(&self) -> impl Iterator<Item = &Node> {
        let documents = self.chapters.iter().map(|(_, document, _)| document);
        documents.flat_map(|document| document.paragraphs().map(|node| &**node))
    }

    fn runs(&self) -> Vec<(String, MarkRun)> {
        let texts = self.paragraphs().filter_map(Node::text);
        texts.flat_map(runs_of).collect()
    }

    fn written_in(&self, style: &str) -> BTreeSet<String> {
        let characters = &self.styles.characters;
        let runs = self.runs().into_iter();
        runs.filter(|(_, run)| {
            let name = run.marks.style.and_then(|style| characters.name(style));
            name.as_deref() == Some(style)
        })
        .map(|(text, _)| text)
        .collect()
    }
}

fn runs_of(text: &Text) -> Vec<(String, MarkRun)> {
    let mut letters = text.as_str().chars();
    let runs = text.runs().iter();
    runs.map(|run| {
        let length = usize::try_from(run.length).unwrap();
        (letters.by_ref().take(length).collect(), run.clone())
    })
    .collect()
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn every_copy_is_a_project_of_its_own() {
    let projects = Folder::new();
    let folder = projects.path().join("projects");
    fs::create_dir_all(folder.join("sample project 2")).unwrap();
    let first = write_sample_project(&folder, AS_WRITTEN).unwrap();
    let second = write_sample_project(&folder, AS_WRITTEN).unwrap();
    assert_eq!(first.folder, folder.join("Sample project"));
    let is_case_sensitive = !folder.join("SAMPLE PROJECT").exists();
    let number = if is_case_sensitive { 2 } else { 3 };
    assert_eq!(
        second.folder,
        folder.join(format!("Sample project {number}"))
    );
    assert_eq!(names_in(&folder).len(), 3);
    assert!(names_in(&folder.join("sample project 2")).is_empty());
    assert_eq!(names_in(&first.folder).len(), 11);
    assert_eq!(chapters_in(&first.folder).unwrap(), first.chapters);
    let ids = |project: &SampleProject| -> HashSet<_> {
        let chapters = project.chapters.iter();
        chapters
            .map(|chapter| {
                let store = DocumentStore::open(&chapter.inside(&project.folder)).unwrap();
                assert!(!store.was_left_open());
                store.document().id()
            })
            .collect()
    };
    let (one, other) = (ids(&first), ids(&second));
    assert_eq!(one.len(), 10);
    assert!(one.is_disjoint(&other));
}

#[test]
fn a_sample_that_cannot_be_written_leaves_nothing() {
    let folder = Folder::new();
    folder.write("file");
    assert!(write_sample_project(&folder.path().join("file"), AS_WRITTEN).is_err());
    assert_eq!(names_in(folder.path()), ["file"]);
}

#[test]
fn the_language_and_the_styles_come_with_it() {
    let sample = sample();
    assert_eq!(sample.settings["language"], "en-GB");
    assert!(!sample.settings.contains_key("styles"));
    let mut settings = sample.styles.to_settings();
    let own_styles = settings.keys().filter(|key| key.contains("Style/custom:"));
    assert_eq!(own_styles.count(), 4);
    settings.insert("language".to_owned(), "en-GB".into());
    settings.insert(
        "dictionary".to_owned(),
        sample.settings["dictionary"].clone(),
    );
    assert_eq!(settings, sample.settings);
    let named = |names: Vec<Option<String>>, wanted: &str| {
        names.iter().any(|name| name.as_deref() == Some(wanted))
    };
    let Styles {
        paragraphs,
        characters,
        boxes,
        ..
    } = &sample.styles;
    let paragraph_names = paragraphs.keys().map(|key| paragraphs.name(key)).collect();
    assert!(named(paragraph_names, "Remark"));
    let character_names: Vec<_> = characters.keys().map(|key| characters.name(key)).collect();
    assert!(named(character_names.clone(), "Key") && named(character_names, "Command"));
    let box_names = boxes.keys().map(|key| boxes.name(key)).collect();
    assert!(named(box_names, "Try it"));
    for node in sample.paragraphs() {
        assert!(paragraphs.contains(node.style), "{:?}", node.style);
    }
    let own = sample.paragraphs();
    assert!(
        own.filter(|node| matches!(node.style, StyleRef::Custom(_)))
            .count()
            > 0
    );
}

#[test]
fn links_lead_to_chapters_and_headings_of_the_same_copy() {
    let sample = sample();
    let (mut links, mut headings) = (0, 0);
    for (text, run) in sample.runs() {
        let Some(address) = &run.marks.link else {
            continue;
        };
        let Some(place) = ProjectPlace::of_link(address) else {
            assert!(address.starts_with("https://"), "{address}");
            continue;
        };
        links += 1;
        let mut chapters = sample.chapters.iter();
        let target = chapters.find(|(_, document, _)| document.id() == place.document);
        let (chapter, document, _) = target.unwrap_or_else(|| panic!("{text}"));
        match place.paragraph {
            Some(paragraph) => {
                headings += 1;
                let heading = document.node(paragraph).unwrap();
                assert_eq!(heading.text().unwrap().as_str(), text);
            }
            None => assert!(chapter.title().ends_with(&text), "{text}"),
        }
    }
    assert!(links >= 9, "{links}");
    assert!(headings > 0);
}

#[test]
fn every_key_in_the_text_still_does_what_the_text_says() {
    let leader = Leader::standard();
    for (key, command) in KEYS {
        assert!(Command::find(command).is_some(), "{command}");
        let command = Command::find(command).unwrap();
        let shortcuts = command.default_shortcuts_on(System::Other);
        let has_key = shortcuts
            .iter()
            .any(|shortcut| shortcut.written_on(System::Other) == *key);
        assert!(has_key, "{key} is not a key of {}", command.id);
    }
    for (keys, command) in LEADER_KEYS {
        assert_eq!(leader.keys_of(command).as_deref(), Some(*keys));
    }
    let named = [KEYS, LEADER_KEYS].concat();
    let mut known: BTreeSet<String> = named.iter().map(|(key, _)| (*key).to_owned()).collect();
    known.extend(KEYS_WITHOUT_A_COMMAND.map(str::to_owned));
    known.insert(spelled(&DEFAULT_LEADER.to_string()));
    assert_eq!(sample().written_in("Key"), known);
}

#[test]
fn a_mac_gets_its_own_keys_and_nothing_else_changes() {
    let (written, on_mac) = (sample(), spelled_sample(FOR_A_MAC));
    let keys = written.written_in("Key").into_iter();
    let keys: BTreeSet<String> = keys.map(|key| key_for(System::Mac, &key)).collect();
    assert_eq!(on_mac.written_in("Key"), keys);
    assert!(keys.contains("Cmd+Option+0") && !keys.contains("Alt+0"));
    assert_eq!(on_mac.written_in("Command"), written.written_in("Command"));
    let text = |sample: &Sample| -> String {
        let paragraphs = sample.paragraphs().filter_map(Node::text);
        paragraphs
            .map(|text| text.as_str().to_owned() + "\n")
            .collect()
    };
    let (written, on_mac) = (text(&written), text(&on_mac));
    assert_eq!(written.lines().count(), on_mac.lines().count());
    assert!(written.contains("Hold Ctrl and click"));
    assert!(on_mac.contains("Hold Cmd and click") && !on_mac.contains("Hold Ctrl"));
}

#[test]
fn every_command_in_the_text_exists() {
    let commands = sample().written_in("Command");
    assert!(commands.len() > 25, "{}", commands.len());
    for name in &commands {
        assert!(
            COMMANDS.iter().any(|command| command.title == name),
            "{name}"
        );
    }
}

#[test]
fn every_picture_can_be_shown() {
    let sample = sample();
    let mut count = 0;
    for (_, document, assets) in &sample.chapters {
        let written = to_json(document, &Assets::new()).replace(": ", ":");
        for (id, asset) in assets {
            let shown = decoded(asset).unwrap();
            let size = [("pixelWidth", shown.width), ("pixelHeight", shown.height)];
            for place in written.split(id.as_str()).skip(1) {
                let place: String = place.chars().take(LONGEST_PICTURE_ENTRY).collect();
                for (name, pixels) in size {
                    assert!(place.contains(&format!("\"{name}\":{pixels}")), "{place}");
                }
            }
            count += 1;
        }
    }
    assert_eq!(count, 2);
}

#[test]
fn every_feature_is_shown() {
    let sample = sample();
    let chapters = sample.chapters.iter();
    let written: String = chapters
        .map(|(_, document, _)| to_json(document, &Assets::new()))
        .collect();
    let written = written.replace(": ", ":");
    let missing: Vec<&&str> = FEATURES
        .iter()
        .filter(|feature| !written.contains(**feature))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    let sheet = StyleSheet::new(sample.styles.clone());
    let looks = sample.paragraphs().map(|node| {
        let look = sheet.resolved().paragraph_of(node);
        (look.indent_start > 0.0, look.first_line_indent)
    });
    let looks: Vec<_> = looks.collect();
    assert!(
        looks
            .iter()
            .any(|(is_indented, first)| *is_indented && *first == 0.0)
    );
    assert!(
        looks
            .iter()
            .any(|(is_indented, first)| *is_indented && *first < 0.0)
    );
    assert!(
        looks
            .iter()
            .any(|(is_indented, first)| !is_indented && *first > 0.0)
    );
}

#[test]
fn the_formulas_in_the_table_are_worked_out() {
    let sample = sample();
    let mut count = 0;
    for (_, document, _) in &sample.chapters {
        let tables = document.roots().iter().filter_map(|id| document.table(*id));
        for table in tables {
            for (cell, result) in document.formula_results(&table) {
                let paragraph = document.siblings(Some(cell))[0];
                let shown = document.node(paragraph).unwrap().text().unwrap();
                assert_eq!(shown.as_str(), result);
                count += 1;
            }
        }
    }
    assert_eq!(count, 5);
}

#[test]
fn what_the_text_asks_the_reader_to_try_works() {
    let sample = sample();
    let chapters = sample.project.chapters.iter();
    let found = best_matches("tab", chapters, |chapter| chapter.title());
    assert_eq!(found[0].0.title(), "4 Tables");
    let code = sample.written_in("Code");
    let (find, replace) = (r"(\w+) (\w+)", "$2, $1");
    assert!(code.contains(find) && code.contains(replace));
    let options = Options {
        regular_expression: true,
        ..Options::default()
    };
    let pattern = Pattern::compile(find, options).unwrap();
    let replaced = pattern.replace("Ada Lovelace", replace).unwrap();
    assert_eq!(replaced[0].text, "Lovelace, Ada");
}

fn chapter_about_extensions(sample: &Sample) -> &Document {
    let mut chapters = sample.chapters.iter();
    let chapter = chapters.find(|(path, _, _)| path.title() == "9 Included extensions");
    &chapter.unwrap().1
}

#[test]
fn a_table_of_contents_lists_every_other_chapter() {
    let sample = sample();
    let styles = StyleSheet::new(sample.styles.clone());
    let all = sample.chapters.iter().map(|(path, document, _)| {
        ChapterHeadings::of(document, path.title().into(), styles.resolved())
    });
    let all: Vec<_> = all.collect();
    let (path, document, _) = sample.chapters.last().unwrap();
    assert_eq!(path.title(), "Contents");
    let mut blocks = document.blocks();
    let contents = blocks.find(|node| node.lists_project()).unwrap();
    let headings = Headings::of(document, styles.resolved(), &all);
    let shown: Vec<_> = headings.shown(contents).collect();
    for (chapter, headings) in sample.project.chapters.iter().zip(&all) {
        let title = headings.title.as_ref();
        let is_shown = shown
            .iter()
            .any(|entry| title.is_some_and(|title| title.heading == entry.heading));
        assert_eq!(is_shown, chapter != path, "{}", chapter.title());
    }
    assert!(shown.iter().any(|entry| entry.title == "Table styles"));
}

#[test]
fn every_included_extension_has_a_heading_in_its_chapter() {
    let sample = sample();
    let document = chapter_about_extensions(&sample);
    let headings = document.paragraphs();
    let headings = headings.filter(|node| node.style == StyleRef::Heading(1));
    let headings: Vec<&str> = headings.map(|node| node.text().unwrap().as_str()).collect();
    for extension in INCLUDED_EXTENSIONS {
        let title = format!("{}: ", extension.name);
        assert!(
            headings.iter().any(|heading| heading.starts_with(&title)),
            "{}",
            extension.name
        );
    }
}

#[test]
fn the_example_of_revisions_has_two_versions_that_can_be_shown() {
    let sample = sample();
    let document = chapter_about_extensions(&sample);
    let versions = Versions::of(document);
    let names: Vec<&str> = versions.list.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["Players", "Game master"]);
    assert_eq!(versions.shown, Some(versions.list[0].id));
    assert!(!versions.list[0].is_changed(document));
    let start = Selection::at(Position::new(document.first_block().unwrap().id, 0));
    let edit = show_version(document, start, versions.list[1].id).unwrap();
    let players = document.plain_text();
    let master = document.apply(&edit).unwrap().plain_text();
    assert!(!players.contains("The key is in the desk") && players.contains("Something is"));
    assert!(master.contains("The key is in the desk") && master.contains("A cat is"));
    assert!(players.contains("two chairs") && master.contains("two chairs"));
}

#[test]
fn the_spelling_of_the_sample_is_right() {
    let sample = sample();
    let text = |name: &str| sample.settings.get(name).cloned().unwrap_or_default();
    let own = text("dictionary");
    let own = own.as_array().into_iter().flatten();
    let own = own.filter_map(|word| word.as_str()).collect();
    let wanted = Wanted {
        language: text("language").as_str().unwrap().into(),
        own_words: Arc::new(own),
    };
    let documents = sample.chapters.iter().map(|(_, document, _)| document);
    let unknown = count_unknown(documents, &wanted).into_iter();
    let unknown: Vec<String> = unknown.map(|unknown| unknown.word).collect();
    assert_eq!(unknown, [""; 0]);
}
