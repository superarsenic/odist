use gpui::{AsyncApp, BackgroundExecutor, Context, WeakEntity};
use scribe_layout::Pool;

pub struct LayoutPool<V> {
    pub background: BackgroundExecutor,
    pub app: AsyncApp,
    pub view: WeakEntity<V>,
    pub take_finished: fn(&mut V, &mut Context<V>),
}

impl<V: 'static> Pool for LayoutPool<V> {
    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        let finished = self.background.spawn(async move { job() });
        let view = self.view.clone();
        let take_finished = self.take_finished;
        self.app
            .spawn(async move |cx| {
                finished.await;
                let _ = view.update(cx, take_finished);
            })
            .detach();
    }
}
