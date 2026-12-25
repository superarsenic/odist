use super::computer::free_path;
use super::problem::{Choice, Problem, Remedy, in_plain_words, name_of};
use scribe_store::{ImportedProject, StoreError};
use scribe_workspace::ProjectPath;
use std::path::{Path, PathBuf};

const CURRENT_CHAPTER: &str = "state.currentChapter";
const MOST_NAMED: usize = 12;

pub fn offer_to_copy(from: &Path) -> Problem {
    let to = place_for_copy(from);
    Problem {
        title: format!(
            "“{}” was made with the earlier version of scribe",
            title(from)
        ),
        text: format!(
            "This version writes in a copy, a new folder named “{}” beside the old one. \
             The old project stays as it is.",
            title(&to)
        ),
        choices: vec![
            Choice {
                label: "Not now",
                remedy: Remedy::None,
            },
            Choice {
                label: "Make the copy and open it",
                remedy: Remedy::Import {
                    from: from.to_owned(),
                    to,
                },
            },
        ],
    }
}

pub fn title(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

fn place_for_copy(from: &Path) -> PathBuf {
    let parent = from.parent().unwrap_or(from);
    free_path(parent, &format!("{} copy", title(from)), "")
}

pub fn not_copied(from: &Path, error: &StoreError) -> Problem {
    let text = match error {
        StoreError::InUse => "It is open in another window or program. Close it in the earlier \
             version of scribe and try again."
            .into(),
        error => in_plain_words(error),
    };
    let mut problem = Problem::plain(format!("“{}” was not copied", title(from)), text);
    problem.choices.push(Choice {
        label: "Try again",
        remedy: Remedy::Import {
            from: from.to_owned(),
            to: place_for_copy(from),
        },
    });
    problem
}

pub fn chapter_open_before(imported: &ImportedProject) -> Option<ProjectPath> {
    ProjectPath::new(imported.former_state.get(CURRENT_CHAPTER)?)
}

pub fn what_was_left_out(to: &Path, imported: &ImportedProject) -> Option<Problem> {
    let mut lines = Vec::new();
    for (chapter, error) in &imported.missing_chapters {
        lines.push(format!(
            "“{}” was not copied. {}",
            name_of(chapter),
            in_plain_words(error)
        ));
    }
    for (chapter, left_out) in &imported.incomplete_chapters {
        let parts: Vec<String> = left_out.iter().map(ToString::to_string).collect();
        lines.push(format!("“{}”: {}.", name_of(chapter), parts.join("; ")));
    }
    for (folder, _) in &imported.unreadable_folders {
        lines.push(format!("The folder “{}” can't be read.", folder.display()));
    }
    if let Some(error) = &imported.project_file_problem {
        lines.push(format!(
            "The styles and page setup were not copied. {}",
            in_plain_words(error)
        ));
    }
    lines.extend(
        imported
            .left_out_settings
            .iter()
            .map(|left| format!("In the project: {left}.")),
    );
    for file in imported.other_files.iter().chain(&imported.links) {
        lines.push(format!("“{}” was not copied.", file.display()));
    }
    if lines.is_empty() {
        return None;
    }
    let more = lines.len().saturating_sub(MOST_NAMED);
    lines.truncate(MOST_NAMED);
    if more > 0 {
        lines.push(format!("And {more} more."));
    }
    let count = imported.chapters;
    let chapters = if count == 1 { "chapter" } else { "chapters" };
    let title = format!("“{}” has {count} {chapters}, but not everything", title(to));
    lines.push("The old project still has all of it.".into());
    Some(Problem::plain(title, lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use scribe_store::LeftOut;

    #[test]
    fn a_complete_copy_needs_no_explanation_and_a_lack_is_named() {
        let to = Path::new("Novel copy");
        let mut imported = ImportedProject {
            chapters: 3,
            ..ImportedProject::default()
        };
        assert_eq!(what_was_left_out(to, &imported), None);
        imported.missing_chapters =
            vec![("Büch.scribe".into(), StoreError::Unreadable("x".into()))];
        imported.incomplete_chapters = vec![("Two.scribe".into(), vec![LeftOut::Characters(4)])];
        imported.other_files = (0..20).map(|n| format!("{n}.png").into()).collect();
        let problem = what_was_left_out(to, &imported).unwrap();
        assert!(problem.title.contains("3 chapters"));
        for part in ["“Büch”", "“Two”: paragraph 4", "“0.png”", "And 10 more."] {
            assert!(problem.text.contains(part), "{part}: {}", problem.text);
        }
    }

    #[test]
    fn a_folder_with_a_dot_in_its_name_keeps_it() {
        assert_eq!(title(Path::new("books/Vol. 2")), "Vol. 2");
    }
}
