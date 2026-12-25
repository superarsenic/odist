mod sample_table;
mod table_drawing;
mod words;

use crate::borders::{BorderLine, BorderPicker, LineKind};
use crate::editor::{EditorView, Notice, Page};
use crate::keys::Keyboard;
use crate::message_bar::MessageBar;
use crate::start::after_first_frame;
use crate::theme::Theme;
use gpui::{
    App, AppContext, Bounds, Context, Entity, Focusable, IntoElement, ParentElement, Render,
    Result, Styled, Subscription, Task, Window, WindowBounds, WindowHandle, WindowOptions, div, px,
    size,
};
use gpui_component::Root;
use scribe_core::{Document, PageSetup};
use scribe_text::{FontSources, Fonts, Typesetter};
use std::rc::Rc;

pub use sample_table::{Place, SampleTable, SampleTarget};
pub use table_drawing::table_drawing;
pub use words::{LAST_SENTENCE, sample_chapter};

const TITLE: &str = "scribe trial – nothing is saved";
const WINDOW_WIDTH: f32 = 1120.0;
const WINDOW_HEIGHT: f32 = 760.0;
const SIDE_WIDTH: f32 = 320.0;
const ROWS: usize = 3;
const COLUMNS: usize = 3;

pub struct Trial {
    editor: Entity<EditorView>,
    table: Entity<SampleTable>,
    picker: Entity<BorderPicker>,
    _keyboard: Entity<Keyboard<EditorView>>,
    messages: Entity<MessageBar>,
    _redraw: Subscription,
    _notices: Subscription,
}

impl Trial {
    pub fn new(
        chapter: Document,
        typesetter: Typesetter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let line = BorderLine {
            kind: LineKind::Solid,
            width: 0.5,
            color: None,
        };
        let table = cx.new(|_| SampleTable::new(ROWS, COLUMNS, line));
        let target = Rc::new(SampleTarget(table.clone()));
        let page = Page::new(chapter, typesetter).on_paper(&PageSetup::default());
        let editor = cx.new(|cx| EditorView::new(page, window, cx));
        let focus = editor.focus_handle(cx);
        window.focus(&focus, cx);
        let messages = cx.new(|_| MessageBar::default());
        Self {
            _notices: cx.subscribe(&editor, |trial, _, notice: &Notice, cx| {
                let text = notice.text();
                trial.messages.update(cx, |bar, cx| bar.show(text, cx));
            }),
            messages,
            _keyboard: Keyboard::listen(&editor, window, cx),
            editor,
            picker: cx.new(|cx| BorderPicker::new(target, window, cx)),
            _redraw: cx.observe(&table, |_, _, cx| cx.notify()),
            table,
        }
    }

    pub fn editor(&self) -> &Entity<EditorView> {
        &self.editor
    }

    pub fn messages(&self) -> &Entity<MessageBar> {
        &self.messages
    }
}

impl Render for Trial {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let side = div()
            .w(px(SIDE_WIDTH))
            .h_full()
            .flex_none()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .bg(theme.surface)
            .border_l_1()
            .border_color(theme.border)
            .child(self.picker.clone())
            .child(
                div()
                    .flex()
                    .justify_center()
                    .child(table_drawing(self.table.clone(), cx)),
            );
        div()
            .size_full()
            .flex()
            .bg(theme.background)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(self.editor.clone())
                    .child(
                        div()
                            .absolute()
                            .bottom(px(16.0))
                            .left(px(16.0))
                            .child(self.messages.clone()),
                    ),
            )
            .child(side)
    }
}

pub fn open(chapter: Document, cx: &mut App) -> Task<Result<WindowHandle<Root>>> {
    let extent = size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, extent, cx))),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        window.set_window_title(TITLE);
        let fonts = Fonts::new(FontSources::BundledAndSystem);
        after_first_frame(window, {
            let fonts = fonts.clone();
            move |cx| {
                let reading = cx.background_spawn(async { fonts.read_every_family() });
                reading.detach();
            }
        });
        let typesetter = Typesetter::new(fonts);
        let trial = cx.new(|cx| Trial::new(chapter, typesetter, window, cx));
        cx.new(|cx| Root::new(trial, window, cx))
    })
}
