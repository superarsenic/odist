mod feet;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use crate::row_group::{RowGroup, RowSource};
use feet::Feet;
pub(crate) use feet::LineMark;
use odist_core::{Id, ParagraphBreak};

pub(crate) const BREAK_TOLERANCE: f32 = 0.5;
const ROUNDING_TOLERANCE: f32 = 0.1;
const EVEN_LINES_TOLERANCE: f32 = 1.0 / 256.0;
const SMALLEST_ROW: f32 = 2.0;
const LEAST_LINES: usize = 2;
const LEAST_BALANCED_SHARE: f32 = 0.5;
const GRID_STEPS_PER_UNIT: f32 = 64.0;

pub(crate) fn on_grid(length: f32) -> f32 {
    (length * GRID_STEPS_PER_UNIT).round() / GRID_STEPS_PER_UNIT
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Row {
    pub(crate) page: u32,
    pub(crate) top: f32,
    pub(crate) height: f32,
    pub(crate) columns: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cursor {
    pub(crate) row: Row,
    pub(crate) column: u8,
    pub(crate) y: f32,
}

impl Cursor {
    pub(crate) const NOWHERE: Self = Self::at_start_of(Row {
        page: 0,
        top: 0.0,
        height: 0.0,
        columns: 0,
    });

    const fn at_start_of(row: Row) -> Self {
        Self {
            row,
            column: 0,
            y: 0.0,
        }
    }

    pub(crate) fn below(self, distance: f32) -> Self {
        Self {
            y: self.y + distance,
            ..self
        }
    }

    fn column_order(self) -> (u32, f32, u8) {
        (self.row.page, self.row.top, self.column)
    }

    pub(crate) fn is_in_same_column_as(self, other: Self) -> bool {
        self.column_order() == other.column_order()
    }

    pub(crate) fn is_in_earlier_column_than(self, other: Self) -> bool {
        self.column_order() < other.column_order()
    }

    pub(crate) fn later(self, other: Self) -> Self {
        if (self.column_order(), self.y) < (other.column_order(), other.y) {
            other
        } else {
            self
        }
    }

    fn is_inside(self, row: Row) -> bool {
        self.row.page == row.page
            && self.row.top == row.top
            && (self.column > 0 || self.y > BREAK_TOLERANCE)
    }

    fn differs_only_by_page(self, other: Self) -> bool {
        let row = Row {
            page: other.row.page,
            ..self.row
        };
        Self { row, ..self } == other
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PageRoom {
    top: f32,
    height: f32,
    shown: f32,
}

impl PageRoom {
    fn of_height(height: f32) -> Self {
        Self {
            top: 0.0,
            height,
            shown: height,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Frames {
    page_height: f32,
    rooms: Arc<Vec<PageRoom>>,
    limited: Option<Row>,
    keeps_space_between_pages: bool,
    pub(crate) inset: f32,
}

impl Frames {
    pub(crate) fn new(page_height: f32) -> Self {
        Self {
            page_height,
            rooms: Arc::default(),
            limited: None,
            keeps_space_between_pages: true,
            inset: 0.0,
        }
    }

    fn of_notes(page_height: f32) -> Self {
        Self {
            keeps_space_between_pages: false,
            ..Self::new(page_height)
        }
    }

    pub(crate) fn with_inset(&self, inset: f32) -> Self {
        Self {
            inset,
            ..self.clone()
        }
    }

    pub(crate) fn first_page_unlike(&self, other: &Self) -> u32 {
        let without_limit = |frames: &Self| (frames.page_height, frames.inset);
        if without_limit(self) != without_limit(other) {
            return 0;
        }
        let limited = [self.limited, other.limited].into_iter().flatten();
        let limited = limited.map(|row| row.page).min();
        let count = self.rooms.len().max(other.rooms.len());
        let pages = 0..u32::try_from(count).unwrap_or(u32::MAX);
        let mut pages = pages.filter(|page| self.room_of(*page) != other.room_of(*page));
        limited.into_iter().chain(pages.next()).min().unwrap_or(0)
    }

    fn room_of(&self, page: u32) -> PageRoom {
        let whole = PageRoom::of_height(self.page_height);
        self.rooms.get(page as usize).copied().unwrap_or(whole)
    }

    pub(crate) fn room(&self) -> f32 {
        self.page_height - self.inset
    }

    pub(crate) fn starts_column(&self, cursor: Cursor) -> bool {
        cursor.y <= self.inset + BREAK_TOLERANCE
    }

    pub(crate) fn advanced(&self, from: Cursor, distance: f32) -> Cursor {
        let (mut cursor, mut left) = (from, distance);
        while cursor.y + left > cursor.row.height + BREAK_TOLERANCE {
            left -= (cursor.row.height - cursor.y).max(0.0);
            cursor = self.following(cursor);
        }
        cursor.below(left)
    }

    fn shown_height(&self, row: Row) -> f32 {
        let room = self.room_of(row.page);
        row.height.min(room.shown)
    }

    fn page(&self, page: u32, columns: u8) -> Cursor {
        let room = self.room_of(page);
        let row = Row {
            page,
            top: room.top,
            height: room.height,
            columns,
        };
        Cursor::at_start_of(self.within_limit(row))
    }

    fn within_limit(&self, row: Row) -> Row {
        match self.limited {
            Some(limited) if limited.page == row.page && limited.top == row.top => limited,
            _ => row,
        }
    }

    pub(crate) fn following(&self, cursor: Cursor) -> Cursor {
        let next = if cursor.column + 1 < cursor.row.columns {
            Cursor {
                column: cursor.column + 1,
                y: 0.0,
                ..cursor
            }
        } else {
            self.page(cursor.row.page + 1, cursor.row.columns)
        };
        next.below(self.inset)
    }

    pub(crate) fn settled(&self, mut cursor: Cursor) -> Cursor {
        while cursor.y + ROUNDING_TOLERANCE >= cursor.row.height {
            let left_over = (cursor.y - cursor.row.height).max(0.0);
            cursor = self.following(cursor);
            if self.keeps_space_between_pages {
                cursor = cursor.below(left_over);
            }
        }
        cursor
    }

    fn place(&self, cursor: Cursor, size: f32) -> Cursor {
        let mut cursor = self.settled(cursor);
        let is_full = |cursor: Cursor| cursor.row.height >= self.page_height;
        if cursor.y + size <= cursor.row.height + BREAK_TOLERANCE
            || (self.starts_column(cursor) && is_full(cursor))
        {
            return cursor;
        }
        loop {
            cursor = self.following(cursor);
            if cursor.y + size <= cursor.row.height + BREAK_TOLERANCE || is_full(cursor) {
                return cursor;
            }
        }
    }

    pub(crate) fn fit(&self, cursor: Cursor, size: f32) -> Cursor {
        if size > 0.0 && size <= self.room() {
            self.place(cursor, size)
        } else {
            cursor
        }
    }

    fn below_row(&self, row: Row, gap: f32, columns: u8) -> Cursor {
        let top = row.top + row.height + gap;
        let room = self.room_of(row.page);
        let height = room.top + room.height - top;
        if height < SMALLEST_ROW {
            return self.page(row.page + 1, columns);
        }
        Cursor::at_start_of(Row {
            page: row.page,
            top,
            height,
            columns,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tops {
    Even(f32),
    Each(Arc<[f32]>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lines {
    count: usize,
    tops: Tops,
}

impl Lines {
    pub(crate) fn even(count: usize, height: f32) -> Self {
        Self {
            count,
            tops: Tops::Even(height),
        }
    }

    pub(crate) fn of(tops: impl ExactSizeIterator<Item = f32> + Clone, bottom: f32) -> Self {
        let count = tops.len();
        let height = bottom / count as f32;
        let is_even = tops
            .clone()
            .enumerate()
            .all(|(line, top)| (top - line as f32 * height).abs() < EVEN_LINES_TOLERANCE);
        let tops = if is_even {
            Tops::Even(height)
        } else {
            Tops::Each(tops.chain([bottom]).collect())
        };
        Self { count, tops }
    }

    pub(crate) fn top(&self, line: usize) -> f32 {
        on_grid(match &self.tops {
            Tops::Even(height) => line as f32 * height,
            Tops::Each(tops) => tops[line],
        })
    }

    fn height(&self) -> f32 {
        self.top(self.count)
    }

    pub(crate) fn first_lines_height(&self) -> f32 {
        self.top(self.kept_together(0))
    }

    fn kept_together(&self, first: usize) -> usize {
        let left = self.count - first;
        if first == 0 && left == LEAST_LINES + 1 {
            left
        } else {
            left.min(LEAST_LINES)
        }
    }

    fn without_stranded(&self, first: usize, next: usize) -> usize {
        let left = self.count - next;
        let earlier = (next + left).saturating_sub(LEAST_LINES);
        let least = if first == 0 { LEAST_LINES } else { 1 };
        if left > 0 && left < LEAST_LINES && earlier >= first + least {
            earlier
        } else {
            next
        }
    }

    fn fitting(&self, first: usize, cursor: Cursor) -> usize {
        let start = cursor.y - self.top(first);
        let fits = |line: usize| {
            start + self.top(line + 1) <= cursor.row.height + BREAK_TOLERANCE
                && start + self.top(line) + ROUNDING_TOLERANCE < cursor.row.height
        };
        let (mut low, mut high) = (first + 1, self.count);
        while low < high {
            let middle = usize::midpoint(low, high);
            if fits(middle) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fragment {
    pub(crate) first_line: usize,
    pages_after_item: u32,
    pub(crate) row_top: f32,
    pub(crate) columns: u8,
    pub(crate) column: u8,
    pub(crate) y: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leaf {
    pub(crate) id: Id,
    pub(crate) before: f32,
    pub(crate) after: f32,
    pub(crate) lines: Lines,
    pub(crate) keeps_with_next: bool,
    pub(crate) is_caption: bool,
    pub(crate) has_caption: bool,
    pub(crate) marks: Vec<LineMark>,
    pub(crate) fragments: Vec<Fragment>,
}

impl Leaf {
    fn height(&self) -> f32 {
        self.before + self.lines.height() + self.after
    }

    fn place(&mut self, frames: &Frames, mut cursor: Cursor, item_page: u32) -> Cursor {
        self.fragments.clear();
        cursor = cursor.below(self.before);
        let mut line = 0;
        while line < self.lines.count {
            let top = self.lines.top(line);
            let together = self.lines.kept_together(line);
            cursor = frames.place(cursor, self.lines.top(line + together) - top);
            self.fragments.push(Fragment {
                first_line: line,
                pages_after_item: cursor.row.page - item_page,
                row_top: cursor.row.top,
                columns: cursor.row.columns,
                column: cursor.column,
                y: cursor.row.top + cursor.y,
            });
            let fitting = self.lines.fitting(line, cursor);
            let next = self.lines.without_stranded(line, fitting);
            cursor = cursor.below(self.lines.top(next) - top);
            if next < fitting {
                cursor = frames.following(cursor);
            }
            line = next;
        }
        cursor.below(self.after)
    }

    pub(crate) fn lines_of(&self, fragment: usize) -> Range<usize> {
        let next = self.fragments.get(fragment + 1);
        self.fragments[fragment].first_line..next.map_or(self.lines.count, |next| next.first_line)
    }

    fn start(&self, entry: Cursor) -> Cursor {
        let Some(first) = self.fragments.first() else {
            return entry;
        };
        let row = Row {
            page: entry.row.page + first.pages_after_item,
            top: first.row_top,
            ..entry.row
        };
        Cursor {
            row,
            column: first.column,
            y: (first.y - first.row_top - self.before).max(0.0),
        }
    }

    pub(crate) fn fragment_of(&self, line: usize) -> Option<&Fragment> {
        let after = self
            .fragments
            .partition_point(|fragment| fragment.first_line <= line);
        self.fragments.get(after.checked_sub(1)?)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Text,
    Start,
    End,
    Rows,
    Turned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) id: Id,
    pub(crate) part: Part,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Edge {
    pub(crate) outside: f32,
    pub(crate) inside: f32,
    pub(crate) kept_below: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Content {
    Text(Leaf),
    Start(Edge),
    End(Edge),
    Rows(RowGroup),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Unit {
    pub(crate) content: Content,
    pub(crate) columns: u8,
    pub(crate) break_before: Option<ParagraphBreak>,
    entry: Cursor,
    at: Cursor,
    exit: Cursor,
    is_balanced: bool,
    ends_balanced_band: bool,
}

impl Unit {
    pub(crate) fn new(content: Content, columns: u8, break_before: Option<ParagraphBreak>) -> Self {
        let nowhere = Cursor::at_start_of(Row {
            page: 0,
            top: 0.0,
            height: 0.0,
            columns,
        });
        Self {
            content,
            columns,
            break_before,
            entry: nowhere,
            at: nowhere,
            exit: nowhere,
            is_balanced: false,
            ends_balanced_band: false,
        }
    }

    pub(crate) fn text(&self) -> Option<&Leaf> {
        match &self.content {
            Content::Text(leaf) => Some(leaf),
            _ => None,
        }
    }

    pub(crate) fn entry_page(&self) -> u32 {
        self.entry.row.page
    }

    pub(crate) fn exit(&self) -> Cursor {
        self.exit
    }

    pub(crate) fn at(&self) -> Cursor {
        self.at
    }

    fn forget_split(&mut self) {
        if let Content::Rows(group) = &mut self.content {
            group.forget_split();
        }
    }

    fn starts_page(&self) -> bool {
        self.break_before.is_some_and(ParagraphBreak::starts_page)
    }

    fn depends_on_next(&self) -> bool {
        match &self.content {
            Content::Text(leaf) => leaf.keeps_with_next || leaf.is_caption || leaf.has_caption,
            Content::Start(_) => true,
            Content::Rows(group) => group.is_header,
            Content::End(_) => false,
        }
    }

    pub(crate) fn page_of(&self, fragment: &Fragment) -> u32 {
        self.entry.row.page + fragment.pages_after_item
    }

    fn last_page(&self) -> u32 {
        match &self.content {
            Content::Text(leaf) => match leaf.fragments.last() {
                Some(last) => self.page_of(last),
                None => self.at.row.page,
            },
            Content::Rows(_) => self.exit.row.page,
            Content::Start(_) | Content::End(_) => self.at.row.page,
        }
    }

    fn first_page(&self) -> u32 {
        self.at.row.page
    }

    fn place(&mut self, frames: &Frames, entry: Cursor, kept: f32, source: &dyn RowSource) {
        self.entry = entry;
        (self.at, self.exit) = match &mut self.content {
            Content::Text(leaf) => {
                let exit = leaf.place(frames, frames.fit(entry, kept), entry.row.page);
                (leaf.start(entry), exit)
            }
            Content::Rows(group) => group.place(frames, entry, kept, source),
            Content::Start(edge) => {
                let needed = edge
                    .kept_below
                    .map_or(0.0, |below| edge.inside + kept + below);
                let at = frames.settled(frames.fit(entry.below(edge.outside), needed));
                (at, at.below(edge.inside))
            }
            Content::End(edge) => {
                let bottom = entry.y + edge.inside;
                let at = Cursor {
                    y: bottom.min(entry.row.height),
                    ..entry
                };
                (at, at.below(edge.outside))
            }
        };
        self.is_balanced = false;
        self.ends_balanced_band = false;
    }

    fn move_by_pages(&mut self, former: u32, page: u32) {
        for cursor in [&mut self.entry, &mut self.at, &mut self.exit] {
            cursor.row.page = (cursor.row.page + page).saturating_sub(former);
        }
    }
}

fn kept_height(units: &[Unit], index: usize, page_height: f32) -> f32 {
    let is_joined =
        |next: &usize| units[*next].break_before.is_none() && !starts_band(units, *next);
    let following = (index + 1..units.len()).take_while(is_joined);
    let mut chain = std::iter::once(index).chain(following).peekable();
    let mut leaves = std::iter::from_fn(|| {
        let unit = chain.next_if(|unit| units[*unit].text().is_some())?;
        units[unit].text()
    })
    .peekable();
    let mut kept = 0.0;
    let mut is_open = false;
    while let Some(leaf) = leaves.next() {
        if leaf.has_caption
            && let Some(caption) = leaves.next()
        {
            kept += leaf.height() + caption.height();
            if !caption.keeps_with_next || leaves.peek().is_none() || kept > page_height {
                return kept;
            }
            continue;
        }
        if leaf.keeps_with_next && kept <= page_height {
            kept += leaf.height();
            is_open = true;
        } else if kept > 0.0 {
            return kept + leaf.before + leaf.lines.first_lines_height();
        } else {
            return 0.0;
        }
    }
    drop(leaves);
    match chain.next() {
        Some(next) if is_open => kept + start_of_text_after(&units[next..]),
        _ => 0.0,
    }
}

#[derive(Debug)]
pub(crate) struct Flow {
    keys: Vec<Key>,
    units: Vec<Unit>,
    last_found: Cell<usize>,
    touched: BTreeSet<usize>,
    unplaced: BTreeSet<usize>,
    placed: u64,
    frames: Frames,
    feet: Feet,
}

impl Default for Flow {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            units: Vec::new(),
            last_found: Cell::new(0),
            touched: BTreeSet::new(),
            unplaced: BTreeSet::new(),
            placed: 0,
            frames: Frames::new(0.0),
            feet: Feet::default(),
        }
    }
}

impl Flow {
    pub(crate) fn units(&self) -> &[Unit] {
        &self.units
    }

    pub(crate) fn keys(&self) -> &[Key] {
        &self.keys
    }

    pub(crate) fn placed(&self) -> u64 {
        self.placed
    }

    pub(crate) fn touched(&self) -> impl Iterator<Item = usize> + '_ {
        self.touched.iter().copied()
    }

    pub(crate) fn touch(&mut self, index: usize) {
        if let Some(unit) = self.units.get_mut(index) {
            unit.forget_split();
            self.touched.insert(index);
        }
    }

    pub(crate) fn touch_row(&mut self, index: usize, row: usize) {
        if let Some(unit) = self.units.get_mut(index) {
            if let Content::Rows(group) = &mut unit.content {
                group.change_row(row);
            }
            self.touched.insert(index);
        }
    }

    pub(crate) fn touch_everything(&mut self) {
        self.units.iter_mut().for_each(Unit::forget_split);
        self.touched = (0..self.units.len()).collect();
    }

    pub(crate) fn len(&self) -> usize {
        self.units.len()
    }

    pub(crate) fn key(&self, index: usize) -> Option<Key> {
        self.keys.get(index).copied()
    }

    pub(crate) fn position(&self, key: Key) -> Option<usize> {
        let near = self.last_found.get().min(self.keys.len());
        let (before, after) = self.keys.split_at(near);
        let found = after
            .iter()
            .position(|known| *known == key)
            .map(|index| near + index)
            .or_else(|| before.iter().rposition(|known| *known == key))?;
        self.last_found.set(found);
        Some(found)
    }

    pub(crate) fn end_of(&self, start: usize) -> Option<usize> {
        let key = self.key(start)?;
        if key.part != Part::Start {
            return Some(start + 1);
        }
        let end = Key {
            part: Part::End,
            ..key
        };
        let after = self.keys[start..].iter().position(|known| *known == end)?;
        Some(start + after + 1)
    }

    pub(crate) fn replace(&mut self, old: Range<usize>, keys: &[Key]) {
        let known = &self.keys[old.clone()];
        let same_start = std::iter::zip(known, keys)
            .take_while(|(old, new)| old == new)
            .count();
        let same_end = std::iter::zip(
            known[same_start..].iter().rev(),
            keys[same_start..].iter().rev(),
        )
        .take_while(|(old, new)| old == new)
        .count();
        let changed = old.start + same_start..old.end - same_end;
        if !changed.is_empty() || same_start + same_end < keys.len() {
            self.splice(changed, &keys[same_start..keys.len() - same_end]);
        }
    }

    pub(crate) fn splice(&mut self, old: Range<usize>, keys: &[Key]) {
        let nothing = Edge {
            outside: 0.0,
            inside: 0.0,
            kept_below: None,
        };
        let empty = Unit::new(Content::End(nothing), 1, None);
        self.units
            .splice(old.clone(), std::iter::repeat_n(empty, keys.len()));
        self.keys.splice(old.clone(), keys.iter().copied());
        let added = keys.len();
        self.touched = std::mem::take(&mut self.touched)
            .into_iter()
            .filter(|index| !old.contains(index))
            .map(|index| {
                if index < old.start {
                    index
                } else {
                    index - old.len() + added
                }
            })
            .chain(old.start..old.start + added)
            .collect();
        let after = old.start + added;
        self.touch(after.min(self.units.len().saturating_sub(1)));
    }

    pub(crate) fn describe(&mut self, index: usize, mut unit: Unit) {
        let old = &mut self.units[index];
        if let (Content::Rows(new), Content::Rows(old)) = (&mut unit.content, &mut old.content) {
            new.continue_from(old);
        }
        *old = Unit {
            entry: old.entry,
            at: old.at,
            exit: old.exit,
            is_balanced: old.is_balanced,
            ends_balanced_band: old.ends_balanced_band,
            ..unit
        };
    }

    pub(crate) fn head_rows(&mut self, header: usize) {
        let Some(Content::Rows(head)) = self.units.get(header).map(|unit| &unit.content) else {
            return;
        };
        if !head.is_header {
            return;
        }
        let (table, height) = (head.table, head.height);
        for index in header + 1..self.units.len() {
            match &mut self.units[index].content {
                Content::Rows(group) if group.table == table => {
                    if group.header != height {
                        group.header = height;
                        self.unplaced.insert(index);
                    }
                }
                _ => return,
            }
        }
    }

    pub(crate) fn settle(&mut self, page_height: f32, source: &dyn RowSource) {
        self.unplaced.append(&mut self.touched);
        let is_other_height = self.frames.page_height != page_height;
        if is_other_height || self.has_notes() != self.has_feet() {
            self.forget_feet(page_height);
        }
        if self.has_notes() {
            self.settle_with_notes(source);
            return;
        }
        let frames = self.frames.clone();
        while let Some(first) = self.unplaced.first().copied() {
            self.settle_from(first, &frames, source);
        }
    }

    fn settle_from(&mut self, first: usize, frames: &Frames, source: &dyn RowSource) {
        for index in self.start_for(first)..self.units.len() {
            let entry = self.entry_of(index, frames, source);
            let is_touched = self.unplaced.remove(&index);
            let known = &self.units[index];
            let lands_as_before = index > first
                && !is_touched
                && !known.is_balanced
                && entry.differs_only_by_page(known.entry);
            if lands_as_before {
                self.move_to_page(index, entry.row.page);
                return;
            }
            self.place(index, entry, frames, source);
        }
    }

    fn start_for(&self, touched: usize) -> usize {
        let mut start = touched;
        while start > 0 && self.units[start - 1].depends_on_next() {
            start -= 1;
        }
        let is_below_balanced_band = |start: usize| {
            self.units[start - 1].ends_balanced_band
                && self.starts_band(start)
                && !self.units[start].starts_page()
        };
        if start > 0 && self.units[start - 1].is_balanced && !is_below_balanced_band(start) {
            start -= 1;
            while !self.starts_band(start) && self.units[start - 1].is_balanced {
                start -= 1;
            }
        }
        start
    }

    fn starts_band(&self, index: usize) -> bool {
        starts_band(&self.units, index)
    }

    fn move_to_page(&mut self, first: usize, page: u32) {
        let former = self.units[first].entry.row.page;
        if page == former {
            return;
        }
        for unit in &mut self.units[first..] {
            unit.move_by_pages(former, page);
        }
    }

    fn entry_of(&mut self, index: usize, frames: &Frames, source: &dyn RowSource) -> Cursor {
        let columns = self.units[index].columns;
        if index == 0 {
            return frames.page(0, columns);
        }
        let before = self.units[index - 1].exit;
        if !self.starts_band(index) {
            before
        } else if self.units[index].starts_page() {
            frames.page(before.row.page + 1, columns)
        } else {
            self.below_band(index, frames, source)
        }
    }

    fn below_band(&mut self, end: usize, frames: &Frames, source: &dyn RowSource) -> Cursor {
        let columns = self.units[end].columns;
        let last = &self.units[end - 1];
        let row = last.exit.row;
        if row.columns == 1 {
            let used = last.exit.y.clamp(1.0, row.height.max(1.0));
            return frames.below_row(
                Row {
                    height: used,
                    ..row
                },
                0.0,
                columns,
            );
        }
        let gap = match &last.content {
            Content::Text(leaf) => leaf.after,
            Content::Start(edge) | Content::End(edge) => edge.outside,
            Content::Rows(_) => 0.0,
        };
        if !last.ends_balanced_band {
            self.balance(end, frames, source);
        }
        frames.below_row(self.units[end - 1].exit.row, gap, columns)
    }

    fn balance(&mut self, end: usize, frames: &Frames, source: &dyn RowSource) {
        let exit = self.units[end - 1].exit;
        let row = exit.row;
        let mut first = end - 1;
        while !self.starts_band(first) && self.units[first].entry.is_inside(row) {
            first -= 1;
        }
        let entry = self.units[first].entry;
        let used = f32::from(exit.column) * row.height + exit.y.min(row.height);
        let mut too_short = on_grid(used / f32::from(row.columns) * LEAST_BALANCED_SHARE);
        let mut enough = row.height;
        while enough - too_short > BREAK_TOLERANCE {
            let middle = on_grid(f32::midpoint(too_short, enough));
            if self.fits_in(
                first..end,
                entry,
                Row {
                    height: middle,
                    ..row
                },
                frames,
                source,
            ) {
                enough = middle;
            } else {
                too_short = middle;
            }
        }
        let height = enough.max(1.0);
        self.fits_in(first..end, entry, Row { height, ..row }, frames, source);
        self.units[first].entry = entry;
        for unit in &mut self.units[first..end] {
            unit.is_balanced = true;
        }
        self.units[end - 1].ends_balanced_band = true;
    }

    fn fits_in(
        &mut self,
        band: Range<usize>,
        entry: Cursor,
        row: Row,
        frames: &Frames,
        source: &dyn RowSource,
    ) -> bool {
        let frames = Frames {
            limited: Some(row),
            ..frames.clone()
        };
        let mut cursor = Cursor {
            row: frames.within_limit(entry.row),
            ..entry
        };
        for index in band.clone() {
            self.place(index, cursor, &frames, source);
            cursor = self.units[index].exit;
        }
        self.units[band.end - 1].last_page() == row.page
    }

    fn place(&mut self, index: usize, entry: Cursor, frames: &Frames, source: &dyn RowSource) {
        let kept = kept_with_next(&self.units, index, frames.page_height);
        self.units[index].place(frames, entry, kept, source);
        self.placed += 1;
    }

    pub(crate) fn page_count(&self) -> u32 {
        let pages = self.units.last().map_or(1, |unit| unit.last_page() + 1);
        pages.max(self.pages_with_notes())
    }

    pub(crate) fn units_on(&self, page: u32) -> Range<usize> {
        let first = self.units.partition_point(|unit| unit.last_page() < page);
        let count = self.units[first..].partition_point(|unit| unit.first_page() <= page);
        first..first + count
    }
}

fn starts_band(units: &[Unit], index: usize) -> bool {
    index == 0 || units[index].starts_page() || units[index].columns != units[index - 1].columns
}

fn kept_with_next(units: &[Unit], index: usize, page_height: f32) -> f32 {
    match &units[index].content {
        Content::Text(leaf) => {
            let kept = if leaf.is_caption {
                caption_with_its_table(units, index, page_height)
            } else {
                0.0
            };
            if kept > 0.0 || !(leaf.keeps_with_next || leaf.has_caption) {
                return kept;
            }
            kept_height(units, index, page_height)
        }
        Content::Start(edge) if edge.kept_below.is_some() => {
            start_of_text_after(&units[index + 1..])
        }
        Content::Rows(group) if group.is_header => first_rows_height(units, index),
        _ => 0.0,
    }
}

fn caption_with_its_table(units: &[Unit], index: usize, page_height: f32) -> f32 {
    let caption = units[index].text().map_or(0.0, Leaf::height);
    let next = index + 1;
    match (units.get(next), units.get(next + 1)) {
        (
            Some(Unit {
                content: Content::Start(edge),
                break_before: None,
                ..
            }),
            Some(Unit {
                content: Content::Rows(group),
                ..
            }),
        ) if !starts_band(units, next) => {
            let above = caption + edge.outside;
            let kept = above + first_rows_height(units, next + 1);
            if kept <= page_height || !group.is_header {
                kept
            } else {
                above + group.height
            }
        }
        _ => 0.0,
    }
}

fn first_rows_height(units: &[Unit], index: usize) -> f32 {
    let group_at = |index: usize| match &units.get(index)?.content {
        Content::Rows(group) => Some(group),
        _ => None,
    };
    match group_at(index) {
        Some(group) if group.is_header => {
            group.height + group_at(index + 1).map_or(0.0, |next| next.start)
        }
        Some(group) => group.start,
        None => 0.0,
    }
}

fn start_of_text_after(units: &[Unit]) -> f32 {
    let mut height = 0.0;
    for (index, unit) in units.iter().enumerate() {
        match &unit.content {
            Content::Start(edge) => height += edge.outside + edge.inside,
            Content::Text(leaf) => {
                return height + leaf.before + leaf.lines.first_lines_height();
            }
            Content::Rows(_) => return height + first_rows_height(units, index),
            Content::End(_) => break,
        }
    }
    height
}

pub(crate) fn place_all(
    units: &mut [Unit],
    frames: &Frames,
    entry: Cursor,
    source: &dyn RowSource,
) -> Cursor {
    let mut cursor = entry;
    for index in 0..units.len() {
        let kept = kept_with_next(units, index, frames.room());
        units[index].place(frames, cursor, kept, source);
        cursor = units[index].exit;
    }
    cursor
}

pub(crate) fn areas_between(start: Cursor, end: Cursor, frames: &Frames) -> Vec<FlowArea> {
    let mut from = start;
    let mut areas = Vec::new();
    loop {
        let is_last = (from.row.page, from.column) >= (end.row.page, end.column);
        let bottom = if is_last {
            end.y
        } else {
            frames.shown_height(from.row)
        };
        areas.push(FlowArea {
            page: from.row.page,
            column: from.column,
            columns: from.row.columns,
            row_top: from.row.top,
            y: from.row.top + from.y,
            height: (bottom - from.y).max(0.0),
        });
        if is_last {
            return areas;
        }
        from = frames.following(from);
        if from.row.page == end.row.page {
            from.row = end.row;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FlowArea {
    pub(crate) page: u32,
    pub(crate) column: u8,
    pub(crate) columns: u8,
    pub(crate) row_top: f32,
    pub(crate) y: f32,
    pub(crate) height: f32,
}

#[cfg(test)]
mod tests {
    use super::{
        Content, Cursor, Edge, Flow, Frames, Key, Leaf, Lines, Part, Row, Unit, areas_between,
        on_grid,
    };
    use crate::row_group::{RowContent, RowSource};
    use odist_core::{Id, ParagraphBreak};
    use proptest::prelude::*;

    const PAGE: f32 = 100.0;

    struct NoRows;

    impl RowSource for NoRows {
        fn rows_of(&self, _: Id, _: std::ops::Range<usize>) -> Vec<RowContent> {
            Vec::new()
        }

        fn count_placed(&self, _: usize) {}
    }

    fn row(page: u32, top: f32, height: f32, columns: u8) -> Row {
        Row {
            page,
            top,
            height,
            columns,
        }
    }

    fn at(cursor: Cursor) -> (u32, u8, f32) {
        (cursor.row.page, cursor.column, cursor.y)
    }

    #[test]
    fn text_fills_the_columns_of_a_page_then_the_next_page() {
        let frames = Frames::new(PAGE);
        let start = frames.page(0, 2);
        assert_eq!(at(frames.place(start.below(90.0), 10.0)), (0, 0, 90.0));
        assert_eq!(at(frames.place(start.below(95.0), 10.0)), (0, 1, 0.0));
        let second = frames.following(start);
        assert_eq!(at(frames.place(second.below(95.0), 10.0)), (1, 0, 0.0));
        let next = frames.page(1, 2);
        assert_eq!(at(frames.place(next, 150.0)), (1, 0, 0.0));
        assert_eq!(at(frames.fit(next.below(50.0), 150.0)), (1, 0, 50.0));
    }

    #[test]
    fn a_band_starts_below_the_one_before_it_and_skips_columns_that_are_too_short() {
        let frames = Frames::new(PAGE);
        let start = frames.below_row(row(0, 0.0, 80.0, 1), 5.0, 3);
        assert_eq!(start.row, row(0, 85.0, 15.0, 3));
        assert_eq!(at(frames.settled(start.below(15.0))), (0, 1, 0.0));
        assert_eq!(frames.place(start, 10.0), start);
        let tall = frames.place(start, 20.0);
        assert_eq!((tall.row, tall.column), (row(1, 0.0, PAGE, 3), 0));
    }

    #[test]
    fn a_band_moves_to_the_next_page_when_nothing_is_left_of_this_one() {
        let frames = Frames::new(PAGE);
        let next = frames.below_row(row(0, 0.0, 99.0, 1), 4.0, 2);
        assert_eq!(next, frames.page(1, 2));
    }

    #[test]
    fn a_flow_without_text_still_has_a_page() {
        assert_eq!(Flow::default().page_count(), 1);
    }

    #[derive(Clone, Debug)]
    struct Paragraph {
        lines: usize,
        line_height: f32,
        uneven: bool,
        after: f32,
        keeps: bool,
        columns: u8,
        break_before: Option<ParagraphBreak>,
        boxed: Boxed,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Boxed {
        No,
        Start,
        End,
    }

    const PLAIN: Paragraph = Paragraph {
        lines: 3,
        line_height: 10.0,
        uneven: false,
        after: 5.0,
        keeps: false,
        columns: 1,
        break_before: None,
        boxed: Boxed::No,
    };

    const ONE_LINE: Paragraph = Paragraph { lines: 1, ..PLAIN };

    fn unit(paragraph: &Paragraph) -> Unit {
        let edge = Edge {
            outside: 6.0,
            inside: on_grid(paragraph.line_height),
            kept_below: Some(8.0),
        };
        let height = paragraph.line_height;
        let lines = if paragraph.uneven {
            let tops: Vec<f32> = (0..paragraph.lines)
                .map(|line| (line * line) as f32 * 0.7 + line as f32 * height)
                .collect();
            let bottom = tops[paragraph.lines - 1] + height;
            Lines::of(tops.into_iter(), bottom)
        } else {
            Lines::even(paragraph.lines, height)
        };
        let leaf = Leaf {
            id: Id::NIL,
            before: on_grid(height / 3.0),
            after: on_grid(paragraph.after),
            lines,
            keeps_with_next: paragraph.keeps,
            is_caption: false,
            has_caption: false,
            marks: Vec::new(),
            fragments: Vec::new(),
        };
        let content = match paragraph.boxed {
            Boxed::No => Content::Text(leaf),
            Boxed::Start => Content::Start(edge),
            Boxed::End => Content::End(edge),
        };
        Unit::new(content, paragraph.columns, paragraph.break_before)
    }

    fn keys(count: usize) -> Vec<Key> {
        let key = Key {
            id: Id::NIL,
            part: Part::Text,
        };
        vec![key; count]
    }

    fn flow_of(paragraphs: &[Paragraph]) -> Flow {
        let mut flow = Flow::default();
        flow.splice(0..0, &keys(paragraphs.len()));
        for (index, paragraph) in paragraphs.iter().enumerate() {
            flow.describe(index, unit(paragraph));
        }
        flow.settle(PAGE, &NoRows);
        flow
    }

    fn change(flow: &mut Flow, index: usize, paragraph: &Paragraph) -> u64 {
        let before = flow.placed();
        flow.touch(index);
        flow.describe(index, unit(paragraph));
        flow.settle(PAGE, &NoRows);
        flow.placed() - before
    }

    fn places(flow: &Flow) -> Vec<(usize, usize, u32, u8, f32)> {
        let mut places = Vec::new();
        for (index, unit) in flow.units().iter().enumerate() {
            if let Some(leaf) = unit.text() {
                places.extend(leaf.fragments.iter().map(|fragment| {
                    let page = unit.page_of(fragment);
                    (
                        index,
                        fragment.first_line,
                        page,
                        fragment.column,
                        fragment.y,
                    )
                }));
            } else {
                let at = unit.at();
                places.push((index, 0, at.row.page, at.column, at.row.top + at.y));
            }
        }
        places
    }

    fn boxed(paragraphs: &[Paragraph]) -> Vec<Paragraph> {
        let edge = |boxed| Paragraph { boxed, ..PLAIN };
        let inside = paragraphs.iter().cloned();
        std::iter::once(edge(Boxed::Start))
            .chain(inside)
            .chain([edge(Boxed::End)])
            .collect()
    }

    #[test]
    fn a_box_begins_on_the_page_of_its_first_line() {
        let mut paragraphs = vec![PLAIN; 2];
        paragraphs[1].lines = 1;
        paragraphs.extend(boxed(&[ONE_LINE]));
        let flow = flow_of(&paragraphs);
        assert_eq!(places(&flow)[2], (2, 0, 0, 0, 62.65625));
        paragraphs[1].lines = 2;
        let flow = flow_of(&paragraphs);
        assert_eq!(places(&flow)[2], (2, 0, 1, 0, 0.0));
    }

    #[test]
    fn a_long_box_covers_the_rest_of_each_page() {
        let flow = flow_of(&boxed(&vec![PLAIN; 8]));
        let end = flow.units().len() - 1;
        let (start, end) = (flow.units()[0].at(), flow.units()[end].at());
        let areas = areas_between(start, end, &Frames::new(PAGE));
        assert!(areas.len() > 2);
        assert_eq!((areas[0].y, areas[0].height), (6.0, 94.0));
        assert_eq!((areas[1].page, areas[1].y, areas[1].height), (1, 0.0, PAGE));
        let last = areas[areas.len() - 1];
        assert_eq!(last.page, flow.page_count() - 1);
        assert!(last.height > 10.0 && last.height <= PAGE);
    }

    #[test]
    fn a_changed_first_line_places_the_start_of_its_box_again() {
        let mut paragraphs = vec![PLAIN; 2];
        paragraphs[1].lines = 1;
        paragraphs.extend(boxed(&[ONE_LINE]));
        let mut flow = flow_of(&paragraphs);
        paragraphs[3].line_height = 30.0;
        change(&mut flow, 3, &paragraphs[3]);
        assert_eq!(places(&flow), places(&flow_of(&paragraphs)));
        assert_eq!(places(&flow)[2].2, 1);
    }

    fn page_break() -> Paragraph {
        Paragraph {
            break_before: Some(ParagraphBreak::Page),
            ..PLAIN
        }
    }

    #[test]
    fn a_change_that_keeps_its_height_places_one_item() {
        let mut flow = flow_of(&vec![PLAIN; 1_000]);
        let same = Paragraph {
            uneven: true,
            lines: 1,
            line_height: 30.0,
            ..PLAIN
        };
        assert_eq!(change(&mut flow, 10, &PLAIN), 1);
        let count = change(&mut flow, 11, &same);
        assert!(count > 1);
    }

    #[test]
    fn placing_stops_where_an_item_lands_as_before() {
        let mut paragraphs = vec![PLAIN; 1_000];
        paragraphs[20] = page_break();
        for (lines, more_pages) in [(4, 0), (14, 1)] {
            paragraphs[5] = PLAIN;
            let mut flow = flow_of(&paragraphs);
            let pages = flow.page_count();
            paragraphs[5].lines = lines;
            assert!(change(&mut flow, 5, &paragraphs[5]) <= 15);
            assert_eq!(flow.page_count(), pages + more_pages);
            assert_eq!(places(&flow), places(&flow_of(&paragraphs)));
        }
    }

    #[test]
    fn no_line_of_a_paragraph_stands_alone_on_a_page() {
        let first_lines = |above: usize, lines: usize| {
            let line = |lines| Paragraph {
                lines,
                after: 0.0,
                line_height: 10.0,
                ..PLAIN
            };
            let flow = flow_of(&[line(above), line(lines)]);
            let places = places(&flow).into_iter().filter(|place| place.0 == 1);
            places.map(|place| (place.1, place.2)).collect::<Vec<_>>()
        };
        assert_eq!(first_lines(7, 5), [(0, 0), (2, 1)]);
        assert_eq!(first_lines(8, 5), [(0, 1)]);
        assert_eq!(first_lines(5, 5), [(0, 0), (3, 1)]);
        assert_eq!(first_lines(6, 4), [(0, 0), (2, 1)]);
        assert_eq!(first_lines(7, 3), [(0, 1)]);
        assert_eq!(first_lines(8, 2), [(0, 1)]);
        assert_eq!(first_lines(8, 1), [(0, 0)]);
    }

    #[test]
    fn a_heading_stays_with_the_box_below_it() {
        let heading = Paragraph {
            keeps: true,
            ..ONE_LINE
        };
        let above = Paragraph { lines: 5, ..PLAIN };
        let mut paragraphs = vec![above, heading];
        paragraphs.extend(boxed(&[PLAIN]));
        let pages: Vec<u32> = places(&flow_of(&paragraphs))
            .iter()
            .map(|at| at.2)
            .collect();
        assert_eq!(pages, [0, 1, 1, 1, 1]);
    }

    #[test]
    fn a_page_break_leaves_the_rest_of_the_page_empty() {
        let two = Paragraph {
            columns: 2,
            ..PLAIN
        };
        let flow = flow_of(&[two, page_break()]);
        let second = places(&flow)[1];
        assert_eq!((second.2, second.3), (1, 0));
    }

    #[test]
    fn columns_are_balanced_before_text_that_follows_them() {
        let narrow = Paragraph {
            columns: 2,
            lines: 1,
            after: 0.0,
            line_height: 9.0,
            ..PLAIN
        };
        let mut paragraphs = vec![narrow; 6];
        let first_column = |flow: &Flow| {
            let places = places(flow);
            places.iter().filter(|place| place.3 == 0).count()
        };
        assert_eq!(first_column(&flow_of(&paragraphs)), 6);
        paragraphs.push(PLAIN);
        let balanced = flow_of(&paragraphs);
        assert_eq!(first_column(&balanced), 4);
        let last = places(&balanced)[6];
        assert!(last.4 >= 36.0 && last.4 < 50.0);
    }

    #[test]
    fn a_chain_of_kept_paragraphs_longer_than_a_page_is_not_moved() {
        let kept = Paragraph {
            keeps: true,
            ..PLAIN
        };
        assert_eq!(
            places(&flow_of(&vec![kept; 100]))[..50],
            places(&flow_of(&vec![PLAIN; 100]))[..50]
        );
    }

    fn paragraphs() -> impl Strategy<Value = Paragraph> {
        let break_before = prop_oneof![
            12 => Just(None),
            1 => Just(Some(ParagraphBreak::Page)),
            1 => Just(Some(ParagraphBreak::Section)),
        ];
        let shape = (1usize..12, 5.0f32..16.0, any::<bool>(), 0.0f32..12.0);
        let columns = prop_oneof![5 => Just(1u8), 3 => Just(2u8), 1 => Just(3u8)];
        (
            shape,
            prop::bool::weighted(0.15),
            columns,
            break_before,
            prop_oneof![8 => Just(Boxed::No), 1 => Just(Boxed::Start), 1 => Just(Boxed::End)],
        )
            .prop_map(|(shape, keeps, columns, break_before, boxed)| {
                let (lines, line_height, uneven, after) = shape;
                Paragraph {
                    lines,
                    line_height,
                    uneven,
                    after,
                    keeps,
                    columns,
                    break_before,
                    boxed,
                }
            })
    }

    #[derive(Clone, Debug)]
    enum Edit {
        Change(prop::sample::Index, Paragraph),
        Replace(prop::sample::Index, usize, Vec<Paragraph>),
    }

    fn edits() -> impl Strategy<Value = Vec<Edit>> {
        let change = (any::<prop::sample::Index>(), paragraphs())
            .prop_map(|(index, paragraph)| Edit::Change(index, paragraph));
        let replace = (
            any::<prop::sample::Index>(),
            0usize..4,
            prop::collection::vec(paragraphs(), 0..4),
        )
            .prop_map(|(index, count, added)| Edit::Replace(index, count, added));
        prop::collection::vec(prop_oneof![2 => change, 1 => replace], 1..12)
    }

    proptest! {
        #[test]
        fn random_paragraphs_strand_no_lines(
            paragraphs in prop::collection::vec(paragraphs(), 1..60),
        ) {
            let flow = flow_of(&paragraphs);
            for leaf in flow.units().iter().filter_map(Unit::text) {
                let last = leaf.fragments.len() - 1;
                if last > 0 {
                    prop_assert!(leaf.lines_of(0).len() >= 2);
                    prop_assert!(leaf.lines_of(last).len() >= 2);
                }
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn placing_only_what_changed_gives_the_same_pages(
            mut known in prop::collection::vec(paragraphs(), 1..60),
            edits in edits(),
        ) {
            let mut flow = flow_of(&known);
            for edit in edits {
                match edit {
                    Edit::Change(index, paragraph) => {
                        let index = index.index(known.len());
                        change(&mut flow, index, &paragraph);
                        known[index] = paragraph;
                    }
                    Edit::Replace(index, count, added) => {
                        let start = index.index(known.len());
                        let end = (start + count).min(known.len());
                        if known.len() - (end - start) + added.len() == 0 {
                            continue;
                        }
                        flow.splice(start..end, &keys(added.len()));
                        for (offset, paragraph) in added.iter().enumerate() {
                            flow.describe(start + offset, unit(paragraph));
                        }
                        known.splice(start..end, added);
                        flow.settle(PAGE, &NoRows);
                    }
                }
                let fresh = flow_of(&known);
                prop_assert_eq!(places(&flow), places(&fresh));
                prop_assert_eq!(flow.page_count(), fresh.page_count());
            }
        }
    }
}
