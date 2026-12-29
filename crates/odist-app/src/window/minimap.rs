use super::main_window::MainWindow;
use super::sidebar::{is_plain, stepped};
use crate::theme::{Theme, in_units, px};
use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Entity, FocusHandle, FontWeight, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Role, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, prelude::FluentBuilder,
    size,
};
use odist_core::edit::heading_title;
use odist_core::{
    CharOffset, Content, Document, Id, Node, NodeKind, Position, ResolvedStyles, StyleRef,
};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::sync::Arc;

const EDGE: f32 = 14.0;
const TOP: f32 = 10.0;
const INDENT: f32 = 8.0;
const LINE: f32 = 4.0;
const BAR: f32 = 2.0;
const GAP: f32 = 4.0;
const CHARACTERS_IN_A_LINE: u32 = 80;
const TABLE_ROW: f32 = 7.0;
const PICTURE: f32 = 28.0;
const RULE: f32 = 6.0;
const CONTENTS_LINES: u32 = 4;
const LARGE_TITLE: f32 = 22.0;
const SMALL_TITLE: f32 = 19.0;
const LARGE_TITLE_TEXT: f32 = 14.0;
const SMALL_TITLE_TEXT: f32 = 12.0;
const BAR_OPACITY: f32 = 0.45;
const WHEEL_LINE: Pixels = gpui::px(24.0);
const KEY_STEP: f64 = 60.0;
const PAGE_STEP: f64 = 0.9;
const EMPTY_HEADING: &str = "Empty heading";

#[derive(Clone, Debug, PartialEq)]
enum Look {
    Title { level: u8, text: SharedString },
    Text { characters: u32 },
    Contents,
    Row { cells: usize },
    Picture,
    Rule,
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: Id,
    text: Option<Id>,
    depth: u8,
    top: f32,
    look: Look,
}

fn lines_of(characters: u32) -> u32 {
    characters.div_ceil(CHARACTERS_IN_A_LINE).max(1)
}

fn lines_high(lines: u32) -> f32 {
    lines as f32 * LINE
}

impl Entry {
    fn height(&self) -> f32 {
        match &self.look {
            Look::Title { level: 0 | 1, .. } => LARGE_TITLE,
            Look::Title { .. } => SMALL_TITLE,
            Look::Text { characters } => lines_high(lines_of(*characters)),
            Look::Contents => lines_high(CONTENTS_LINES),
            Look::Row { .. } => TABLE_ROW,
            Look::Picture => PICTURE,
            Look::Rule => RULE,
        }
    }

    fn gap_below(&self) -> f32 {
        match self.look {
            Look::Row { .. } => 0.0,
            _ => GAP,
        }
    }

    fn bottom(&self) -> f32 {
        self.top + self.height()
    }

    fn stretch_at(&self, offset: CharOffset) -> [f32; 2] {
        let Look::Text { characters } = self.look else {
            return [self.top, self.bottom()];
        };
        let line = (offset.0 / CHARACTERS_IN_A_LINE).min(lines_of(characters) - 1);
        let top = self.top + lines_high(line);
        [top, top + LINE]
    }

    fn offset_at(&self, height: f32) -> CharOffset {
        let Look::Text { characters } = self.look else {
            return CharOffset(0);
        };
        let line = ((height - self.top) / LINE).max(0.0) as u32;
        CharOffset((line * CHARACTERS_IN_A_LINE).min(characters))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Map {
    entries: Vec<Entry>,
    height: f32,
}

fn first_text(document: &Document, id: Id) -> Option<Id> {
    let node = document.node(id)?;
    match &node.content {
        Content::Text(_) => Some(id),
        Content::Children(children) => {
            let mut children = children.iter();
            children.find_map(|child| first_text(document, *child))
        }
        Content::Leaf => None,
    }
}

impl Map {
    fn of(document: &Document, styles: &ResolvedStyles) -> Self {
        let mut map = Self {
            entries: Vec::new(),
            height: TOP,
        };
        for id in document.body_roots() {
            map.add(document, styles, *id, 0);
        }
        map
    }

    fn push(&mut self, id: Id, text: Option<Id>, depth: u8, look: Look) {
        let entry = Entry {
            id,
            text,
            depth,
            top: self.height,
            look,
        };
        self.height = entry.bottom() + entry.gap_below();
        self.entries.push(entry);
    }

    fn add(&mut self, document: &Document, styles: &ResolvedStyles, id: Id, depth: u8) {
        let Some(node) = document.node(id) else {
            return;
        };
        match (&node.kind, &node.content) {
            (NodeKind::Table, Content::Children(rows)) => {
                for row in rows.iter().filter_map(|row| document.node(*row)) {
                    let cells = match &row.content {
                        Content::Children(cells) => cells.len(),
                        _ => 0,
                    };
                    let text = first_text(document, row.id);
                    self.push(row.id, text, depth, Look::Row { cells });
                }
                self.height += GAP;
            }
            (_, Content::Children(children)) => {
                for child in children.iter() {
                    self.add(document, styles, *child, depth.saturating_add(1));
                }
            }
            (_, Content::Text(text)) => {
                let look = title_look(node, styles).unwrap_or(Look::Text {
                    characters: text.len().0,
                });
                self.push(id, Some(id), depth, look);
            }
            (NodeKind::Image, Content::Leaf) => self.push(id, None, depth, Look::Picture),
            (NodeKind::Contents, Content::Leaf) => self.push(id, None, depth, Look::Contents),
            (_, Content::Leaf) => self.push(id, None, depth, Look::Rule),
        }
    }

    fn index_of(&self, document: &Document, node: Id) -> Option<usize> {
        let is_reached = |entry: &Entry| {
            let order = document.compare_nodes(entry.id, node);
            order.is_some_and(Ordering::is_le)
        };
        self.entries.partition_point(is_reached).checked_sub(1)
    }

    fn band(&self, document: &Document, seen: [Position; 2]) -> Option<[f32; 2]> {
        let [first, last] = seen.map(|place| {
            let entry = &self.entries[self.index_of(document, place.node)?];
            Some(entry.stretch_at(place.offset))
        });
        let ([top, _], [_, bottom]) = (first?, last?);
        Some([top, bottom.max(top + LINE)])
    }

    fn place_at(&self, height: f32) -> Option<Position> {
        let after = self.entries.partition_point(|entry| entry.top <= height);
        let index = after.saturating_sub(1);
        let here = self.entries.get(index)?;
        if let Some(node) = here.text {
            return Some(Position {
                node,
                offset: here.offset_at(height),
            });
        }
        let before = self.entries[..index].iter().rev();
        let mut nearest = before.chain(&self.entries[index..]);
        let node = nearest.find_map(|entry| entry.text)?;
        Some(Position::new(node, 0))
    }

    fn titles(&self) -> Vec<Id> {
        let titles = self.entries.iter();
        let titles = titles.filter(|entry| matches!(entry.look, Look::Title { .. }));
        titles.map(|entry| entry.id).collect()
    }

    fn between(&self, top: f32, bottom: f32) -> &[Entry] {
        let first = self.entries.partition_point(|entry| entry.bottom() <= top);
        let last = self.entries.partition_point(|entry| entry.top < bottom);
        &self.entries[first..last.max(first)]
    }
}

fn title_look(node: &Node, styles: &ResolvedStyles) -> Option<Look> {
    let base = styles.built_in_base(node.style);
    let level = base.heading_level();
    if level == 0 && base != StyleRef::Title {
        return None;
    }
    let title = heading_title(node);
    let text = if title.is_empty() {
        EMPTY_HEADING.into()
    } else {
        title.into()
    };
    Some(Look::Title { level, text })
}

fn moved_up_by(map_height: f32, room: f32, band: [f32; 2]) -> f32 {
    let furthest = map_height - room;
    if furthest <= 0.0 {
        return 0.0;
    }
    let free = (map_height - TOP - (band[1] - band[0])).max(1.0);
    ((band[0] - TOP) / free).clamp(0.0, 1.0) * furthest
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    mouse: f32,
    height: f32,
}

impl Press {
    fn height_with_mouse_at(self, mouse: f32, map_height: f32, room: f32) -> f32 {
        let pace = (map_height / room.max(1.0)).max(1.0);
        (self.height + (mouse - self.mouse) * pace).clamp(0.0, map_height)
    }
}

struct Made {
    document: Id,
    revision: u64,
    styles: Arc<ResolvedStyles>,
    map: Arc<Map>,
}

pub struct Minimap {
    focus: FocusHandle,
    chosen: Option<Id>,
    made: RefCell<Option<Made>>,
    area: Bounds<Pixels>,
    drawn_band: Option<[f32; 2]>,
    press: Option<Press>,
}

struct Bars {
    bounds: Vec<([f32; 4], Hsla)>,
}

impl Minimap {
    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            chosen: None,
            made: RefCell::default(),
            area: Bounds::default(),
            drawn_band: None,
            press: None,
        }
    }

    pub const fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn room(&self) -> f32 {
        in_units(self.area.size.height)
    }

    fn inside(&self, mouse: gpui::Point<Pixels>) -> f32 {
        in_units(mouse.y - self.area.top())
    }
}

fn bars_of(entries: &[Entry], width: f32, from: f32, color: Hsla) -> Bars {
    let mut bounds = Vec::new();
    for entry in entries {
        let left = EDGE + INDENT * f32::from(entry.depth);
        let room = (width - EDGE - left).max(0.0);
        let top = entry.top - from;
        if entry.depth > 0 {
            bounds.push(([left - INDENT, top, BAR, entry.height()], color));
        }
        let mut line = |index: u32, share: f32| {
            let y = top + lines_high(index) + (LINE - BAR) / 2.0;
            bounds.push(([left, y, room * share, BAR], color));
        };
        match &entry.look {
            Look::Title { .. } => {}
            Look::Text { characters: 0 } => {}
            Look::Text { characters } => {
                let last = lines_of(*characters) - 1;
                (0..last).for_each(|index| line(index, 1.0));
                let rest = characters - last * CHARACTERS_IN_A_LINE;
                line(last, rest as f32 / CHARACTERS_IN_A_LINE as f32);
            }
            Look::Contents => (0..CONTENTS_LINES).for_each(|index| line(index, 1.0)),
            Look::Row { cells } => {
                let cells = u16::try_from(*cells).map_or(1.0, f32::from).max(1.0);
                let stride = room / cells;
                let mut left = left;
                while left + stride <= width - EDGE + 0.5 && stride > BAR {
                    bounds.push(([left, top, stride - 1.0, TABLE_ROW - 1.0], color));
                    left += stride;
                }
            }
            Look::Picture => bounds.push(([left, top, room / 2.0, PICTURE], color)),
            Look::Rule => bounds.push(([left, top + RULE / 2.0, room, 1.0], color)),
        }
    }
    Bars { bounds }
}

impl MainWindow {
    fn map_of_chapter(&self, cx: &App) -> Option<Arc<Map>> {
        let view = self.view(cx)?;
        let page = view.read(cx).page();
        let mut made = self.side.map.made.borrow_mut();
        let styles = page.shared_styles();
        if let Some(made) = made.as_ref()
            && made.document == page.document().id()
            && made.revision == page.revision()
            && Arc::ptr_eq(&made.styles, &styles)
        {
            return Some(made.map.clone());
        }
        let map = Arc::new(Map::of(page.document(), &styles));
        *made = Some(Made {
            document: page.document().id(),
            revision: page.revision(),
            styles,
            map: map.clone(),
        });
        Some(map)
    }

    fn band_on(&self, map: &Map, cx: &App) -> Option<[f32; 2]> {
        let view = self.view(cx)?;
        let view = view.read(cx);
        map.band(view.page().document(), view.seen()?)
    }

    fn moved_up(&self, map: &Map, cx: &App) -> f32 {
        let band = self.band_on(map, cx).unwrap_or([TOP; 2]);
        moved_up_by(map.height, self.side.map.room(), band)
    }

    pub(super) fn choose_on_map(&mut self, heading: Option<Id>) {
        self.side.map.chosen = heading;
    }

    fn show_height(&self, height: f32, window: &mut Window, cx: &mut Context<Self>) {
        let place = self.map_of_chapter(cx).and_then(|map| map.place_at(height));
        if let Some((view, place)) = self.view(cx).zip(place) {
            view.update(cx, |view, cx| view.centre_on(place, cx));
            window.invalidate_character_coordinates();
        }
    }

    fn press_map(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.prevent_default();
        cx.stop_propagation();
        let Some(map) = self.map_of_chapter(cx) else {
            return;
        };
        let mouse = self.side.map.inside(event.position);
        let pressed = mouse + self.moved_up(&map, cx);
        let band = self.band_on(&map, cx);
        let grabbed = band.filter(|band| (band[0]..=band[1]).contains(&pressed));
        let height = grabbed.map_or(pressed, |band| (band[0] + band[1]) / 2.0);
        self.side.map.press = Some(Press { mouse, height });
        if grabbed.is_none() {
            self.show_height(height, window, cx);
        }
        cx.notify();
    }

    fn pull_map(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.side.map.press else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.side.map.press = None;
            cx.notify();
            return;
        }
        if let Some(map) = self.map_of_chapter(cx) {
            let mouse = self.side.map.inside(event.position);
            let height = press.height_with_mouse_at(mouse, map.height, self.side.map.room());
            self.show_height(height, window, cx);
        }
    }

    fn scroll_from_map(&self, distance: f64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.view(cx) {
            view.update(cx, |view, cx| view.scroll_by(distance, cx));
            window.invalidate_character_coordinates();
        }
    }

    fn press_key_on_map(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = match event.keystroke.key.as_str() {
            "g" if event.keystroke.modifiers == gpui::Modifiers::shift() => "end",
            _ if !is_plain(event) => return,
            "j" => "down",
            "k" => "up",
            key => key,
        };
        let map = self.map_of_chapter(cx);
        let titles = map.map(|map| map.titles()).unwrap_or_default();
        let chosen = self.side.map.chosen;
        let chosen = titles.iter().position(|title| Some(*title) == chosen);
        let page = self.view(cx).map_or(0.0, |view| {
            view.read(cx).page().layout().view_height() * PAGE_STEP
        });
        if let Some(next) = stepped(key, chosen, titles.len()) {
            self.side.map.chosen = Some(titles[next]);
            if let Some(view) = self.view(cx) {
                let place = Position::new(titles[next], 0);
                view.update(cx, |view, cx| view.centre_on(place, cx));
                window.invalidate_character_coordinates();
            }
        } else {
            match (key, chosen) {
                ("escape", _) => self.settle_focus(window, cx),
                ("enter" | "space", Some(row)) => self.open_heading(titles[row], window, cx),
                ("pagedown", _) => self.scroll_from_map(page, window, cx),
                ("pageup", _) => self.scroll_from_map(-page, window, cx),
                ("down", _) => self.scroll_from_map(KEY_STEP, window, cx),
                ("up", _) => self.scroll_from_map(-KEY_STEP, window, cx),
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn map_was_placed(&mut self, area: Bounds<Pixels>, cx: &mut Context<Self>) {
        let band = self
            .map_of_chapter(cx)
            .and_then(|map| self.band_on(&map, cx));
        if self.side.map.area != area || self.side.map.drawn_band != band {
            self.side.map.area = area;
            self.side.map.drawn_band = band;
            let main = cx.entity();
            cx.defer(move |cx| main.update(cx, |_, cx| cx.notify()));
        }
    }

    fn title_on_map(
        &self,
        entry: &Entry,
        from: f32,
        current: Option<Id>,
        is_focused: bool,
        cx: &App,
    ) -> Option<AnyElement> {
        let Look::Title { level, text } = &entry.look else {
            return None;
        };
        let theme = Theme::of(cx);
        let is_current = current == Some(entry.id);
        let is_marked = is_focused && self.side.map.chosen == Some(entry.id);
        let is_large = *level <= 1;
        let selector = text.clone();
        let title = div()
            .id(("map-title", entry.top.to_bits() as usize))
            .debug_selector(move || format!("map-{selector}"))
            .role(Role::ListBoxOption)
            .aria_label(text.clone())
            .aria_selected(is_current)
            .when(
                is_marked,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .absolute()
            .left(px(EDGE - 4.0 + INDENT * f32::from(entry.depth)))
            .right(px(EDGE - 4.0))
            .top(px(entry.top - from))
            .h(px(entry.height()))
            .px(px(3.0))
            .flex()
            .items_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_marked {
                theme.accent
            } else {
                theme.border.opacity(0.0)
            })
            .text_size(px(if is_large {
                LARGE_TITLE_TEXT
            } else {
                SMALL_TITLE_TEXT
            }))
            .font_weight(if is_large {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .when(is_current, |title| title.text_color(theme.accent))
            .child(div().min_w_0().truncate().child(text.clone()));
        Some(title.into_any_element())
    }

    pub(super) fn minimap(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Theme::of(cx);
        let map = self.map_of_chapter(cx).unwrap_or_default();
        let room = self.side.map.room();
        let band = self.band_on(&map, cx);
        let from = moved_up_by(map.height, room, band.unwrap_or([TOP; 2]));
        let shown = map.between(from, from + room);
        let current = self.section_around_caret(cx);
        let is_focused = self.side.map.focus.is_focused(window);
        let titles: Vec<_> = shown
            .iter()
            .filter_map(|entry| self.title_on_map(entry, from, current, is_focused, cx))
            .collect();
        let bars = bars_of(
            shown,
            in_units(self.side.map.area.size.width),
            from,
            theme.muted.opacity(BAR_OPACITY),
        );
        let band = band.map(|[top, bottom]| {
            div()
                .debug_selector(|| "map-band".into())
                .absolute()
                .left_0()
                .right_0()
                .top(px(top - from))
                .h(px(bottom - top))
                .bg(theme.accent_soft)
                .border_y_1()
                .border_color(theme.accent)
        });
        let main = cx.entity();
        let pulled = main.clone();
        let drawing = canvas(
            move |bounds, _, cx| main.update(cx, |main, cx| main.map_was_placed(bounds, cx)),
            move |bounds, (), window, cx| {
                for ([left, top, width, height], color) in bars.bounds {
                    let origin = point(px(left), px(top));
                    let area = Bounds::new(bounds.origin + origin, size(px(width), px(height)));
                    window.paint_quad(fill(area, color));
                }
                follow_pull(&pulled, window, cx);
            },
        )
        .absolute()
        .size_full();
        div()
            .id("minimap")
            .debug_selector(|| "minimap".into())
            .role(Role::ListBox)
            .aria_label("Minimap")
            .track_focus(&self.side.map.focus)
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_map))
            .on_scroll(cx.listener(|main, event: &ScrollEvent, window, cx| {
                let distance = -f32::from(event.delta.pixel_delta(WHEEL_LINE).y);
                main.scroll_from_map(distance.into(), window, cx);
            }))
            .on_key_down(cx.listener(Self::press_key_on_map))
            .children(band)
            .child(drawing)
            .children(titles)
            .into_any_element()
    }
}

fn follow_pull(main: &Entity<MainWindow>, window: &mut Window, cx: &App) {
    if main.read(cx).side.map.press.is_none() {
        return;
    }
    let moved = main.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            cx.stop_propagation();
            moved.update(cx, |main, cx| main.pull_map(event, window, cx));
        }
    });
    let released = main.clone();
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            released.update(cx, |main, cx| {
                main.side.map.press = None;
                cx.notify();
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use odist_core::{StyleSheet, Text};

    fn paragraph(text: &str, style: StyleRef) -> Node {
        Node::paragraph(Text::plain(text)).styled(style)
    }

    fn chapter() -> (Document, Map) {
        let nodes = vec![
            paragraph("One", StyleRef::Heading(1)),
            paragraph(&"a".repeat(200), StyleRef::Body),
            Node::horizontal_line(),
            paragraph("Two", StyleRef::Heading(2)),
            paragraph("", StyleRef::Body),
        ];
        let roots = nodes.iter().map(|node| node.id).collect();
        let document = Document::from_nodes(Id::generate(), roots, nodes).unwrap();
        let map = Map::of(&document, StyleSheet::default().resolved());
        (document, map)
    }

    #[test]
    fn every_block_has_its_place_below_the_one_before() {
        let (document, map) = chapter();
        let ids: Vec<Id> = map.entries.iter().map(|entry| entry.id).collect();
        assert_eq!(ids, document.roots());
        for pair in map.entries.windows(2) {
            assert!(pair[0].bottom() <= pair[1].top);
        }
        assert_eq!(map.entries[1].height(), 3.0 * LINE);
        assert_eq!(map.entries[4].height(), LINE);
        assert_eq!(map.titles(), [ids[0], ids[3]]);
    }

    #[test]
    fn a_place_on_the_map_leads_to_the_text_and_back() {
        let (document, map) = chapter();
        let text = &map.entries[1];
        let place = map.place_at(text.top + LINE * 1.5).unwrap();
        assert_eq!(place, Position::new(text.id, CHARACTERS_IN_A_LINE));
        let band = map.band(&document, [place, place]).unwrap();
        assert_eq!(band, [text.top + LINE, text.top + 2.0 * LINE]);
        let rule = &map.entries[2];
        assert_eq!(map.place_at(rule.top + 1.0).unwrap().node, text.id);
        assert_eq!(map.place_at(-5.0).unwrap().node, map.entries[0].id);
        assert_eq!(map.place_at(9_000.0).unwrap().node, map.entries[4].id);
        assert_eq!(Map::default().place_at(0.0), None);
    }

    #[test]
    fn a_long_map_moves_with_the_band_and_reaches_both_ends() {
        assert_eq!(moved_up_by(400.0, 500.0, [100.0, 200.0]), 0.0);
        assert_eq!(moved_up_by(2_000.0, 500.0, [TOP, 60.0]), 0.0);
        assert_eq!(moved_up_by(2_000.0, 500.0, [1_950.0, 2_000.0]), 1_500.0);
    }

    #[test]
    fn pulling_crosses_a_long_map_within_the_panel() {
        let press = Press {
            mouse: 0.0,
            height: 0.0,
        };
        assert_eq!(press.height_with_mouse_at(500.0, 2_000.0, 500.0), 2_000.0);
        assert_eq!(press.height_with_mouse_at(-5.0, 2_000.0, 500.0), 0.0);
        assert_eq!(press.height_with_mouse_at(50.0, 100.0, 500.0), 50.0);
    }
}
