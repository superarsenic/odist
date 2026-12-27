use super::problem::{Problem, in_plain_words, quoted, shortened};
use super::project::{Project, ProjectEvent};
use gpui::{AppContext, Context, Window};
use odist_store::{LeftOut, StoreError, name_for_rescued, rescue_document};
use std::path::{Path, PathBuf};

fn is_about_one_paragraph(left_out: &LeftOut) -> bool {
    matches!(
        left_out,
        LeftOut::Formatting(_) | LeftOut::Characters(_) | LeftOut::Attributes { .. }
    )
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).chain(['.']).collect()
}

fn lacks(left_out: &[LeftOut]) -> Vec<String> {
    let is_picture = |left: &&LeftOut| matches!(left, LeftOut::Picture(_));
    let pictures = left_out.iter().filter(is_picture).count();
    let others = left_out.iter().filter(|left| !is_picture(left));
    let (paragraphs, whole): (Vec<_>, Vec<_>) =
        others.partition(|left| is_about_one_paragraph(left));
    let mut lines: Vec<String> = whole
        .iter()
        .map(|left| sentence(&left.to_string()))
        .collect();
    match pictures {
        0 => {}
        1 => lines.push("A picture is damaged and missing.".into()),
        count => lines.push(format!("{count} pictures are damaged and missing.")),
    }
    lines.extend(paragraphs.iter().map(|left| sentence(&left.to_string())));
    lines
}

fn what_is_missing(damaged: &Path, rescued: &Path, left_out: &[LeftOut]) -> Option<Problem> {
    if left_out.is_empty() {
        return None;
    }
    let mut lines = shortened(lacks(left_out));
    lines.push(format!(
        "The damaged file {} is unchanged.",
        quoted(damaged)
    ));
    let title = format!("{} may not be complete", quoted(rescued));
    Some(Problem::plain(title, lines.join("\n")))
}

fn not_rescued(path: &Path, error: &StoreError) -> Problem {
    let text = match error {
        StoreError::Unreadable(_) | StoreError::NotAnOdistFile => {
            "Odist found no text in the file that it can still read. The file was not changed. \
             If you have a backup of it, use that."
                .into()
        }
        error => in_plain_words(error),
    };
    Problem::plain(format!("{} was not rescued", quoted(path)), text)
}

impl Project {
    pub(super) fn rescue(&self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let work_folder = self.work_folder();
        let damaged = path.clone();
        let rescuing = cx.background_spawn(async move {
            let rescued = name_for_rescued(&damaged);
            let left_out = rescue_document(&damaged, &rescued, &work_folder)?;
            Ok::<_, StoreError>((rescued, left_out))
        });
        cx.spawn_in(window, async move |project, cx| {
            let rescued = rescuing.await;
            let _ = project.update_in(cx, |project, window, cx| match rescued {
                Ok((rescued, left_out)) => {
                    let news = format!("The rescued text is in {}.", quoted(&rescued));
                    cx.emit(ProjectEvent::Message(news.into()));
                    if let Some(problem) = what_is_missing(&path, &rescued, &left_out) {
                        cx.emit(ProjectEvent::Problem(problem));
                    }
                    project.list_again(cx);
                    project.open_path(rescued, window, cx);
                }
                Err(error) => cx.emit(ProjectEvent::Problem(not_rescued(&path, &error))),
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(left_out: &[LeftOut]) -> String {
        let told = what_is_missing(Path::new("One.odist"), Path::new("Two.odist"), left_out);
        told.unwrap().text
    }

    #[test]
    fn a_complete_rescue_needs_no_explanation() {
        let (damaged, rescued) = (Path::new("One.odist"), Path::new("Two.odist"));
        assert_eq!(what_is_missing(damaged, rescued, &[]), None);
    }

    #[test]
    fn pictures_are_counted_and_not_named_by_their_number_in_the_file() {
        let picture = |name: &str| LeftOut::Picture(name.to_owned());
        assert!(told(&[picture("3fa9")]).starts_with("A picture is damaged"));
        let text = told(&[picture("3fa9"), picture("77b0")]);
        assert!(text.starts_with("2 pictures are damaged"));
        assert!(!text.contains("3fa9"));
    }

    #[test]
    fn missing_text_is_told_before_a_long_list_of_single_paragraphs() {
        let mut left_out: Vec<_> = (1..=30).map(LeftOut::Formatting).collect();
        left_out.push(LeftOut::Paragraphs);
        let text = told(&left_out);
        assert!(text.starts_with("A part of the text lies in a damaged place"));
        assert!(text.contains("And 19 more."));
        assert!(text.ends_with("The damaged file “One” is unchanged."));
    }
}
