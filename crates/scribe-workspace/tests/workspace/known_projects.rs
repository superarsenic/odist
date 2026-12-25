use crate::computer_settings::Computer;
use crate::path;
use scribe_workspace::{ComputerSettings, Panes, ProjectPath, SplitDirection};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MOST_SHOWN: usize = 12;
const MOST_REMEMBERED: usize = 100;
const SPLITS: &str = "{\"split\":\"right\",\"share\":0.6,\"first\":{\"chapter\":\
    \"One.scribe\"},\"second\":{\"chapter\":\"Part/Two.scribe\",\"active\":true}}";

fn project(computer: &Computer, name: &str) -> PathBuf {
    for chapter in ["One.scribe", "Part/Two.scribe"] {
        computer.0.write(&format!("{name}/{chapter}"));
    }
    computer.0.path().join(name)
}

fn chapters(panes: &Panes) -> Vec<Option<ProjectPath>> {
    let panes = panes.all().into_iter();
    panes.map(|pane| pane.chapter.cloned()).collect()
}

fn two_panes() -> Panes {
    let mut panes = Panes::plain(Some(path("One.scribe")));
    assert!(panes.split(SplitDirection::Down));
    panes.show(path("Part/Two.scribe"));
    panes
}

fn former(state: &[(&str, &str)]) -> BTreeMap<String, String> {
    let state = state.iter();
    state
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn taken_over(window: &ComputerSettings, project: &Path, state: &[(&str, &str)]) -> Option<Panes> {
    window.take_over_former_view(project, &former(state));
    window.view_of(project)
}

#[test]
fn the_last_opened_project_comes_first_and_only_once() {
    let computer = Computer::new();
    let window = computer.window();
    let [one, two] = ["Büch 1", "Büch 2"].map(|name| project(&computer, name));
    for opened in [&one, &two, &one] {
        window.remember_project(opened);
    }
    assert_eq!(window.recent_projects(), [one.clone(), two.clone()]);
    window.remember_project(&two.join(""));
    assert_eq!(window.recent_projects(), [two.clone(), one.clone()]);
    window.close().unwrap();
    assert_eq!(computer.window().recent_projects(), [two, one]);
}

#[test]
fn a_missing_project_is_not_shown_and_comes_back_with_its_folder() {
    let computer = Computer::new();
    let window = computer.window();
    let away = computer.0.path().join("away");
    window.remember_project(&away);
    assert!(window.recent_projects().is_empty());
    std::fs::create_dir(&away).unwrap();
    assert_eq!(window.recent_projects(), [away]);
}

#[test]
fn a_limited_number_of_projects_is_shown_and_remembered() {
    let computer = Computer::new();
    let window = computer.window();
    let oldest = project(&computer, "oldest");
    window.remember_project(&oldest);
    window.keep_view(&oldest, &two_panes());
    let projects: Vec<_> = (1..MOST_REMEMBERED)
        .map(|number| computer.0.path().join(number.to_string()))
        .collect();
    for project in &projects {
        std::fs::create_dir(project).unwrap();
        window.remember_project(project);
    }
    let shown = window.recent_projects();
    assert_eq!(shown.len(), MOST_SHOWN);
    assert_eq!(shown.first(), projects.last());
    assert!(window.view_of(&oldest).is_some());
    window.remember_project(&projects[0]);
    assert!(window.view_of(&oldest).is_some());
    window.remember_project(&computer.0.path().join("one more"));
    assert!(window.view_of(&oldest).is_none());
}

#[test]
fn each_project_has_its_own_open_chapter_and_splits() {
    let computer = Computer::new();
    let window = computer.window();
    let [one, two] = ["1", "2"].map(|name| project(&computer, name));
    assert_eq!(window.view_of(&one), None);
    window.keep_view(&one, &two_panes());
    window.keep_view(&two, &Panes::plain(Some(path("One.scribe"))));
    window.close().unwrap();
    let window = computer.window();
    let view = window.view_of(&one).unwrap();
    assert_eq!(view.to_json(), two_panes().to_json());
    assert_eq!(view.active_chapter(), Some(&path("Part/Two.scribe")));
    let view = window.view_of(&two).unwrap();
    assert_eq!(chapters(&view), [Some(path("One.scribe"))]);
    window.keep_view(&two, &Panes::plain(None));
    assert_eq!(window.view_of(&two), None);
}

#[test]
fn windows_with_different_projects_keep_both_views() {
    let computer = Computer::new();
    let [one, two] = ["1", "2"].map(|name| project(&computer, name));
    let windows = [computer.window(), computer.window()];
    for (window, project) in windows.iter().zip([&one, &two]) {
        window.remember_project(project);
        window.keep_view(project, &two_panes());
    }
    for window in windows {
        window.close().unwrap();
    }
    let window = computer.window();
    assert_eq!(window.recent_projects().len(), 2);
    assert!(window.view_of(&one).is_some() && window.view_of(&two).is_some());
}

#[test]
fn chapters_that_are_gone_are_not_opened() {
    let computer = Computer::new();
    let window = computer.window();
    let project = project(&computer, "1");
    window.keep_view(&project, &two_panes());
    std::fs::remove_file(project.join("Part/Two.scribe")).unwrap();
    let view = window.view_of(&project).unwrap();
    assert_eq!(chapters(&view), [Some(path("One.scribe"))]);
    std::fs::remove_file(project.join("One.scribe")).unwrap();
    assert_eq!(window.view_of(&project), None);
}

#[test]
fn an_imported_project_opens_where_the_cpp_version_left_it() {
    let computer = Computer::new();
    let window = computer.window();
    let project = project(&computer, "1");
    let state = [
        ("state.currentChapter", "Part/Two.scribe"),
        ("state.splits", SPLITS),
    ];
    let view = taken_over(&window, &project, &state).unwrap();
    let both = [path("One.scribe"), path("Part/Two.scribe")];
    assert_eq!(chapters(&view), both.clone().map(Some));
    assert_eq!(view.active_chapter(), Some(&both[1]));
    let share = view.dividers()[0].share;
    assert_eq!(share, 0.6);
    window.close().unwrap();
    let view = computer.window().view_of(&project).unwrap();
    assert_eq!(view.dividers()[0].share, share);
}

#[test]
fn the_open_chapter_counts_when_the_former_splits_say_nothing() {
    let computer = Computer::new();
    let window = computer.window();
    let project = project(&computer, "1");
    let chapter = ("state.currentChapter", "Part/Two.scribe");
    let gone = "{\"chapter\":\"gone.scribe\",\"active\":true}";
    for splits in ["", "{", "[]", gone] {
        let view = taken_over(&window, &project, &[chapter, ("state.splits", splits)]);
        assert_eq!(chapters(&view.unwrap()), [Some(path(chapter.1))]);
    }
    let view = taken_over(&window, &project, &[chapter]);
    assert_eq!(chapters(&view.unwrap()), [Some(path(chapter.1))]);
    for state in ["../1/One.scribe", "gone.scribe", ""] {
        let view = taken_over(&window, &project, &[("state.currentChapter", state)]);
        assert_eq!(view, None, "{state}");
    }
    assert_eq!(taken_over(&window, &project, &[]), None);
}
