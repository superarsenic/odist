use super::EditorView;
use gpui::{AsyncApp, BackgroundExecutor, WeakEntity};
use scribe_layout::Pool;

pub struct LayoutPool {
    pub background: BackgroundExecutor,
    pub app: AsyncApp,
    pub view: WeakEntity<EditorView>,
}

impl Pool for LayoutPool {
    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        let finished = self.background.spawn(async move { job() });
        let view = self.view.clone();
        self.app
            .spawn(async move |cx| {
                finished.await;
                let _ = view.update(cx, EditorView::take_finished_layout);
            })
            .detach();
    }
}
