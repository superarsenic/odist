use crate::ProjectPath;
use std::mem;

pub const LARGEST_PANE_COUNT: usize = 8;
pub const SMALLEST_SHARE: f64 = 0.12;

const EVEN_SHARE: f64 = 0.5;
const RESIZE_STEP: f64 = 0.05;
const TOUCHING: f64 = 1e-6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PaneId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitDirection {
    Right,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resize {
    Wider,
    Narrower,
    Taller,
    Shorter,
}

impl Resize {
    const fn along(self) -> SplitDirection {
        match self {
            Self::Wider | Self::Narrower => SplitDirection::Right,
            Self::Taller | Self::Shorter => SplitDirection::Down,
        }
    }

    const fn step(self) -> f64 {
        match self {
            Self::Wider | Self::Taller => RESIZE_STEP,
            Self::Narrower | Self::Shorter => -RESIZE_STEP,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane<'a> {
    pub id: PaneId,
    pub chapter: Option<&'a ProjectPath>,
    pub area: Area,
    pub is_active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Divider {
    pub area: Area,
    pub direction: SplitDirection,
    pub share: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node {
    Leaf(Leaf),
    Branch(Box<Branch>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leaf {
    pub(crate) id: PaneId,
    pub(crate) chapter: Option<ProjectPath>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Branch {
    pub(crate) direction: SplitDirection,
    pub(crate) share: f64,
    pub(crate) first: Node,
    pub(crate) second: Node,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Panes {
    pub(crate) root: Node,
    pub(crate) active: PaneId,
    next_id: u32,
}

impl Default for Panes {
    fn default() -> Self {
        Self::plain(None)
    }
}

impl Area {
    pub const WHOLE: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    fn extent(&self, along: SplitDirection) -> (f64, f64) {
        match along {
            SplitDirection::Right => (self.x, self.width),
            SplitDirection::Down => (self.y, self.height),
        }
    }

    fn contains(&self, inner: &Self) -> bool {
        [SplitDirection::Right, SplitDirection::Down]
            .into_iter()
            .all(|along| {
                let (start, length) = self.extent(along);
                let (inner_start, inner_length) = inner.extent(along);
                inner_start >= start - TOUCHING
                    && inner_start + inner_length <= start + length + TOUCHING
            })
    }

    fn divided(self, direction: SplitDirection, share: f64) -> [Self; 2] {
        match direction {
            SplitDirection::Right => {
                let width = self.width * share;
                let second = Self {
                    x: self.x + width,
                    width: self.width - width,
                    ..self
                };
                [Self { width, ..self }, second]
            }
            SplitDirection::Down => {
                let height = self.height * share;
                let second = Self {
                    y: self.y + height,
                    height: self.height - height,
                    ..self
                };
                [Self { height, ..self }, second]
            }
        }
    }

    fn right(&self) -> f64 {
        self.x + self.width
    }

    fn bottom(&self) -> f64 {
        self.y + self.height
    }

    fn gap_to(&self, other: &Self, direction: Direction) -> f64 {
        match direction {
            Direction::Left => self.x - other.right(),
            Direction::Right => other.x - self.right(),
            Direction::Up => self.y - other.bottom(),
            Direction::Down => other.y - self.bottom(),
        }
    }

    fn shared_with(&self, other: &Self, direction: Direction) -> f64 {
        match direction {
            Direction::Left | Direction::Right => {
                self.bottom().min(other.bottom()) - self.y.max(other.y)
            }
            Direction::Up | Direction::Down => {
                self.right().min(other.right()) - self.x.max(other.x)
            }
        }
    }
}

impl Node {
    fn first_leaf(&self) -> &Leaf {
        match self {
            Self::Leaf(leaf) => leaf,
            Self::Branch(branch) => branch.first.first_leaf(),
        }
    }

    fn leaves(&self) -> Vec<&Leaf> {
        match self {
            Self::Leaf(leaf) => vec![leaf],
            Self::Branch(branch) => {
                let mut leaves = branch.first.leaves();
                leaves.extend(branch.second.leaves());
                leaves
            }
        }
    }

    fn leaves_mut(&mut self) -> Vec<&mut Leaf> {
        match self {
            Self::Leaf(leaf) => vec![leaf],
            Self::Branch(branch) => {
                let mut leaves = branch.first.leaves_mut();
                leaves.extend(branch.second.leaves_mut());
                leaves
            }
        }
    }

    fn areas(&self, area: Area, leaves: &mut Vec<Area>, branches: &mut Vec<Divider>) {
        let Self::Branch(branch) = self else {
            leaves.push(area);
            return;
        };
        branches.push(Divider {
            area,
            direction: branch.direction,
            share: branch.share,
        });
        let [first, second] = area.divided(branch.direction, branch.share);
        branch.first.areas(first, leaves, branches);
        branch.second.areas(second, leaves, branches);
    }

    fn branches_mut(&mut self) -> Vec<&mut f64> {
        match self {
            Self::Leaf(_) => Vec::new(),
            Self::Branch(branch) => {
                let Branch {
                    share,
                    first,
                    second,
                    ..
                } = branch.as_mut();
                let mut shares = vec![share];
                shares.extend(first.branches_mut());
                shares.extend(second.branches_mut());
                shares
            }
        }
    }

    fn split(&mut self, at: PaneId, direction: SplitDirection, added: PaneId) -> bool {
        match self {
            Self::Leaf(leaf) if leaf.id == at => {
                let second = Self::Leaf(Leaf {
                    id: added,
                    chapter: leaf.chapter.clone(),
                });
                let first = Self::Leaf(leaf.clone());
                *self = Self::Branch(Box::new(Branch {
                    direction,
                    share: EVEN_SHARE,
                    first,
                    second,
                }));
                true
            }
            Self::Leaf(_) => false,
            Self::Branch(branch) => {
                branch.first.split(at, direction, added)
                    || branch.second.split(at, direction, added)
            }
        }
    }

    fn remove(&mut self, id: PaneId) -> Option<PaneId> {
        let Self::Branch(branch) = self else {
            return None;
        };
        let is_removed = |node: &Self| matches!(node, Self::Leaf(leaf) if leaf.id == id);
        let kept = if is_removed(&branch.first) {
            &mut branch.second
        } else if is_removed(&branch.second) {
            &mut branch.first
        } else {
            return branch.first.remove(id).or_else(|| branch.second.remove(id));
        };
        let heir = kept.first_leaf().id;
        let placeholder = Self::Leaf(Leaf { id, chapter: None });
        *self = mem::replace(kept, placeholder);
        Some(heir)
    }

    fn span(&self, along: SplitDirection) -> u32 {
        match self {
            Self::Leaf(_) => 1,
            Self::Branch(branch) => {
                let spans = [branch.first.span(along), branch.second.span(along)];
                if branch.direction == along {
                    spans.iter().sum()
                } else {
                    spans.into_iter().max().unwrap_or(1)
                }
            }
        }
    }

    fn balance(&mut self) {
        if let Self::Branch(branch) = self {
            let first = f64::from(branch.first.span(branch.direction));
            let second = f64::from(branch.second.span(branch.direction));
            branch.share = first / (first + second);
            branch.first.balance();
            branch.second.balance();
        }
    }
}

impl Panes {
    pub fn plain(chapter: Option<ProjectPath>) -> Self {
        let id = PaneId::default();
        Self::with_root(Node::Leaf(Leaf { id, chapter }), None)
    }

    pub(crate) fn with_root(mut root: Node, active: Option<usize>) -> Self {
        let mut next_id = 0;
        let mut active_id = PaneId(0);
        for (index, leaf) in root.leaves_mut().into_iter().enumerate() {
            leaf.id = PaneId(next_id);
            if active == Some(index) {
                active_id = leaf.id;
            }
            next_id += 1;
        }
        Self {
            root,
            active: active_id,
            next_id,
        }
    }

    pub fn count(&self) -> usize {
        self.root.leaves().len()
    }

    pub fn is_divided(&self) -> bool {
        self.count() > 1
    }

    pub fn all(&self) -> Vec<Pane<'_>> {
        let (areas, _) = self.arranged();
        std::iter::zip(self.root.leaves(), areas)
            .map(|(leaf, area)| Pane {
                id: leaf.id,
                chapter: leaf.chapter.as_ref(),
                area,
                is_active: leaf.id == self.active,
            })
            .collect()
    }

    pub fn dividers(&self) -> Vec<Divider> {
        self.arranged().1
    }

    fn arranged(&self) -> (Vec<Area>, Vec<Divider>) {
        let (mut leaves, mut branches) = (Vec::new(), Vec::new());
        self.root.areas(Area::WHOLE, &mut leaves, &mut branches);
        (leaves, branches)
    }

    pub fn active(&self) -> PaneId {
        self.active
    }

    pub fn chapter_of(&self, pane: PaneId) -> Option<&ProjectPath> {
        let leaves = self.root.leaves().into_iter();
        leaves
            .filter(|leaf| leaf.id == pane)
            .find_map(|leaf| leaf.chapter.as_ref())
    }

    pub fn active_chapter(&self) -> Option<&ProjectPath> {
        self.chapter_of(self.active)
    }

    pub fn activate(&mut self, pane: PaneId) -> bool {
        let is_known = self.root.leaves().iter().any(|leaf| leaf.id == pane);
        let is_change = is_known && pane != self.active;
        if is_change {
            self.active = pane;
        }
        is_change
    }

    pub fn show(&mut self, chapter: ProjectPath) {
        let active = self.active;
        let leaves = self.root.leaves_mut().into_iter();
        for leaf in leaves.filter(|leaf| leaf.id == active) {
            leaf.chapter = Some(chapter.clone());
        }
    }

    pub fn can_split(&self) -> bool {
        self.count() < LARGEST_PANE_COUNT && self.active_chapter().is_some()
    }

    pub fn split(&mut self, direction: SplitDirection) -> bool {
        if !self.can_split() {
            return false;
        }
        let added = PaneId(self.next_id);
        let is_split = self.root.split(self.active, direction, added);
        if is_split {
            self.next_id += 1;
            self.active = added;
        }
        is_split
    }

    pub fn close(&mut self, pane: PaneId) -> bool {
        let heir = self.root.remove(pane);
        if let Some(heir) = heir.filter(|_| pane == self.active) {
            self.active = heir;
        }
        heir.is_some()
    }

    pub fn close_others(&mut self) -> bool {
        let is_change = self.is_divided();
        let mut leaves = self.root.leaves().into_iter();
        if let Some(active) = leaves.find(|leaf| leaf.id == self.active) {
            self.root = Node::Leaf(active.clone());
        }
        is_change
    }

    pub fn close_chapter(&mut self, closed: &ProjectPath, next: Option<ProjectPath>) {
        if self.active_chapter() == Some(closed)
            && let Some(next) = next.filter(|next| next != closed)
        {
            self.show(next);
        }
        while let Some(pane) = self.pane_with(closed) {
            if !self.close(pane) {
                *self = Self::plain(None);
            }
        }
    }

    fn pane_with(&self, chapter: &ProjectPath) -> Option<PaneId> {
        let mut leaves = self.root.leaves().into_iter();
        let found = leaves.find(|leaf| leaf.chapter.as_ref() == Some(chapter));
        found.map(|leaf| leaf.id)
    }

    pub fn rename(&mut self, from: &ProjectPath, to: &ProjectPath) {
        for leaf in self.root.leaves_mut() {
            if let Some(chapter) = &mut leaf.chapter {
                *chapter = chapter.after_renaming(from, to);
            }
        }
    }

    pub fn beside(&self, direction: Direction) -> Option<PaneId> {
        let panes = self.all();
        let from = panes.iter().find(|pane| pane.is_active)?.area;
        let mut best: Option<(PaneId, f64, f64)> = None;
        for pane in panes.iter().filter(|pane| !pane.is_active) {
            let gap = from.gap_to(&pane.area, direction);
            let shared = from.shared_with(&pane.area, direction);
            if gap < -TOUCHING || shared <= TOUCHING {
                continue;
            }
            let is_better = best.is_none_or(|(_, best_gap, best_shared)| {
                let is_as_near = (gap - best_gap).abs() <= TOUCHING;
                gap < best_gap - TOUCHING || (is_as_near && shared > best_shared + TOUCHING)
            });
            if is_better {
                best = Some((pane.id, gap, shared));
            }
        }
        best.map(|(id, ..)| id)
    }

    pub fn focus(&mut self, direction: Direction) -> bool {
        self.beside(direction)
            .is_some_and(|pane| self.activate(pane))
    }

    pub fn focus_next(&mut self) -> bool {
        self.focus_after(1)
    }

    pub fn focus_previous(&mut self) -> bool {
        self.focus_after(self.count() - 1)
    }

    fn focus_after(&mut self, steps: usize) -> bool {
        let leaves = self.root.leaves();
        let place = leaves.iter().position(|leaf| leaf.id == self.active);
        let next = place.and_then(|place| leaves.get((place + steps) % leaves.len()));
        let next = next.map(|leaf| leaf.id);
        next.is_some_and(|pane| self.activate(pane))
    }

    pub fn equalize(&mut self) {
        self.root.balance();
    }

    pub fn can_resize(&self, resize: Resize) -> bool {
        self.divider_beside_active(resize.along()).is_some()
    }

    pub fn resize(&mut self, resize: Resize) -> bool {
        let Some((divider, position)) = self.divider_beside_active(resize.along()) else {
            return false;
        };
        let active = self.all().into_iter().find(|pane| pane.is_active);
        let is_before = active.is_some_and(|pane| match resize.along() {
            SplitDirection::Right => pane.area.x < position - TOUCHING,
            SplitDirection::Down => pane.area.y < position - TOUCHING,
        });
        let step = if is_before {
            resize.step()
        } else {
            -resize.step()
        };
        self.move_divider(divider, position + step)
    }

    fn divider_beside_active(&self, along: SplitDirection) -> Option<(usize, f64)> {
        let panes = self.all();
        let active = panes.iter().find(|pane| pane.is_active)?.area;
        let dividers = self.dividers().into_iter().enumerate();
        let mut around = dividers
            .filter(|(_, divider)| divider.direction == along && divider.area.contains(&active));
        around.next_back().map(|(index, divider)| {
            let (start, length) = divider.area.extent(along);
            (index, start + length * divider.share)
        })
    }

    pub fn move_divider(&mut self, divider: usize, position: f64) -> bool {
        let Some(place) = self.dividers().get(divider).copied() else {
            return false;
        };
        let (start, length) = place.area.extent(place.direction);
        let share = (position - start) / length;
        if !share.is_finite() {
            return false;
        }
        let share = share.clamp(SMALLEST_SHARE, 1.0 - SMALLEST_SHARE);
        for moved in self.root.branches_mut().into_iter().skip(divider).take(1) {
            *moved = share;
        }
        share != place.share
    }
}
