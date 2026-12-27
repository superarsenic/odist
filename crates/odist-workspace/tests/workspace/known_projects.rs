use crate::computer_settings::Computer;
use crate::path;
use odist_workspace::{Panes, ProjectPath, SplitDirection};
use std::path::PathBuf;

const MOST_SHOWN: usize = 12;
const MOST_REMEMBERED: usize = 100;

fn project(computer: &Computer, name: &str) -> PathBuf {
    for chapter in ["One.odist", "Part/Two.odist"] {
        computer.0.write(&format!("{name}/{chapter}"));
    }
    computer.0.path().join(name)
}

fn chapters(panes: &Panes) -> Vec<Option<ProjectPath>> {
    let panes = panes.all().into_iter();
    panes.map(|pane| pane.chapter.cloned()).collect()
}

fn two_panes() -> Panes {
    let mut panes = Panes::plain(Some(path("One.odist")));
    assert!(panes.split(SplitDirection::Down));
    panes.show(path("Part/Two.odist"));
    panes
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
fn a_forgotten_project_leaves_nothing_behind_and_can_come_back() {
    let computer = Computer::new();
    let window = computer.window();
    let [one, two] = ["one", "two"].map(|name| project(&computer, name));
    for opened in [&one, &two] {
        std::fs::write(opened.join("One.odist"), "").unwrap();
        window.remember_project(opened);
        window.keep_view(opened, &two_panes());
    }
    window.forget_project(&two.join(""));
    assert_eq!(window.recent_projects(), std::slice::from_ref(&one));
    assert!(window.view_of(&one).is_some());
    assert!(window.view_of(&two).is_none());
    window.close().unwrap();
    let again = computer.window();
    assert_eq!(again.recent_projects(), std::slice::from_ref(&one));
    again.remember_project(&two);
    assert_eq!(again.recent_projects(), [two, one]);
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
    window.keep_view(&two, &Panes::plain(Some(path("One.odist"))));
    window.close().unwrap();
    let window = computer.window();
    let view = window.view_of(&one).unwrap();
    assert_eq!(view.to_json(), two_panes().to_json());
    assert_eq!(view.active_chapter(), Some(&path("Part/Two.odist")));
    let view = window.view_of(&two).unwrap();
    assert_eq!(chapters(&view), [Some(path("One.odist"))]);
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
    std::fs::remove_file(project.join("Part/Two.odist")).unwrap();
    let view = window.view_of(&project).unwrap();
    assert_eq!(chapters(&view), [Some(path("One.odist"))]);
    std::fs::remove_file(project.join("One.odist")).unwrap();
    assert_eq!(window.view_of(&project), None);
}
