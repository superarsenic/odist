use super::{Content, Cursor, Flow, Frames, Key, PageRoom, Unit, place_all, start_of_text_after};
use crate::footnotes::NOTES_GAP;
use crate::row_group::RowSource;
use scribe_core::{Id, IdMap};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::sync::Arc;

const LARGEST_SHARE_OF_NOTES: f32 = 0.7;
const LIMITS_PER_UNIT: f32 = 2.0;
const TOLERANCE: f32 = 0.1;
const ENDLESS_ROOM: f32 = 200_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LineMark {
    pub(crate) line: usize,
    pub(crate) note: Id,
}

#[derive(Debug)]
pub(crate) struct Note {
    pub(crate) keys: Vec<Key>,
    pub(crate) units: Vec<Unit>,
    page: Option<u32>,
    entry: Cursor,
}

impl Note {
    fn to_first_line(&self) -> f32 {
        start_of_text_after(&self.units)
    }

    fn move_by_pages(&mut self, former: u32, page: u32) {
        self.page = self.page.map(|on| (on + page).saturating_sub(former));
        self.entry.row.page = (self.entry.row.page + page).saturating_sub(former);
        for unit in &mut self.units {
            unit.move_by_pages(former, page);
        }
    }

    fn end_page(&self) -> u32 {
        let last = self.units.last();
        last.map_or(self.entry.row.page, |unit| unit.exit.row.page)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct PageNotes {
    listed: Vec<Id>,
    carried: Vec<Id>,
}

#[derive(Debug)]
pub(super) struct Feet {
    pub(super) notes: IdMap<Note>,
    pub(super) unmarked: Vec<Id>,
    numbers: IdMap<u32>,
    pub(super) frames: Frames,
    pages: Vec<PageNotes>,
    disturbed: BTreeSet<Id>,
    changed: BTreeSet<usize>,
    former_units: BTreeMap<usize, FormerUnit>,
}

impl Default for Feet {
    fn default() -> Self {
        Self {
            notes: IdMap::default(),
            unmarked: Vec::new(),
            numbers: IdMap::default(),
            frames: Frames::of_notes(0.0),
            pages: Vec::new(),
            disturbed: BTreeSet::new(),
            changed: BTreeSet::new(),
            former_units: BTreeMap::new(),
        }
    }
}

#[derive(Debug)]
struct FormerUnit {
    at: Cursor,
    exit: Cursor,
    column_starts: Vec<(usize, Cursor)>,
    is_balanced: bool,
}

impl FormerUnit {
    fn of(unit: &Unit) -> Self {
        Self {
            at: unit.at,
            exit: unit.exit,
            column_starts: unit.column_starts(),
            is_balanced: unit.is_balanced,
        }
    }
}

struct Attempt {
    limit: f32,
    next: usize,
    notes: Vec<Id>,
    has_text: bool,
}

struct Page {
    number: u32,
    first: usize,
    carried: Vec<Id>,
}

struct Need {
    whole: f32,
    least: f32,
}

impl Unit {
    fn column_starts(&self) -> Vec<(usize, Cursor)> {
        let Content::Text(leaf) = &self.content else {
            return Vec::new();
        };
        let starts = leaf.fragments.iter().map(|fragment| {
            let mut start = Cursor::NOWHERE;
            start.row.page = self.page_of(fragment);
            start.row.top = fragment.row_top;
            start.row.columns = fragment.columns;
            start.column = fragment.column;
            start.y = fragment.y;
            (fragment.first_line, start)
        });
        starts.collect()
    }

    fn is_on(&self, page: u32) -> bool {
        match &self.content {
            Content::Text(leaf) => {
                let mut fragments = leaf.fragments.iter();
                fragments.any(|fragment| self.page_of(fragment) == page)
            }
            Content::Rows(group) => match &group.split {
                Some(split) => {
                    let cells = split.rows.iter().flat_map(|row| row.cells());
                    cells
                        .flat_map(|cell| &cell.units)
                        .any(|unit| unit.is_on(page))
                }
                None => self.at.row.page == page,
            },
            Content::Start(_) | Content::End(_) => false,
        }
    }

    fn bottom_on(&self, page: u32) -> f32 {
        let Content::Text(leaf) = &self.content else {
            let is_end = matches!(self.content, Content::End(_));
            if !is_end && !self.is_on(page) {
                return 0.0;
            }
            if self.exit.row.page != page {
                return if is_end { 0.0 } else { f32::INFINITY };
            }
            let row = self.exit.row;
            return row.top
                + if self.exit.column > 0 {
                    row.height
                } else {
                    self.exit.y.min(row.height)
                };
        };
        let fragments = leaf.fragments.iter().enumerate();
        let bottoms = fragments
            .filter(|(_, fragment)| self.page_of(fragment) == page)
            .map(|(index, fragment)| {
                let lines = leaf.lines_of(index);
                fragment.y + leaf.lines.top(lines.end) - leaf.lines.top(lines.start)
            });
        bottoms.fold(0.0, f32::max)
    }
}

fn collect_marks(units: &[Unit], moved: u32, page: u32, marks: &mut Vec<Id>) {
    for unit in units {
        match &unit.content {
            Content::Text(leaf) => {
                let on_page = leaf.marks.iter().filter(|mark| {
                    let fragment = leaf.fragment_of(mark.line);
                    fragment
                        .is_some_and(|fragment| unit.page_of(fragment).wrapping_add(moved) == page)
                });
                marks.extend(on_page.map(|mark| mark.note));
            }
            Content::Rows(group) if !group.marks.is_empty() => {
                let Some(split) = &group.split else {
                    if unit.at.row.page.wrapping_add(moved) == page {
                        marks.extend(&group.marks);
                    }
                    continue;
                };
                let moved = moved.wrapping_add(unit.entry_page().wrapping_sub(group.placed_page));
                for cell in split.rows.iter().flat_map(|row| row.cells()) {
                    collect_marks(&cell.units, moved, page, marks);
                }
            }
            _ => {}
        }
    }
}

fn in_steps(limit: f32) -> i32 {
    (limit * LIMITS_PER_UNIT).floor() as i32
}

fn bottom_of(units: &[Unit], page: u32) -> f32 {
    let bottoms = units.iter().map(|unit| unit.bottom_on(page));
    bottoms.fold(0.0, f32::max)
}

impl Frames {
    fn limit(&mut self, page: u32, room: PageRoom) {
        let rooms = Arc::make_mut(&mut self.rooms);
        rooms.truncate(page as usize);
        rooms.push(room);
    }

    fn append(&mut self, later: &[PageRoom]) {
        Arc::make_mut(&mut self.rooms).extend_from_slice(later);
    }
}

impl Flow {
    pub(crate) fn set_note(&mut self, id: Id, keys: Vec<Key>, units: Vec<Unit>) {
        let note = Note {
            keys,
            units,
            page: None,
            entry: Cursor::NOWHERE,
        };
        self.feet.notes.insert(id, note);
    }

    pub(crate) fn keep_notes(&mut self, is_kept: impl Fn(Id) -> bool) {
        self.feet.notes.retain(|id, _| is_kept(*id));
    }

    pub(crate) fn number_notes(&mut self, numbers: IdMap<u32>) {
        self.feet.numbers = numbers;
    }

    pub(crate) fn set_unmarked_notes(&mut self, unmarked: Vec<Id>) {
        if self.feet.unmarked != unmarked {
            self.feet.unmarked = unmarked;
            self.touch(self.units.len().saturating_sub(1));
        }
    }

    pub(crate) fn note(&self, id: Id) -> Option<(&Note, &Frames)> {
        let note = self.feet.notes.get(&id)?;
        note.page.map(|_| (note, &self.feet.frames))
    }

    pub(crate) fn frames(&self) -> &Frames {
        &self.frames
    }

    pub(crate) fn notes_on(&self, pages: RangeInclusive<u32>) -> Vec<Id> {
        let mut notes: Vec<Id> = Vec::new();
        for page in pages {
            let listed = self.feet.pages.get(page as usize);
            for id in listed.map_or(&[][..], |page| &page.listed) {
                if !notes.contains(id) {
                    notes.push(*id);
                }
            }
        }
        notes
    }

    pub(crate) fn top_of_notes(&self, page: u32) -> Option<f32> {
        let room = self.feet.frames.rooms.get(page as usize)?;
        (room.shown > 0.0).then_some(room.top)
    }

    pub(super) fn pages_with_notes(&self) -> u32 {
        u32::try_from(self.feet.pages.len()).unwrap_or(u32::MAX)
    }

    pub(super) fn has_notes(&self) -> bool {
        !self.feet.notes.is_empty()
    }

    pub(super) fn forget_feet(&mut self, page_height: f32) {
        self.frames = Frames::new(page_height);
        self.feet.frames = Frames::of_notes(page_height);
        self.feet.pages.clear();
        self.unplaced = (0..self.units.len()).collect();
    }

    pub(super) fn has_feet(&self) -> bool {
        !self.feet.pages.is_empty()
    }

    pub(super) fn settle_with_notes(&mut self, source: &dyn RowSource) {
        while let Some(first) = self.unplaced.first().copied() {
            let start = self.start_for(first);
            let page = start
                .checked_sub(1)
                .map_or(0, |before| self.units[before].exit.row.page);
            let first = self.units[..start].partition_point(|unit| unit.last_page() < page);
            self.settle_pages(page, first, source);
        }
    }

    fn settle_pages(&mut self, mut page: u32, mut first: usize, source: &dyn RowSource) {
        let former = (
            self.feet.pages.clone(),
            self.frames.rooms.clone(),
            self.feet.frames.rooms.clone(),
        );
        self.feet.pages.truncate(page as usize);
        self.feet.disturbed.clear();
        self.feet.changed.clone_from(&self.unplaced);
        let changed = self.unplaced.first().copied();
        self.feet.former_units.clear();
        loop {
            let next = self.settle_page(page, first, source);
            self.unplaced = self.unplaced.split_off(&(next + 1));
            page += 1;
            let is_carried = self.carried_to(page).next().is_some();
            if next == self.units.len() && !is_carried {
                self.unplaced.clear();
                return;
            }
            if !is_carried
                && Some(next) > changed
                && self.goes_on_as_before(page, next, &former, source)
            {
                return;
            }
            first = next;
        }
    }

    fn carried_to(&self, page: u32) -> impl Iterator<Item = Id> + '_ {
        let before = page.checked_sub(1);
        let before = before.and_then(|before| self.feet.pages.get(before as usize));
        let carried = before.map_or(&[][..], |before| &before.carried);
        carried.iter().copied()
    }

    fn goes_on_as_before(
        &mut self,
        page: u32,
        next: usize,
        (pages, rooms, foot_rooms): &(Vec<PageNotes>, Arc<Vec<PageRoom>>, Arc<Vec<PageRoom>>),
        source: &dyn RowSource,
    ) -> bool {
        let Some(former_page) = self.former_page_of(page, next) else {
            return false;
        };
        let from = former_page as usize;
        let was_carried = from
            .checked_sub(1)
            .and_then(|before| pages.get(before))
            .is_some_and(|before| !before.carried.is_empty());
        let last = self.feet.former_units.keys().next_back().copied();
        let last = last.map_or(next, |last| last.max(next));
        let is_new = self.feet.changed.range(next..=last).next().is_some();
        let was_balanced = self
            .feet
            .former_units
            .range(next..)
            .any(|(_, unit)| unit.is_balanced);
        if was_carried || is_new || was_balanced || from > pages.len() {
            return false;
        }
        self.frames.append(&rooms[from..]);
        self.feet.frames.append(&foot_rooms[from..]);
        self.feet.pages.extend_from_slice(&pages[from..]);
        let later: BTreeSet<Id> = pages[from..]
            .iter()
            .flat_map(|page| page.listed.iter().copied())
            .collect();
        for id in &later {
            if let Some(note) = self.feet.notes.get_mut(id)
                && !self.feet.disturbed.contains(id)
            {
                note.move_by_pages(former_page, page);
            }
        }
        if former_page != page {
            for unit in &mut self.units[last + 1..] {
                unit.move_by_pages(former_page, page);
            }
        }
        for number in page..self.pages_with_notes() {
            let listed = &self.feet.pages[number as usize].listed;
            if listed.iter().any(|id| self.feet.disturbed.contains(id)) {
                self.write_notes(number, source);
            }
        }
        let frames = self.frames.clone();
        for index in next..=last {
            let entry = self.entry_of(index, &frames, source);
            self.place(index, entry, &frames, source);
        }
        let expected = self.feet.former_units.get(&last).map(|former| former.exit);
        let exit = self.units[last].exit;
        let is_as_before = expected.is_none_or(|mut expected| {
            expected.row.page = (expected.row.page + page).saturating_sub(former_page);
            expected == exit
        });
        if !is_as_before && last + 1 < self.units.len() {
            self.unplaced.insert(last + 1);
        }
        true
    }

    fn former_page_of(&self, page: u32, next: usize) -> Option<u32> {
        let unit = &self.units[next];
        let former = self.feet.former_units.get(&next)?;
        let looks_like = |one: Cursor, other: Cursor| {
            let shape = |at: Cursor| (at.row.top, at.row.columns, at.column, at.y);
            shape(one) == shape(other)
        };
        let starts = unit.column_starts();
        if starts.is_empty() {
            let is_same = unit.at.row.page == page && looks_like(unit.at, former.at);
            let was_at_the_top = former.at.row.top == 0.0 && former.at.column == 0;
            return (is_same && was_at_the_top && former.at.y <= TOLERANCE)
                .then_some(former.at.row.page);
        }
        let (line, start) = *starts.iter().find(|(_, start)| start.row.page == page)?;
        let index = former
            .column_starts
            .iter()
            .position(|(known, at)| *known == line && looks_like(*at, start))?;
        let former_page = former.column_starts[index].1.row.page;
        let before = index.checked_sub(1).map_or(former.at.row.page, |before| {
            former.column_starts[before].1.row.page
        });
        let was_first = before < former_page || (index == 0 && former.at.y <= TOLERANCE);
        was_first.then_some(former_page)
    }

    fn settle_page(&mut self, number: u32, first: usize, source: &dyn RowSource) -> usize {
        let page = Page {
            number,
            first,
            carried: self.carried_to(number).collect(),
        };
        let height = self.frames.page_height;
        let mut attempt = self.best_attempt(&page, source);
        let mut listed = [&page.carried[..], &attempt.notes].concat();
        let bottom = self.bottom_of_text(&page, &attempt);
        let mut top = self.fill_foot(&page, &listed, bottom, source);
        if top >= height && bottom > 0.0 && !page.carried.is_empty() {
            attempt = self.attempt(&page, 0.0, source);
            listed.clone_from(&page.carried);
            top = self.fill_foot(&page, &listed, 0.0, source);
        }
        let room = PageRoom {
            top,
            shown: height - top,
            ..self.feet.frames.room_of(number)
        };
        self.place_notes(&page, &listed, room, source);
        let is_carried = |id: &Id| {
            let note = self.feet.notes.get(id);
            note.is_some_and(|note| note.end_page() > number)
        };
        let carried = listed.iter().copied().filter(is_carried).collect();
        self.feet.pages.push(PageNotes { listed, carried });
        attempt.next
    }

    fn bottom_of_text(&self, page: &Page, attempt: &Attempt) -> f32 {
        let end = (attempt.next + 1).min(self.units.len());
        let units = self.units.get(page.first..end).unwrap_or_default();
        bottom_of(units, page.number).min(attempt.limit)
    }

    fn fill_foot(
        &mut self,
        page: &Page,
        listed: &[Id],
        bottom: f32,
        source: &dyn RowSource,
    ) -> f32 {
        let height = self.frames.page_height;
        let free = if bottom > 0.0 {
            (height - bottom - NOTES_GAP).max(0.0)
        } else {
            height
        };
        let room = PageRoom::of_height(free);
        self.place_notes(page, listed, room, source);
        let notes = listed.iter().filter_map(|id| self.feet.notes.get(id));
        let bottoms = notes.map(|note| bottom_of(&note.units, page.number));
        height - bottoms.fold(0.0, f32::max).min(free)
    }

    fn best_attempt(&mut self, page: &Page, source: &dyn RowSource) -> Attempt {
        let height = self.frames.page_height;
        let floor = height * (1.0 - LARGEST_SHARE_OF_NOTES);
        let largest = height - self.needed(page, &[], source).least;
        if largest < floor {
            return self.attempt(page, floor, source);
        }
        let whole_page = self.attempt(page, largest, source);
        if whole_page.notes.is_empty() {
            return whole_page;
        }
        let Some(best) = self.largest_with_notes(page, whole_page, floor, source) else {
            let attempt = self.attempt(page, floor, source);
            return if attempt.has_text || !page.carried.is_empty() {
                attempt
            } else {
                self.attempt(page, height, source)
            };
        };
        let whole = height - self.needed(page, &best.notes, source).whole;
        if whole < best.limit && whole >= floor {
            let with_whole_notes = self.attempt(page, in_limits(in_steps(whole)), source);
            if with_whole_notes.has_text && with_whole_notes.notes == best.notes {
                return with_whole_notes;
            }
        }
        self.attempt(page, best.limit, source)
    }

    fn largest_with_notes(
        &mut self,
        page: &Page,
        mut tried: Attempt,
        floor: f32,
        source: &dyn RowSource,
    ) -> Option<Attempt> {
        let height = self.frames.page_height;
        let mut is_largest = true;
        let least = loop {
            let least = self.needed(page, &tried.notes, source).least;
            if tried.limit + least <= height + TOLERANCE {
                break least;
            }
            is_largest = false;
            if tried.limit <= floor {
                return None;
            }
            let limit = (height - least).min(tried.limit - 1.0).max(floor);
            tried = self.attempt(page, limit, source);
        };
        if is_largest {
            return Some(tried).filter(|tried| tried.has_text);
        }
        let mut enough = in_steps(tried.limit);
        let mut too_much = in_steps(height - least) + 1;
        let mut is_first = true;
        while too_much - enough > 1 {
            let middle = if is_first {
                too_much - 1
            } else {
                i32::midpoint(enough, too_much)
            };
            is_first = false;
            let attempt = self.attempt(page, in_limits(middle), source);
            let least = self.needed(page, &attempt.notes, source).least;
            if attempt.limit + least <= height + TOLERANCE {
                enough = middle;
            } else {
                too_much = middle;
            }
        }
        let largest = self.attempt(page, in_limits(enough), source);
        Some(largest).filter(|largest| largest.has_text)
    }

    fn attempt(&mut self, page: &Page, limit: f32, source: &dyn RowSource) -> Attempt {
        let room = PageRoom::of_height(limit);
        self.frames.limit(page.number, room);
        let frames = self.frames.clone();
        let count = self.units.len();
        let mut next = count;
        for index in page.first..count {
            let entry = self.entry_of(index, &frames, source);
            if !self.feet.changed.contains(&index) {
                let unit = &self.units[index];
                let former = self.feet.former_units.entry(index);
                former.or_insert_with(|| FormerUnit::of(unit));
            }
            self.place(index, entry, &frames, source);
            if self.units[index].last_page() > page.number {
                next = index;
                break;
            }
        }
        let end = (next + 1).min(count);
        let units = self.units.get(page.first..end).unwrap_or_default();
        let mut marks = Vec::new();
        collect_marks(units, 0, page.number, &mut marks);
        marks.sort_by_key(|note| self.feet.numbers.get(note).copied());
        if next == count && page.first < count {
            marks.extend(&self.feet.unmarked);
        }
        let mut notes: Vec<Id> = Vec::with_capacity(marks.len());
        for id in marks {
            let is_new = !notes.contains(&id) && !self.was_listed_before(id, page.number);
            if is_new && self.feet.notes.contains_key(&id) {
                notes.push(id);
            }
        }
        Attempt {
            limit,
            next,
            notes,
            has_text: units.iter().any(|unit| unit.is_on(page.number)),
        }
    }

    fn was_listed_before(&self, note: Id, page: u32) -> bool {
        let known = self.feet.notes.get(&note).and_then(|note| note.page);
        let known = known.filter(|known| *known < page);
        let listed = known.and_then(|known| self.feet.pages.get(known as usize));
        listed.is_some_and(|page| page.listed.contains(&note))
    }

    fn needed(&mut self, page: &Page, new: &[Id], source: &dyn RowSource) -> Need {
        let listed = [&page.carried[..], new].concat();
        if listed.is_empty() {
            return Need {
                whole: 0.0,
                least: 0.0,
            };
        }
        let room = PageRoom::of_height(ENDLESS_ROOM);
        let whole = self.place_notes(page, &listed, room, source).y;
        let last = new.last().and_then(|id| self.feet.notes.get(id));
        let least = last.map_or(whole, |note| {
            (note.entry.y + note.to_first_line()).min(whole)
        });
        Need {
            whole: whole + NOTES_GAP,
            least: least + NOTES_GAP,
        }
    }

    fn place_notes(
        &mut self,
        page: &Page,
        listed: &[Id],
        room: PageRoom,
        source: &dyn RowSource,
    ) -> Cursor {
        self.feet.frames.limit(page.number, room);
        self.feet.disturbed.extend(listed.iter().copied());
        self.place_listed(page.number, listed, page.carried.len(), source)
    }

    fn write_notes(&mut self, page: u32, source: &dyn RowSource) {
        let listed = self.feet.pages[page as usize].listed.clone();
        let carried = self.carried_to(page).count();
        self.place_listed(page, &listed, carried, source);
    }

    fn place_listed(
        &mut self,
        page: u32,
        listed: &[Id],
        carried: usize,
        source: &dyn RowSource,
    ) -> Cursor {
        let frames = self.feet.frames.clone();
        let mut cursor = frames.page(page, 1);
        for (index, id) in listed.iter().enumerate() {
            let Some(note) = self.feet.notes.get_mut(id) else {
                continue;
            };
            if index >= carried {
                note.page = Some(page);
            }
            if index >= carried || note.entry.row.page >= page {
                note.entry = cursor;
            }
            cursor = place_all(&mut note.units, &frames, note.entry, source);
        }
        cursor
    }
}

fn in_limits(steps: i32) -> f32 {
    steps as f32 / LIMITS_PER_UNIT
}
