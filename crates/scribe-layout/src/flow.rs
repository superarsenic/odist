use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use scribe_core::{Id, ParagraphBreak};

const BREAK_TOLERANCE: f32 = 0.5;
const ROUNDING_TOLERANCE: f32 = 0.1;
const EVEN_LINES_TOLERANCE: f32 = 1.0 / 256.0;
const SMALLEST_ROW: f32 = 2.0;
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
    const fn at_start_of(row: Row) -> Self {
        Self {
            row,
            column: 0,
            y: 0.0,
        }
    }

    fn below(self, distance: f32) -> Self {
        Self {
            y: self.y + distance,
            ..self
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

#[derive(Clone, Copy, Debug)]
struct Frames {
    page_height: f32,
    limited: Option<Row>,
}

impl Frames {
    fn new(page_height: f32) -> Self {
        Self {
            page_height,
            limited: None,
        }
    }

    fn page(&self, page: u32, columns: u8) -> Cursor {
        let row = Row {
            page,
            top: 0.0,
            height: self.page_height,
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

    fn following(&self, cursor: Cursor) -> Cursor {
        if cursor.column + 1 < cursor.row.columns {
            Cursor {
                column: cursor.column + 1,
                y: 0.0,
                ..cursor
            }
        } else {
            self.page(cursor.row.page + 1, cursor.row.columns)
        }
    }

    fn settled(&self, mut cursor: Cursor) -> Cursor {
        while cursor.y + ROUNDING_TOLERANCE >= cursor.row.height {
            let left_over = (cursor.y - cursor.row.height).max(0.0);
            cursor = self.following(cursor).below(left_over);
        }
        cursor
    }

    fn place(&self, cursor: Cursor, size: f32) -> Cursor {
        let mut cursor = self.settled(cursor);
        let is_full = |cursor: Cursor| cursor.row.height >= self.page_height;
        if cursor.y + size <= cursor.row.height + BREAK_TOLERANCE
            || (cursor.y <= BREAK_TOLERANCE && is_full(cursor))
        {
            return cursor;
        }
        loop {
            cursor = self.following(cursor);
            if size <= cursor.row.height + BREAK_TOLERANCE || is_full(cursor) {
                return cursor;
            }
        }
    }

    fn fit(&self, cursor: Cursor, size: f32) -> Cursor {
        if size > 0.0 && size <= self.page_height {
            self.place(cursor, size)
        } else {
            cursor
        }
    }

    fn below_row(&self, row: Row, gap: f32, columns: u8) -> Cursor {
        let top = row.top + row.height + gap;
        if self.page_height - top < SMALLEST_ROW {
            return self.page(row.page + 1, columns);
        }
        Cursor::at_start_of(Row {
            page: row.page,
            top,
            height: self.page_height - top,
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
            cursor = frames.place(cursor, self.lines.top(line + 1) - top);
            self.fragments.push(Fragment {
                first_line: line,
                pages_after_item: cursor.row.page - item_page,
                row_top: cursor.row.top,
                columns: cursor.row.columns,
                column: cursor.column,
                y: cursor.row.top + cursor.y,
            });
            line = self.lines.fitting(line, cursor);
            cursor = cursor.below(self.lines.top(line) - top);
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
            Content::Start(_) | Content::End(_) => None,
        }
    }

    pub(crate) fn at(&self) -> Cursor {
        self.at
    }

    fn starts_page(&self) -> bool {
        self.break_before.is_some_and(ParagraphBreak::starts_page)
    }

    fn depends_on_next(&self) -> bool {
        match &self.content {
            Content::Text(leaf) => leaf.keeps_with_next,
            Content::Start(edge) => edge.kept_below.is_some(),
            Content::End(_) => false,
        }
    }

    pub(crate) fn page_of(&self, fragment: &Fragment) -> u32 {
        self.entry.row.page + fragment.pages_after_item
    }

    fn last_page(&self) -> u32 {
        match self.text().and_then(|leaf| leaf.fragments.last()) {
            Some(last) => self.page_of(last),
            None => self.at.row.page,
        }
    }

    fn first_page(&self) -> u32 {
        self.at.row.page
    }

    fn place(&mut self, frames: &Frames, entry: Cursor, kept: f32) {
        self.entry = entry;
        (self.at, self.exit) = match &mut self.content {
            Content::Text(leaf) => {
                let exit = leaf.place(frames, frames.fit(entry, kept), entry.row.page);
                (leaf.start(entry), exit)
            }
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

fn kept_height<'a>(leaves: impl Iterator<Item = &'a Leaf>, page_height: f32) -> f32 {
    let mut leaves = leaves.peekable();
    let mut kept = 0.0;
    while let Some(leaf) = leaves.next() {
        let is_kept = leaf.keeps_with_next && leaves.peek().is_some();
        if is_kept && kept <= page_height {
            kept += leaf.height();
        } else if kept > 0.0 {
            return kept + leaf.before + leaf.lines.top(1);
        } else {
            return 0.0;
        }
    }
    0.0
}

#[derive(Debug, Default)]
pub(crate) struct Flow {
    keys: Vec<Key>,
    units: Vec<Unit>,
    last_found: Cell<usize>,
    touched: BTreeSet<usize>,
    placed: u64,
}

impl Flow {
    pub(crate) fn units(&self) -> &[Unit] {
        &self.units
    }

    pub(crate) fn placed(&self) -> u64 {
        self.placed
    }

    pub(crate) fn touched(&self) -> impl Iterator<Item = usize> + '_ {
        self.touched.iter().copied()
    }

    pub(crate) fn touch(&mut self, index: usize) {
        if index < self.units.len() {
            self.touched.insert(index);
        }
    }

    pub(crate) fn touch_everything(&mut self) {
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

    pub(crate) fn describe(&mut self, index: usize, unit: Unit) {
        let old = &mut self.units[index];
        *old = Unit {
            entry: old.entry,
            at: old.at,
            exit: old.exit,
            is_balanced: old.is_balanced,
            ends_balanced_band: old.ends_balanced_band,
            ..unit
        };
    }

    pub(crate) fn settle(&mut self, page_height: f32) {
        let frames = Frames::new(page_height);
        while let Some(first) = self.touched.first().copied() {
            self.settle_from(first, &frames);
        }
    }

    fn settle_from(&mut self, first: usize, frames: &Frames) {
        for index in self.start_for(first)..self.units.len() {
            let entry = self.entry_of(index, frames);
            let is_touched = self.touched.remove(&index);
            let known = &self.units[index];
            let lands_as_before = index > first
                && !is_touched
                && !known.is_balanced
                && entry.differs_only_by_page(known.entry);
            if lands_as_before {
                self.move_to_page(index, entry.row.page);
                return;
            }
            self.place(index, entry, frames);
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
        index == 0
            || self.units[index].starts_page()
            || self.units[index].columns != self.units[index - 1].columns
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

    fn entry_of(&mut self, index: usize, frames: &Frames) -> Cursor {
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
            self.below_band(index, frames)
        }
    }

    fn below_band(&mut self, end: usize, frames: &Frames) -> Cursor {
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
        };
        if !last.ends_balanced_band {
            self.balance(end, frames);
        }
        frames.below_row(self.units[end - 1].exit.row, gap, columns)
    }

    fn balance(&mut self, end: usize, frames: &Frames) {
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
            ) {
                enough = middle;
            } else {
                too_short = middle;
            }
        }
        let height = enough.max(1.0);
        self.fits_in(first..end, entry, Row { height, ..row }, frames);
        self.units[first].entry = entry;
        for unit in &mut self.units[first..end] {
            unit.is_balanced = true;
        }
        self.units[end - 1].ends_balanced_band = true;
    }

    fn fits_in(&mut self, band: Range<usize>, entry: Cursor, row: Row, frames: &Frames) -> bool {
        let frames = Frames {
            limited: Some(row),
            ..*frames
        };
        let mut cursor = Cursor {
            row: frames.within_limit(entry.row),
            ..entry
        };
        for index in band.clone() {
            self.place(index, cursor, &frames);
            cursor = self.units[index].exit;
        }
        self.units[band.end - 1].last_page() == row.page
    }

    fn place(&mut self, index: usize, entry: Cursor, frames: &Frames) {
        let kept = self.kept_with_next(index, frames.page_height);
        self.units[index].place(frames, entry, kept);
        self.placed += 1;
    }

    fn kept_with_next(&self, index: usize, page_height: f32) -> f32 {
        match &self.units[index].content {
            Content::Text(leaf) if leaf.keeps_with_next => {
                let is_joined = |next: &usize| {
                    self.units[*next].break_before.is_none() && !self.starts_band(*next)
                };
                let following = (index + 1..self.units.len()).take_while(is_joined);
                let chain = std::iter::once(index).chain(following);
                let leaves = chain.map_while(|unit| self.units[unit].text());
                kept_height(leaves, page_height)
            }
            Content::Start(edge) if edge.kept_below.is_some() => self.start_of_text_after(index),
            _ => 0.0,
        }
    }

    fn start_of_text_after(&self, start: usize) -> f32 {
        let mut height = 0.0;
        for unit in &self.units[start + 1..] {
            match &unit.content {
                Content::Start(edge) => height += edge.outside + edge.inside,
                Content::Text(leaf) => return height + leaf.before + leaf.lines.top(1),
                Content::End(_) => break,
            }
        }
        height
    }

    pub(crate) fn page_count(&self) -> u32 {
        self.units.last().map_or(1, |unit| unit.last_page() + 1)
    }

    pub(crate) fn units_on(&self, page: u32) -> Range<usize> {
        let first = self.units.partition_point(|unit| unit.last_page() < page);
        let count = self.units[first..].partition_point(|unit| unit.first_page() <= page);
        first..first + count
    }

    pub(crate) fn on_page(&self, page: u32) -> impl Iterator<Item = (usize, &Leaf, usize)> + '_ {
        self.units_on(page).flat_map(move |index| {
            let unit = &self.units[index];
            unit.text().into_iter().flat_map(move |leaf| {
                let fragments = leaf.fragments.iter().enumerate();
                fragments
                    .filter(move |(_, fragment)| unit.page_of(fragment) == page)
                    .map(move |(fragment, _)| (index, leaf, fragment))
            })
        })
    }

    pub(crate) fn areas_between(
        &self,
        start: usize,
        end: usize,
        page_height: f32,
    ) -> Vec<FlowArea> {
        let frames = Frames::new(page_height);
        let (mut from, to) = (self.units[start].at, self.units[end].at);
        let mut areas = Vec::new();
        loop {
            let is_last = (from.row.page, from.column) >= (to.row.page, to.column);
            let bottom = if is_last { to.y } else { from.row.height };
            areas.push(FlowArea {
                page: from.row.page,
                column: from.column,
                columns: from.row.columns,
                y: from.row.top + from.y,
                height: (bottom - from.y).max(0.0),
            });
            if is_last {
                return areas;
            }
            from = frames.following(from);
            if from.row.page == to.row.page {
                from.row = to.row;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FlowArea {
    pub(crate) page: u32,
    pub(crate) column: u8,
    pub(crate) columns: u8,
    pub(crate) y: f32,
    pub(crate) height: f32,
}

#[cfg(test)]
mod tests {
    use super::{Content, Cursor, Edge, Flow, Frames, Key, Leaf, Lines, Part, Row, Unit, on_grid};
    use proptest::prelude::*;
    use scribe_core::{Id, ParagraphBreak};

    const PAGE: f32 = 100.0;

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
        flow.settle(PAGE);
        flow
    }

    fn change(flow: &mut Flow, index: usize, paragraph: &Paragraph) -> u64 {
        let before = flow.placed();
        flow.touch(index);
        flow.describe(index, unit(paragraph));
        flow.settle(PAGE);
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
        paragraphs.extend(boxed(&[PLAIN]));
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
        let areas = flow.areas_between(0, end, PAGE);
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
        paragraphs.extend(boxed(&[PLAIN]));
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
        let count = change(&mut flow, 10, &same);
        assert!(count > 1);
    }

    #[test]
    fn placing_stops_where_an_item_lands_as_before() {
        let mut paragraphs = vec![PLAIN; 1_000];
        paragraphs[20] = page_break();
        let mut flow = flow_of(&paragraphs);
        paragraphs[5].lines = 4;
        assert_eq!(change(&mut flow, 5, &paragraphs[5]), 15);
        assert_eq!(places(&flow), places(&flow_of(&paragraphs)));
    }

    #[test]
    fn a_page_more_before_a_page_break_moves_the_rest_without_placing_it() {
        let mut paragraphs = vec![PLAIN; 1_000];
        paragraphs[20] = page_break();
        let mut flow = flow_of(&paragraphs);
        let pages = flow.page_count();
        paragraphs[5].lines = 14;
        assert_eq!(change(&mut flow, 5, &paragraphs[5]), 15);
        assert_eq!(flow.page_count(), pages + 1);
        assert_eq!(places(&flow), places(&flow_of(&paragraphs)));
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
    fn a_paragraph_kept_with_the_next_one_moves_to_its_page() {
        let line = Paragraph {
            lines: 1,
            after: 0.0,
            line_height: 9.0,
            ..PLAIN
        };
        let mut paragraphs = vec![line; 30];
        let first_on_second = |flow: &Flow| places(flow).iter().position(|place| place.2 == 1);
        let first = first_on_second(&flow_of(&paragraphs));
        let kept = first.map_or(0, |first| first - 1);
        paragraphs[kept].keeps = true;
        assert_eq!(first_on_second(&flow_of(&paragraphs)), Some(kept));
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
                        flow.settle(PAGE);
                    }
                }
                let fresh = flow_of(&known);
                prop_assert_eq!(places(&flow), places(&fresh));
                prop_assert_eq!(flow.page_count(), fresh.page_count());
            }
        }
    }
}
