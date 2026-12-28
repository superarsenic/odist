use super::fields::section;
use super::panel_actions::{
    Action, CommandAsked, action, action_button, command_switch, in_two_columns, plain_button,
};
use super::versions::VersionList;
use crate::editor::{EditorView, Page, Wanted, Writer, time_of};
use crate::theme::{Theme, field_height, font_size, small_font_size};
use crate::theme::{px, space};
use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Point, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, point,
    prelude::FluentBuilder, transparent_black,
};
use gpui_base::A11yDisabledExt;
use odist_commands::Condition;
use odist_core::edit::{Change, ChangeKind, Comment, RevisedPart, revised_part_at, revised_parts};
use odist_core::style::BlockType;
use odist_core::{Document, Id, Node, Position, Selection};
use odist_workspace::ttrpg_blocks;
use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

const LONGEST_EXCERPT: usize = 120;
const AROUND_ROW: f32 = 4.0;
const LINES_OF_TEXT: usize = 3;
const PADDING_OF_ROW: f32 = 8.0;
const OPEN: &str = "OPEN";
const RESOLVED: &str = "RESOLVED";
const CHANGES: &str = "CHANGES";
const PARTS: &str = "PARTS";
const NAMELESS: &str = "Without a name";
const FORMER_STAT_BLOCK: &str = "odist.stat-blocks/stat-block";

const FOR_COMMENTS: [Action; 1] = [action("editor.comment.add", "Add comment")];
const FOR_CHANGES: [Action; 2] = [
    action("editor.change.accept", "Accept"),
    action("editor.change.reject", "Reject"),
];
const FOR_REVISIONS: [Action; 3] = [
    action("editor.revision.create", "New revision"),
    action("editor.revision.show", "Revisions…"),
    action("editor.version.save", "Save version…"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listed {
    Comments,
    Revisions,
    Blocks,
}

pub struct BlockWanted(pub BlockType);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    id: Id,
    group: Cow<'static, str>,
    title: String,
    detail: String,
    created_ms: Option<i64>,
    words: String,
    text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Seen {
    document: Id,
    revision: u64,
    selection: Selection,
    current: Option<Id>,
    written: Option<Wanted>,
}

fn excerpt(document: &Document, anchor: Position, caret: Position) -> String {
    let words = document.selected_text(Selection { anchor, caret });
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    shortened(&words)
}

fn shortened(words: &str) -> String {
    if words.chars().count() <= LONGEST_EXCERPT {
        return words.to_owned();
    }
    let mut short: String = words.chars().take(LONGEST_EXCERPT).collect();
    short.push('…');
    short
}

fn row_of_comment(document: &Document, comment: &Comment, writer: &Writer) -> Row {
    Row {
        id: comment.remark.id,
        group: if comment.is_resolved { RESOLVED } else { OPEN }.into(),
        title: writer.name_on(&comment.remark),
        detail: match comment.replies.len() {
            0 => String::new(),
            1 => "1 answer".to_owned(),
            count => format!("{count} answers"),
        },
        created_ms: Some(comment.remark.created_ms),
        words: excerpt(document, comment.start, comment.end),
        text: comment.remark.text.clone(),
    }
}

fn row_of_change(document: &Document, change: &Change, writer: &Writer) -> Row {
    let text = change.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let node = document.node(change.start.node);
    let is_paragraph = node.is_some_and(|node| node.text().is_some());
    let done = match (change.kind, text.is_empty()) {
        (ChangeKind::Insertion, false) => "Inserted",
        (ChangeKind::Insertion, true) if is_paragraph => "Inserted a paragraph",
        (ChangeKind::Insertion, true) => "Inserted an image or a line",
        (ChangeKind::Deletion, false) => "Deleted",
        (ChangeKind::Deletion, true) if is_paragraph => "Deleted a paragraph",
        (ChangeKind::Deletion, true) => "Deleted an image or a line",
        (ChangeKind::Formatting, _) => "Formatted",
    };
    Row {
        id: change.id,
        group: CHANGES.into(),
        title: writer.name_for(&change.author_name, change.author),
        detail: String::new(),
        created_ms: Some(change.created_ms),
        words: text,
        text: done.to_owned(),
    }
}

fn row_of_part(document: &Document, part: &RevisedPart) -> Row {
    let shown = part.revisions.iter().position(|one| one.id == part.shown);
    let name = shown.and_then(|shown| part.revisions.get(shown));
    let range = part.place.range(document);
    Row {
        id: part.id,
        group: PARTS.into(),
        title: name.map_or_else(String::new, |revision| revision.name.clone()),
        detail: shown.map_or_else(String::new, |shown| {
            format!("{} of {}", shown + 1, part.revisions.len())
        }),
        created_ms: None,
        words: String::new(),
        text: range.map_or_else(String::new, |(from, to)| excerpt(document, from, to)),
    }
}

pub struct Overview {
    listed: Listed,
    view: Option<Entity<EditorView>>,
    seen: Option<Seen>,
    rows: Vec<Row>,
    handles: Vec<FocusHandle>,
    reached: usize,
    wanted_in_sight: Option<usize>,
    scroll: ScrollHandle,
    first_action: FocusHandle,
    versions: Option<Entity<VersionList>>,
}

impl EventEmitter<CommandAsked> for Overview {}
impl EventEmitter<BlockWanted> for Overview {}

impl Overview {
    pub fn new(listed: Listed, scroll: ScrollHandle, cx: &mut Context<Self>) -> Self {
        Self {
            listed,
            view: None,
            seen: None,
            rows: Vec::new(),
            handles: Vec::new(),
            reached: 0,
            wanted_in_sight: None,
            scroll,
            first_action: cx.focus_handle(),
            versions: (listed == Listed::Revisions).then(|| cx.new(VersionList::new)),
        }
    }

    pub fn name_a_version(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.scroll.set_offset(Point::default());
        if let Some(versions) = &self.versions {
            versions.update(cx, |versions, cx| versions.name_a_new_one(window, cx));
        }
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            window.focus(&self.first_action, cx);
        } else {
            self.reach(self.reached, window, cx);
        }
    }

    pub fn follow(&mut self, view: Option<Entity<EditorView>>, cx: &mut Context<Self>) {
        if let Some(versions) = &self.versions {
            versions.update(cx, |versions, cx| versions.follow(view.clone(), cx));
        }
        let seen = view.as_ref().map(|view| {
            let view = view.read(cx);
            let page = view.page();
            Seen {
                document: page.document().id(),
                revision: page.revision(),
                selection: page.selection(),
                current: match self.listed {
                    Listed::Comments => view.comment_in_use().or_else(|| page.change_at_caret()),
                    Listed::Revisions => None,
                    Listed::Blocks => block_at_caret(page),
                },
                written: match self.listed {
                    Listed::Comments => view.remark_being_written(),
                    Listed::Revisions | Listed::Blocks => None,
                },
            }
        });
        if self.view == view && self.seen == seen {
            return;
        }
        self.rows = view.as_ref().map_or_else(Vec::new, |view| {
            let page = view.read(cx).page();
            let document = page.document();
            match self.listed {
                Listed::Comments => {
                    let writer = Writer::of(cx);
                    let comments = page.comments();
                    let mut comments: Vec<&Comment> = comments.iter().collect();
                    comments.sort_by_key(|comment| comment.is_resolved);
                    let comments = comments.into_iter();
                    let changes = page.tracked_changes();
                    let changes = changes
                        .iter()
                        .map(|change| row_of_change(document, change, &writer));
                    comments
                        .map(|comment| row_of_comment(document, comment, &writer))
                        .chain(changes)
                        .collect()
                }
                Listed::Revisions => {
                    let parts = revised_parts(document);
                    let rows = parts.iter().map(|part| row_of_part(document, part));
                    rows.collect()
                }
                Listed::Blocks => rows_of_blocks(document),
            }
        });
        let mut seen = seen;
        if let (Some(seen), Some(view), Listed::Revisions) = (&mut seen, &view, self.listed) {
            let document = view.read(cx).page().document();
            seen.current = revised_part_at(document, seen.selection).map(|part| part.id);
        }
        self.handles
            .resize_with(self.rows.len(), || cx.focus_handle());
        let in_use = |seen: &Option<Seen>| {
            let seen = seen.as_ref();
            seen.map(|seen| (seen.document, seen.current, seen.written))
        };
        let is_other = in_use(&seen) != in_use(&self.seen);
        let current = seen.as_ref().and_then(|seen| seen.current);
        let current = self.rows.iter().position(|row| Some(row.id) == current);
        if is_other {
            self.wanted_in_sight = current;
            if seen.as_ref().and_then(|seen| seen.written) == Some(Wanted::New) {
                self.scroll.set_offset(Point::default());
            }
        }
        let last = self.rows.len().saturating_sub(1);
        self.reached = current.unwrap_or(self.reached).min(last);
        self.view = view;
        self.seen = seen;
        cx.notify();
    }

    fn reach(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.handles.get(index) {
            window.focus(handle, cx);
            self.reached = index;
            self.wanted_in_sight = Some(index);
            cx.notify();
        }
    }

    fn step(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let is_on_row = self.handles.iter().any(|row| row.is_focused(window));
        if event.keystroke.modifiers.modified() || !is_on_row {
            return;
        }
        let next = match event.keystroke.key.as_str() {
            "down" => self.reached + 1,
            "up" => self.reached.saturating_sub(1),
            "home" => 0,
            "end" => self.rows.len().saturating_sub(1),
            _ => return,
        };
        cx.stop_propagation();
        self.reach(next, window, cx);
    }

    fn go_to(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(row), Some(view)) = (self.rows.get(index), self.view.clone()) else {
            return;
        };
        let (listed, id, is_change) = (self.listed, row.id, row.group == CHANGES);
        self.reached = index;
        view.update(cx, |view, cx| match listed {
            Listed::Comments if is_change => view.go_to_change(id, window, cx),
            Listed::Comments => view.go_to_words_of_comment(id, window, cx),
            Listed::Revisions => view.go_to_revised_part(id, window, cx),
            Listed::Blocks => view.go_to_block(id, window, cx),
        });
    }

    fn bringing_into_sight(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        if self.wanted_in_sight != Some(index) {
            return None;
        }
        let list = cx.weak_entity();
        let scroll = self.scroll.clone();
        let written = self.seen.as_ref().and_then(|seen| seen.written);
        let shows_end_first = matches!(written, Some(Wanted::Answer(_)));
        let place = canvas(
            move |row, window, cx| {
                let seen = scroll.bounds();
                let above = (seen.top() + px(AROUND_ROW) - row.top()).max(px(0.0));
                let below = (row.bottom() + px(AROUND_ROW) - seen.bottom()).max(px(0.0));
                window.defer(cx, move |_, cx| {
                    let offset = scroll.offset();
                    let has_to_go_up = above > px(0.0) && !(shows_end_first && below > px(0.0));
                    let by = if has_to_go_up { above } else { -below };
                    scroll.set_offset(point(offset.x, offset.y + by));
                    let _ = list.update(cx, |list, cx| {
                        list.wanted_in_sight = None;
                        cx.notify();
                    });
                });
            },
            |_, (), _, _| {},
        );
        Some(
            place
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .into_any_element(),
        )
    }

    fn thread(&self, id: Id, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let current = self.seen.as_ref().and_then(|seen| seen.current);
        let view = self.view.as_ref()?;
        if self.listed != Listed::Comments || current != Some(id) {
            return None;
        }
        view.update(cx, |view, cx| view.thread_in_panel(id, window, cx))
    }

    fn new_comment(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.view.as_ref()?;
        if self.listed != Listed::Comments {
            return None;
        }
        view.update(cx, |view, cx| view.new_comment_in_panel(window, cx))
    }

    fn row(
        &self,
        index: usize,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let thread = self.thread(row.id, window, cx);
        let is_opened = thread.is_some();
        let theme = Theme::of(cx);
        let handle = self.handles.get(index)?.clone();
        let current = self.seen.as_ref().and_then(|seen| seen.current);
        let id = row.id;
        let is_current = current == Some(id);
        let details = row.created_ms.map(time_of).into_iter();
        let details = details.chain((!row.detail.is_empty()).then(|| row.detail.clone()));
        let detail = details.collect::<Vec<_>>().join(" · ");
        let parts = [&row.title, &detail, &row.words, &row.text];
        let parts = parts.into_iter().filter(|part| !part.is_empty());
        let label = parts.cloned().collect::<Vec<_>>().join(", ");
        let kind = match self.listed {
            Listed::Comments if row.group == CHANGES => "change",
            Listed::Comments => "comment",
            Listed::Revisions => "part",
            Listed::Blocks => "block",
        };
        let head = div()
            .flex()
            .justify_between()
            .gap(space(8.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(row.title.clone()),
            )
            .child(div().flex_none().text_color(theme.muted).child(detail));
        let has_words = !row.words.is_empty();
        let words = (has_words || is_opened).then(|| {
            let words = div().truncate().text_color(theme.muted);
            words.child(if has_words {
                format!("“{}”", row.words)
            } else {
                "…".to_owned()
            })
        });
        let summary = (!is_opened).then(|| div().line_clamp(LINES_OF_TEXT).child(row.text.clone()));
        let shown = div()
            .id(("overview-row", index))
            .debug_selector(move || format!("{kind}-row-{}", index + 1))
            .role(Role::ListBoxOption)
            .aria_label(label)
            .aria_selected(is_current)
            .track_focus(&handle.tab_stop(index == self.reached))
            .w_full()
            .p(px(PADDING_OF_ROW))
            .flex()
            .flex_col()
            .gap(px(3.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .when(!is_current, |shown| {
                shown.hover(|style| style.bg(theme.hover))
            })
            .focus(|style| style.border_color(theme.accent))
            .children((!is_opened).then_some(head))
            .children(words)
            .children(summary)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |list, _, window, cx| list.go_to(index, window, cx)))
            .on_hover(cx.listener(move |list, is_over: &bool, _, cx| {
                if let Some(view) = &list.view {
                    let listed = list.listed;
                    view.update(cx, |view, cx| match listed {
                        Listed::Comments => view.point_at_comment(id, *is_over, cx),
                        Listed::Revisions => view.point_at_revised_part(id, *is_over, cx),
                        Listed::Blocks => {}
                    });
                }
            }));
        let answers = (row.group == CHANGES && is_current).then(|| {
            let buttons = FOR_CHANGES.map(|asked| action_button(asked, true, None, cx));
            let buttons = in_two_columns(buttons.into_iter().flatten().collect());
            div()
                .px(px(PADDING_OF_ROW))
                .pb(px(PADDING_OF_ROW))
                .child(buttons)
        });
        let theme = Theme::of(cx);
        let thread = thread.map(|thread| {
            let below_words = div().px(px(PADDING_OF_ROW)).pb(px(PADDING_OF_ROW));
            below_words.child(thread)
        });
        let framed = div()
            .relative()
            .w_full()
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_opened {
                theme.accent
            } else {
                theme.border
            })
            .text_size(small_font_size())
            .when(is_current, |framed| {
                framed.bg(if is_opened {
                    theme.popup
                } else {
                    theme.accent_soft
                })
            })
            .children(self.bringing_into_sight(index, cx))
            .child(shown)
            .children(answers)
            .children(thread);
        Some(framed.into_any_element())
    }

    fn block_button(
        &self,
        index: usize,
        block: &'static BlockType,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_be_put = self.view.as_ref().is_some_and(|view| {
            let page = view.read(cx).page();
            page.meets(Condition::CanHoldTable)
        });
        let label = SharedString::from(&*block.name);
        let selector = format!("put-{}", block.name);
        let focus = (index == 0).then_some(&self.first_action);
        plain_button(("block", index), &label, can_be_put, focus, cx)
            .debug_selector(move || selector)
            .when(can_be_put, |button| {
                button.on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(BlockWanted(block.clone()));
                }))
            })
            .a11y_disabled(!can_be_put)
            .into_any_element()
    }

    fn actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let has_rows = !self.rows.is_empty();
        let mut actions = Vec::new();
        match self.listed {
            Listed::Comments => {
                let [add] = FOR_COMMENTS;
                actions.extend(action_button(add, true, Some(&self.first_action), cx));
                let view = self.view.as_ref();
                let is_on = view.is_some_and(|view| view.read(cx).page().tracks_changes());
                let track = command_switch("Track changes", is_on, "editor.change.track", cx);
                let beside_button = div().h(field_height()).flex().items_center();
                actions.push(beside_button.child(track).into_any_element());
            }
            Listed::Revisions => {
                let [create, show, save] = FOR_REVISIONS;
                actions.extend(action_button(create, true, Some(&self.first_action), cx));
                actions.extend(action_button(show, has_rows, None, cx));
                actions.extend(action_button(save, has_rows, None, cx));
            }
            Listed::Blocks => {
                let blocks = ttrpg_blocks().iter().enumerate();
                actions.extend(blocks.map(|(index, block)| self.block_button(index, block, cx)));
            }
        }
        in_two_columns(actions)
    }
}

fn is_ttrpg_block(node: &Node) -> Option<&'static BlockType> {
    let (_, name) = node.kind.name().split_once('/')?;
    if !node.is_framed() || node.is_field() {
        return None;
    }
    let is_same = |block: &&BlockType| {
        let is_own = *block.id == *node.kind.name();
        is_own || node.kind.name() == FORMER_STAT_BLOCK && block.id.ends_with(name)
    };
    ttrpg_blocks().iter().find(is_same)
}

fn block_at_caret(page: &Page) -> Option<Id> {
    let mut around = page.document().ancestors(page.selection().caret.node);
    around
        .find(|node| is_ttrpg_block(node).is_some())
        .map(|node| node.id)
}

fn rows_of_blocks(document: &Document) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for paragraph in document.body_blocks() {
        for node in document.ancestors(paragraph.id) {
            let Some(kind) = is_ttrpg_block(node).filter(|_| seen.insert(node.id)) else {
                continue;
            };
            rows.push((kind, row_of_block(document, node, kind)));
        }
    }
    let order = |kind: &BlockType| ttrpg_blocks().iter().position(|one| one.id == kind.id);
    rows.sort_by_key(|(kind, _)| order(kind));
    rows.into_iter().map(|(_, row)| row).collect()
}

fn row_of_block(document: &Document, node: &Node, kind: &BlockType) -> Row {
    let words = |paragraph: Option<&Arc<Node>>| {
        let text = paragraph.and_then(|node| node.text());
        text.map_or_else(String::new, |text| {
            let words: Vec<&str> = text.as_str().split_whitespace().collect();
            shortened(&words.join(" "))
        })
    };
    let mut paragraphs = document.blocks_within(node.id);
    let title = words(paragraphs.next());
    Row {
        id: node.id,
        group: kind.name.to_uppercase().into(),
        title: if title.is_empty() {
            NAMELESS.to_owned()
        } else {
            title
        },
        detail: String::new(),
        created_ms: None,
        words: String::new(),
        text: words(paragraphs.next()),
    }
}

impl Render for Overview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, nothing) = match self.listed {
            Listed::Comments => ("Comments", "No comments or changes"),
            Listed::Revisions => ("Revisions", "No revisions"),
            Listed::Blocks => ("TTRPG", "No blocks"),
        };
        let mut rows = Vec::new();
        let mut group = "";
        for (index, row) in self.rows.iter().enumerate() {
            if row.group != group {
                group = &row.group;
                let count = self.rows.iter().filter(|row| row.group == group).count();
                rows.push(section(format!("{group} · {count}"), cx));
            }
            rows.extend(self.row(index, row, window, cx));
        }
        let list = div()
            .id("overview")
            .role(Role::ListBox)
            .aria_label(name)
            .on_key_down(cx.listener(Self::step))
            .flex()
            .flex_col()
            .gap(space(6.0))
            .children(rows);
        let muted = Theme::of(cx).muted;
        let new_comment = self.new_comment(window, cx);
        let is_writing = new_comment.is_some();
        let versions = self.versions.clone();
        let versions = versions.filter(|versions| !versions.read(cx).is_empty());
        div()
            .flex()
            .flex_col()
            .gap(space(8.0))
            .text_size(font_size())
            .child(self.actions(cx))
            .children(new_comment)
            .children(versions)
            .map(|tab| match self.rows.is_empty() {
                true if is_writing => tab,
                true => tab.child(div().text_color(muted).child(nothing)),
                false => tab.child(list),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use odist_core::{DocumentParts, Node, Text};

    #[test]
    fn an_excerpt_is_one_line_and_ends_early() {
        let nodes = vec![
            Node::paragraph(Text::plain("one  two")),
            Node::paragraph(Text::plain(&"long ".repeat(100))),
        ];
        let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes));
        let document = document.unwrap();
        let first = document.block_at(0).unwrap().id;
        let last = document.block_at(1).unwrap().id;
        let to = |node, offset| {
            excerpt(
                &document,
                Position::new(first, 0),
                Position::new(node, offset),
            )
        };
        assert_eq!(to(first, 8), "one two");
        assert_eq!(to(last, 4), "one two long");
        let long = to(last, 400);
        assert_eq!(long.chars().count(), LONGEST_EXCERPT + 1);
        assert!(long.ends_with('…'));
    }
}
