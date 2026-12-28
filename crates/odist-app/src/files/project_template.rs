use super::project::chosen;
use super::{Problem, Project, ProjectEvent, title};
use crate::platform::dialogs;
use gpui::{AppContext, Context, Window};
use odist_workspace::{ProjectTemplate, TEMPLATE_ENDING};
use std::path::Path;

const NAME_OF_EARLIER: &str = "look-before-template.odist-template";
const NOT_SAVED: &str = "The template was not saved";
const NOT_APPLIED: &str = "The template was not applied";

fn write(template: &ProjectTemplate, path: &Path) -> Result<(), String> {
    template
        .write(path)
        .map_err(|error| format!("{} can't be written: {error}", path.display()))
}

impl Project {
    fn template(&self) -> ProjectTemplate {
        ProjectTemplate {
            styles: self.styles().clone(),
            setup: self.page_setup().clone(),
        }
    }

    pub fn save_template(&self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.folder().map(title).unwrap_or_default();
        let name = format!("{name}.{TEMPLATE_ENDING}");
        let choosing = dialogs(cx).choose_new_path(&self.documents_folder(), &name, cx);
        cx.spawn_in(window, async move |project, cx| {
            let path = chosen(choosing.await, &project, cx)?;
            let writing = project.update(cx, |project, cx| {
                let template = project.template();
                cx.background_spawn(async move {
                    write(&template, &path)
                        .map(|()| format!("Template saved to {}.", path.display()))
                })
            });
            let written = writing.ok()?.await;
            let told = project.update(cx, |_, cx| tell(written, NOT_SAVED, cx));
            told.ok()
        })
        .detach();
    }

    pub fn apply_template(&self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = dialogs(cx).choose_file("Apply", cx);
        let folder = self.folder().map(Path::to_owned);
        cx.spawn_in(window, async move |project, cx| {
            let path = chosen(choosing.await, &project, cx)?;
            let preparing = project.update(cx, |project, cx| {
                let earlier = project.template();
                let kept = project.data_folder().join(NAME_OF_EARLIER);
                cx.background_spawn(async move {
                    let template = ProjectTemplate::read(&path).map_err(|error| error.to_string());
                    let template = template?;
                    write(&earlier, &kept)?;
                    Ok((template, kept))
                })
            });
            let prepared: Result<_, String> = preparing.ok()?.await;
            let used = project.update(cx, |project, cx| {
                if project.folder() != folder.as_deref() {
                    return;
                }
                let done = prepared.map(|(template, kept)| {
                    project.change_styles(
                        |styles| *styles = template.styles.with_own_styles_of(styles),
                        cx,
                    );
                    project.change_page_setup(|setup| *setup = template.setup, cx);
                    let kept = kept.display();
                    format!("Template applied. The earlier look is in {kept}.")
                });
                tell(done, NOT_APPLIED, cx);
            });
            used.ok()
        })
        .detach();
    }
}

fn tell(done: Result<String, String>, title: &str, cx: &mut Context<Project>) {
    cx.emit(match done {
        Ok(text) => ProjectEvent::Message(text.into()),
        Err(reason) => ProjectEvent::Problem(Problem::plain(title, reason)),
    });
}
