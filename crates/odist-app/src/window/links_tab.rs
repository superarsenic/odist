use super::chapter_index::{ChapterIndex, Gathered};
use super::main_window::MainWindow;
use super::sidebar::{RowLook, SideTab, caption, is_plain, row, stepped};
use crate::theme::{Theme, px, row_height, small_font_size, space};
use gpui::{
    AnyElement, App, Context, FocusHandle, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, KeyDownEvent, Modifiers, ParentElement, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement, Styled, StyledText, UniformListScrollHandle, Window, div,
    uniform_list,
};
use gpui_component::scroll::ScrollableElement;
use odist_core::edit::{all_links, heading_title};
use odist_core::{Document, Id};
use odist_search::{CharRange, Excerpt};
use odist_workspace::{ProjectPath, ProjectPlace};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const HEADING: f32 = 30.0;
const EDGE: f32 = 14.0;
const ROW: f32 = 50.0;
const BEFORE_THE_LINK: usize = 16;
const NOTHING: &str = "No links to this chapter";

pub type LinkIndex = ChapterIndex<AllLinks>;

#[derive(Clone, Debug, PartialEq)]
pub struct FoundLink {
    to: ProjectPlace,
    excerpt: Excerpt,
}

type ChapterLinks = Arc<[FoundLink]>;

#[derive(Default)]
pub struct AllLinks(HashMap<PathBuf, ChapterLinks>);

impl Gathered for AllLinks {
    type Part = ChapterLinks;

    fn read(document: &Document) -> Self::Part {
        let links = all_links(document).into_iter();
        let found = links.filter_map(|link| {
            let to = ProjectPlace::of_link(&link.address)?;
            let text = document.node(link.node)?.text()?.as_str();
            let range = CharRange::new(link.from.0, link.to.0);
            let excerpt = Excerpt::around(link.node, range, text, BEFORE_THE_LINK);
            Some(FoundLink { to, excerpt })
        });
        found.collect()
    }

    fn gather<'a>(&mut self, parts: impl Iterator<Item = (&'a Path, &'a Self::Part)>) -> bool {
        let linked = parts.filter(|(_, links)| !links.is_empty());
        let all = linked
            .map(|(file, links)| (file.to_owned(), Arc::clone(links)))
            .collect();
        let is_other = self.0 != all;
        self.0 = all;
        is_other
    }
}

pub struct LinksList {
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    chosen: usize,
}

impl LinksList {
    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            chosen: 0,
        }
    }

    pub const fn focus(&self) -> &FocusHandle {
        &self.focus
    }
}

struct LinkHere {
    from: ProjectPath,
    link: FoundLink,
}

impl MainWindow {
    pub(super) fn links_follow(&self, cx: &mut Context<Self>) {
        let is_wanted = self.side.shows(SideTab::Links);
        let project = self.project().clone();
        self.links
            .update(cx, |links, cx| links.follow(&project, is_wanted, cx));
    }

    pub(super) fn go_to_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_side_tab(SideTab::Links, window, cx);
        self.choose_link_here(0);
        window.focus(&self.side.links.focus.clone(), cx);
        cx.notify();
    }

    fn open_document(&self, cx: &App) -> Option<Document> {
        Some(self.view(cx)?.read(cx).page().document().clone())
    }

    fn links_here(&self, document: Id, cx: &App) -> Vec<LinkHere> {
        let project = self.project().read(cx);
        let links = &self.links.read(cx).kept().0;
        let mut here = Vec::new();
        for chapter in project.text_chapters() {
            let file = project.path_of(chapter);
            let found = file.and_then(|file| links.get(&file));
            let found = found.iter().flat_map(|links| links.iter());
            let found = found.filter(|link| link.to.document == document);
            here.extend(found.map(|link| LinkHere {
                from: chapter.clone(),
                link: link.clone(),
            }));
        }
        here
    }

    fn choose_link_here(&mut self, index: usize) {
        self.side.links.chosen = index;
        self.side
            .links
            .scroll
            .scroll_to_item(index, ScrollStrategy::Nearest);
    }

    fn open_link_here(&mut self, here: &LinkHere, window: &mut Window, cx: &mut Context<Self>) {
        self.remember_place(window, cx);
        let selection = here.link.excerpt.selection();
        self.project().clone().update(cx, |project, cx| {
            project.open_selection(&here.from, selection, window, cx);
        });
        self.settle_focus(window, cx);
    }

    fn press_key_on_links(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = match event.keystroke.key.as_str() {
            "g" if event.keystroke.modifiers == Modifiers::shift() => "end",
            _ if !is_plain(event) => return,
            "j" => "down",
            "k" => "up",
            key => key,
        };
        let document = self.open_document(cx);
        let links = document.map(|document| self.links_here(document.id(), cx));
        let links = links.unwrap_or_default();
        let chosen = self.side.links.chosen;
        if let Some(next) = stepped(key, Some(chosen), links.len()) {
            self.choose_link_here(next);
        } else {
            match (key, links.get(chosen)) {
                ("escape", _) => self.settle_focus(window, cx),
                ("enter" | "space", Some(link)) => self.open_link_here(link, window, cx),
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn link_rows(
        &self,
        range: Range<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(document) = self.open_document(cx) else {
            return Vec::new();
        };
        let theme = Theme::of(cx);
        let is_focused = self.side.links.focus.is_focused(window);
        let links = self.links_here(document.id(), cx);
        let mut rows = Vec::new();
        for (index, here) in links.into_iter().enumerate().skip(range.start) {
            if index >= range.end {
                break;
            }
            let heading = here.link.to.paragraph;
            let heading = heading.and_then(|heading| document.node(heading));
            let heading = heading.map(|heading| heading_title(heading));
            let chapter = here.from.title();
            let from = heading
                .filter(|heading| !heading.is_empty())
                .map_or(chapter.to_owned(), |heading| {
                    format!("{chapter} → {heading}")
                });
            let look = RowLook {
                is_current: false,
                is_marked: is_focused && self.side.links.chosen == index,
                height: row_height(ROW),
                depth: 0.0,
            };
            let excerpt = &here.link.excerpt;
            let bold = HighlightStyle {
                color: Some(theme.accent),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            };
            let text = StyledText::new(excerpt.text.clone())
                .with_highlights([(excerpt.marked.clone(), bold)]);
            let name = SharedString::from(excerpt.text.clone());
            let selector = from.clone();
            let lines = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space(1.0))
                .child(div().truncate().child(text))
                .child(
                    div()
                        .debug_selector(move || format!("link-from-{selector}"))
                        .truncate()
                        .text_size(small_font_size())
                        .text_color(theme.muted)
                        .child(from.clone()),
                );
            let row = row(("link-here", index), name, &look, cx)
                .debug_selector(move || format!("link-here-{index}"))
                .aria_description(from)
                .child(lines)
                .on_click(cx.listener(move |main, _, window, cx| {
                    main.side.links.chosen = index;
                    main.open_link_here(&here, window, cx);
                }));
            rows.push(row.into_any_element());
        }
        rows
    }

    fn has_read_links(&self, cx: &App) -> bool {
        let project = self.project().read(cx);
        let chapters = project.text_chapters();
        let files = chapters.filter_map(|chapter| project.path_of(chapter));
        self.links.read(cx).has_read_all(files)
    }

    pub(super) fn links_part(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let document = self.open_document(cx);
        let count = document.map_or(0, |document| self.links_here(document.id(), cx).len());
        let rows = cx.processor(|main: &mut Self, range: Range<usize>, window, cx| {
            main.link_rows(range, window, cx)
        });
        let heading = div()
            .flex_none()
            .h(px(row_height(HEADING)))
            .mt(space(6.0))
            .px(px(EDGE))
            .flex()
            .items_center()
            .child(caption("LINKS TO THIS CHAPTER", cx));
        let nothing = (count == 0 && self.has_read_links(cx)).then(|| {
            div()
                .debug_selector(|| "no-links-here".into())
                .px(px(EDGE))
                .text_size(small_font_size())
                .text_color(Theme::of(cx).muted)
                .child(NOTHING)
        });
        let list = div()
            .id("links-here")
            .debug_selector(|| "links-here".into())
            .role(Role::ListBox)
            .aria_label("Links to this chapter")
            .track_focus(&self.side.links.focus)
            .on_key_down(cx.listener(Self::press_key_on_links))
            .relative()
            .flex_1()
            .min_h_0()
            .children(nothing)
            .child(
                uniform_list("link-rows", count, rows)
                    .track_scroll(&self.side.links.scroll)
                    .size_full(),
            )
            .vertical_scrollbar(&self.side.links.scroll);
        vec![heading.into_any_element(), list.into_any_element()]
    }
}
