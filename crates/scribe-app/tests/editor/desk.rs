use gpui::{
    App, Bounds, ElementInputHandler, Entity, Focusable, Pixels, PlatformInputHandler, Point,
    TestAppContext, VisualTestContext, point, px, size,
};
use scribe_app::commands::Run;
use scribe_app::editor::{EditorView, Page};
use scribe_app::keys::Keyboard;
use scribe_app::platform::{Clipboard, clipboard, use_clipboard};
use scribe_app::start::prepare;
use scribe_core::edit::table_from_tabs;
use scribe_core::{
    Document, DocumentParts, Id, Look, Marks, Node, PageSetup, Position, Selection, StyleRef, Text,
};
use scribe_text::Typesetter;
use std::cell::RefCell;
use std::ops::Range;
use std::sync::Arc;

pub struct Desk {
    pub view: Entity<EditorView>,
    _keyboard: Entity<Keyboard<EditorView>>,
    pub cx: VisualTestContext,
}

impl Desk {
    pub fn new(paragraphs: &[&str], cx: &mut TestAppContext) -> Self {
        let nodes = paragraphs
            .iter()
            .map(|text| Node::paragraph(Text::plain(text)))
            .collect();
        Self::of_nodes(nodes, cx)
    }

    pub fn of_nodes(nodes: Vec<Node>, cx: &mut TestAppContext) -> Self {
        Self::laid_out(
            nodes,
            &PageSetup {
                pageless: true,
                ..PageSetup::default()
            },
            cx,
        )
    }

    pub fn on_pages(nodes: Vec<Node>, cx: &mut TestAppContext) -> Self {
        Self::laid_out(nodes, &PageSetup::default(), cx)
    }

    fn laid_out(nodes: Vec<Node>, setup: &PageSetup, cx: &mut TestAppContext) -> Self {
        let parts = DocumentParts::in_order(Id::generate(), nodes);
        Self::showing(Document::from_parts(parts).unwrap(), setup, cx)
    }

    pub fn of_cells(tabbed: &str, cx: &mut TestAppContext) -> Self {
        let setup = PageSetup {
            pageless: true,
            ..PageSetup::default()
        };
        Self::showing(table_from_tabs(tabbed).unwrap(), &setup, cx)
    }

    fn showing(document: Document, setup: &PageSetup, cx: &mut TestAppContext) -> Self {
        cx.update(prepare).unwrap();
        cx.update(|cx| use_clipboard(MemoryClipboard::default(), cx));
        let page = Page::new(document, Typesetter::with_bundled_fonts()).on_paper(setup);
        let window = cx.open_window(size(px(800.0), px(600.0)), |window, cx| {
            EditorView::new(page, window, cx)
        });
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| {
            window.activate_window();
            let focus = view.focus_handle(cx);
            window.focus(&focus, cx);
        });
        cx.run_until_parked();
        let keyboard = cx.update(|window, cx| Keyboard::listen(&view, window, cx));
        Self {
            view,
            _keyboard: keyboard,
            cx,
        }
    }

    pub fn platform<R>(&mut self, act: impl FnOnce(&mut PlatformInputHandler) -> R) -> R {
        let view = self.view.clone();
        let mut handler = self.cx.update(|window, cx| {
            let bounds = Bounds::new(Point::default(), window.viewport_size());
            let input = ElementInputHandler::new(bounds, view);
            PlatformInputHandler::new(window.to_async(cx), Box::new(input))
        });
        act(&mut handler)
    }

    pub fn compose(&mut self, text: &str, cursor: usize) {
        self.platform(|input| {
            input.replace_and_mark_text_in_range(None, text, Some(cursor..cursor));
        });
    }

    pub fn write(&mut self, text: &str) {
        self.platform(|input| input.replace_text_in_range(None, text));
    }

    pub fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
    }

    pub fn page<R>(&mut self, look: impl FnOnce(&Page) -> R) -> R {
        self.cx.read(|cx| look(self.view.read(cx).page()))
    }

    pub fn text(&mut self) -> String {
        self.page(|page| page.document().plain_text())
    }

    pub fn composed(&mut self) -> Option<String> {
        self.page(|page| page.composed_text().map(str::to_owned))
    }

    pub fn selected(&mut self) -> Range<usize> {
        self.platform(|input| input.selected_text_range(false).unwrap().range)
    }

    pub fn marked(&mut self) -> Option<Range<usize>> {
        self.platform(PlatformInputHandler::marked_text_range)
    }

    pub fn accepts_input(&mut self) -> bool {
        self.platform(PlatformInputHandler::query_accepts_text_input)
    }

    pub fn bounds(&mut self, range: Range<usize>) -> Bounds<Pixels> {
        self.platform(|input| input.bounds_for_range(range).unwrap())
    }

    pub fn candidates(&mut self) -> Bounds<Pixels> {
        self.platform(|input| input.ime_candidate_bounds().unwrap())
    }

    pub fn after(&mut self, unit: usize) -> Point<Pixels> {
        let area = self.bounds(unit..unit);
        point(area.left(), area.center().y)
    }

    pub fn put_on_clipboard(&mut self, text: &str) {
        self.cx.update(|_, cx| {
            let clipboard = clipboard(cx).unwrap();
            clipboard.write_text(text.to_owned(), cx);
        });
    }

    pub fn clipboard(&mut self) -> Option<String> {
        self.cx.update(|_, cx| clipboard(cx).unwrap().read_text(cx))
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Page)) {
        self.cx.update(|window, cx| {
            self.view
                .update(cx, |view, cx| view.with_page(window, cx, change));
        });
    }

    pub fn put_caret(&mut self, paragraph: usize, offset: u32) {
        let position = self.position(paragraph, offset);
        self.change(|page| page.select(Selection::at(position)));
    }

    pub fn select(&mut self, from: (usize, u32), to: (usize, u32)) {
        let selection = Selection {
            anchor: self.position(from.0, from.1),
            caret: self.position(to.0, to.1),
        };
        self.change(|page| page.select(selection));
    }

    fn position(&mut self, paragraph: usize, offset: u32) -> Position {
        self.page(|page| Position::new(page.document().block_at(paragraph).unwrap().id, offset))
    }

    fn place(&mut self, position: Position) -> (usize, u32) {
        let paragraph = self.page(|page| page.document().block_index(position.node));
        (paragraph.unwrap(), position.offset.0)
    }

    pub fn caret(&mut self) -> (usize, u32) {
        let caret = self.page(Page::selection).caret;
        self.place(caret)
    }

    pub fn anchor(&mut self) -> (usize, u32) {
        let anchor = self.page(Page::selection).anchor;
        self.place(anchor)
    }

    pub fn styles(&mut self) -> Vec<StyleRef> {
        self.page(|page| page.document().blocks().map(|node| node.style).collect())
    }

    pub fn run(&mut self, command: &'static str) {
        self.cx.dispatch_action(Run::new(command));
    }

    pub fn node(&mut self, paragraph: usize) -> Arc<Node> {
        self.page(|page| page.document().block_at(paragraph).unwrap().clone())
    }

    pub fn marks(&mut self, paragraph: usize) -> Vec<(u32, Marks)> {
        let node = self.node(paragraph);
        let runs = node.text().unwrap().runs().iter();
        runs.map(|run| (run.length, run.marks.clone())).collect()
    }

    pub fn looks(&mut self, paragraph: usize) -> Vec<(u32, Look)> {
        let marks = self.marks(paragraph).into_iter();
        marks.map(|(length, marks)| (length, marks.look)).collect()
    }
}

#[derive(Default)]
struct MemoryClipboard(RefCell<Option<String>>);

impl Clipboard for MemoryClipboard {
    fn read_text(&self, _: &mut App) -> Option<String> {
        self.0.borrow().clone()
    }

    fn write_text(&self, text: String, _: &mut App) {
        self.0.replace(Some(text));
    }
}

pub fn after_a_paragraph(text: &str) -> Vec<Node> {
    let table = table_from_tabs(text).unwrap();
    let mut nodes = vec![Node::paragraph(Text::plain("before"))];
    fn add(document: &Document, id: Id, nodes: &mut Vec<Node>) {
        let node = document.node(id).unwrap();
        nodes.push(Node::clone(node));
        for child in node.children() {
            add(document, *child, nodes);
        }
    }
    for root in table.roots() {
        add(&table, *root, &mut nodes);
    }
    nodes
}
