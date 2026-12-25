use super::import_project;
use crate::faults::{CHILD_STEP, ENDED_ON_PURPOSE, Folder, child, child_file};
use crate::files::interruption::{Effect, plan, was_reached};
use crate::{DocumentStore, ProjectFile, Settings, SettingsKind};
use std::fs;
use std::path::{Path, PathBuf};

const CHAPTERS: [&str; 2] = ["one.scribe", "part/two.scribe"];

fn former_project(folder: &Folder) -> PathBuf {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/former");
    let project = folder.file("old");
    fs::create_dir_all(project.join("part")).unwrap();
    for chapter in CHAPTERS {
        fs::copy(samples.join("v2.scribe"), project.join(chapter)).unwrap();
    }
    let file = project.join("project.scribe-project");
    fs::copy(samples.join("v2.scribe-project"), file).unwrap();
    project
}

fn is_whole(folder: &Folder) -> bool {
    let project = folder.file("new");
    if !project.exists() {
        return false;
    }
    for chapter in CHAPTERS {
        DocumentStore::open(&project.join(chapter)).unwrap();
    }
    let file = project.join("project.scribe-project");
    let file = ProjectFile::open(&file, &folder.file("work"), SettingsKind::Project).unwrap();
    assert_ne!(file.settings(), Settings::new());
    true
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<String> = names.collect();
    names.sort();
    names
}

#[test]
fn an_import_that_fails_anywhere_leaves_nothing_behind() {
    for step in 0.. {
        let folder = Folder::new();
        let project = former_project(&folder);
        plan(step, Effect::Failure);
        let imported = import_project(&project, &folder.file("new"), &folder.file("work"), None);
        let was_reached = was_reached();
        let is_complete = imported.as_ref().is_ok_and(|imported| {
            imported.missing_chapters.is_empty() && imported.project_file_problem.is_none()
        });
        if is_complete {
            assert!(is_whole(&folder));
        } else if imported.is_err() {
            assert_eq!(names_in(&folder.0), ["old", "work"], "step {step}");
        }
        assert!(was_reached || is_complete);
        if !was_reached {
            assert!(step > 20, "{step}");
            break;
        }
    }
}

#[test]
fn a_program_that_ends_while_importing_leaves_no_half_project() {
    if let Some(project) = child_file() {
        let step = std::env::var(CHILD_STEP).unwrap().parse().unwrap();
        plan(step, Effect::ProcessEnd(ENDED_ON_PURPOSE));
        let folder = project.parent().unwrap();
        import_project(&project, &folder.join("new"), &folder.join("work"), None).unwrap();
        return;
    }
    let test = "import::faults::a_program_that_ends_while_importing_leaves_no_half_project";
    for step in 0.. {
        let folder = Folder::new();
        let project = former_project(&folder);
        let ended = child(test, &project, step).status().unwrap();
        let is_whole = is_whole(&folder);
        if ended.success() {
            assert!(is_whole && step > 20);
            break;
        }
        assert_eq!(ended.code(), Some(ENDED_ON_PURPOSE), "step {step}");
        if !is_whole {
            import_project(&project, &folder.file("new"), &folder.file("work"), None).unwrap();
        }
    }
}
