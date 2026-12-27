use gpui::{App, Global, PathPromptOptions, Task};
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub type Chosen = Result<Option<PathBuf>, String>;

pub type ChosenFiles = Result<Vec<PathBuf>, String>;

pub trait FileDialogs {
    fn choose_files(&self, prompt: &str, cx: &mut App) -> Task<ChosenFiles>;
    fn choose_file(&self, prompt: &str, cx: &mut App) -> Task<Chosen>;
    fn choose_folder(&self, prompt: &str, cx: &mut App) -> Task<Chosen>;
    fn choose_new_path(&self, folder: &Path, name: &str, cx: &mut App) -> Task<Chosen>;
}

pub struct SystemDialogs;

struct CurrentDialogs(Rc<dyn FileDialogs>);

impl Global for CurrentDialogs {}

pub fn use_dialogs(dialogs: impl FileDialogs + 'static, cx: &mut App) {
    cx.set_global(CurrentDialogs(Rc::new(dialogs)));
}

pub fn dialogs(cx: &App) -> Rc<dyn FileDialogs> {
    cx.try_global::<CurrentDialogs>()
        .map_or_else(|| Rc::new(SystemDialogs) as _, |current| current.0.clone())
}

fn choose_one(is_file: bool, prompt: &str, cx: &mut App) -> Task<Chosen> {
    let answer = cx.prompt_for_paths(PathPromptOptions {
        files: is_file,
        directories: !is_file,
        multiple: false,
        prompt: Some(prompt.to_owned().into()),
    });
    cx.spawn(async move |_| match answer.await {
        Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Ok(None),
    })
}

impl FileDialogs for SystemDialogs {
    fn choose_files(&self, prompt: &str, cx: &mut App) -> Task<ChosenFiles> {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(prompt.to_owned().into()),
        });
        cx.spawn(async move |_| match answer.await {
            Ok(Ok(paths)) => Ok(paths.unwrap_or_default()),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Ok(Vec::new()),
        })
    }

    fn choose_file(&self, prompt: &str, cx: &mut App) -> Task<Chosen> {
        choose_one(true, prompt, cx)
    }

    fn choose_folder(&self, prompt: &str, cx: &mut App) -> Task<Chosen> {
        choose_one(false, prompt, cx)
    }

    fn choose_new_path(&self, folder: &Path, name: &str, cx: &mut App) -> Task<Chosen> {
        let answer = cx.prompt_for_new_path(folder, Some(name));
        cx.spawn(async move |_| match answer.await {
            Ok(Ok(path)) => Ok(path),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Ok(None),
        })
    }
}
