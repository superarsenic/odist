use gpui::{App, Global};
use std::path::Path;
use std::sync::Arc;

pub trait Trash: Send + Sync {
    fn throw_away(&self, file: &Path) -> Result<(), String>;
}

pub struct SystemTrash;

struct CurrentTrash(Arc<dyn Trash>);

impl Global for CurrentTrash {}

pub fn use_trash(trash: impl Trash + 'static, cx: &mut App) {
    cx.set_global(CurrentTrash(Arc::new(trash)));
}

pub fn trash(cx: &App) -> Arc<dyn Trash> {
    cx.try_global::<CurrentTrash>()
        .map_or_else(|| Arc::new(SystemTrash) as _, |current| current.0.clone())
}

impl Trash for SystemTrash {
    fn throw_away(&self, file: &Path) -> Result<(), String> {
        trash::delete(file).map_err(|error| error.to_string())
    }
}
