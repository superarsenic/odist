use scribe_core::Id;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Count {
    pub(crate) paragraphs: usize,
    pub(crate) lines: usize,
}

impl std::ops::Add for Count {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            paragraphs: self.paragraphs + other.paragraphs,
            lines: self.lines + other.lines,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stack {
    children: Vec<Id>,
    heights: Vec<f32>,
    tops: Vec<f64>,
    settled: usize,
    counts: Vec<Count>,
    counts_above: Vec<Count>,
    counted: usize,
    is_beside: bool,
}

pub(crate) struct Replaced {
    pub(crate) removed: Vec<Id>,
    pub(crate) added: Range<usize>,
}

impl Default for Stack {
    fn default() -> Self {
        Self {
            children: Vec::new(),
            heights: Vec::new(),
            tops: vec![0.0],
            settled: 0,
            counts: Vec::new(),
            counts_above: vec![Count::default()],
            counted: 0,
            is_beside: false,
        }
    }
}

impl Stack {
    pub(crate) fn children(&self) -> &[Id] {
        &self.children
    }

    pub(crate) fn len(&self) -> usize {
        self.children.len()
    }

    pub(crate) fn top(&self, index: usize) -> f64 {
        self.tops[index]
    }

    pub(crate) fn height(&self) -> f64 {
        self.tops[self.children.len()]
    }

    pub(crate) fn index_of(&self, id: Id, likely: usize) -> Option<usize> {
        if self.children.get(likely) == Some(&id) {
            return Some(likely);
        }
        self.children.iter().position(|child| *child == id)
    }

    pub(crate) fn index_at(&self, y: f64) -> Option<usize> {
        let last = self.children.len().checked_sub(1)?;
        if self.is_beside {
            return Some(0);
        }
        let after = self.tops[..=last].partition_point(|&top| top <= y);
        Some(after.saturating_sub(1))
    }

    pub(crate) fn replace(&mut self, children: &[Id]) -> Replaced {
        let same_start = std::iter::zip(&self.children, children)
            .take_while(|(old, new)| old == new)
            .count();
        let same_end = std::iter::zip(
            self.children[same_start..].iter().rev(),
            children[same_start..].iter().rev(),
        )
        .take_while(|(old, new)| old == new)
        .count();
        let added = same_start..children.len() - same_end;
        let old = same_start..self.children.len() - same_end;
        self.heights
            .splice(old.clone(), std::iter::repeat_n(0.0, added.len()));
        let uncounted = std::iter::repeat_n(Count::default(), added.len());
        self.counts.splice(old.clone(), uncounted);
        let removed = self
            .children
            .splice(old, children[added.clone()].iter().copied())
            .collect();
        self.tops.resize(children.len() + 1, 0.0);
        self.settled = self.settled.min(same_start);
        self.counts_above
            .resize(children.len() + 1, Count::default());
        self.counted = self.counted.min(same_start);
        Replaced { removed, added }
    }

    pub(crate) fn sum_of(&self, range: Range<usize>) -> f32 {
        self.heights[range].iter().sum()
    }

    pub(crate) fn set_height(&mut self, index: usize, height: f32) -> bool {
        let is_new = self.heights[index] != height;
        if is_new {
            self.heights[index] = height;
            self.settled = self.settled.min(index);
        }
        is_new
    }

    pub(crate) fn set_count(&mut self, index: usize, count: Count) {
        if self.counts[index] != count {
            self.counts[index] = count;
            self.counted = self.counted.min(index);
        }
    }

    pub(crate) fn settle_counts(&mut self) {
        for index in self.counted..self.children.len() {
            self.counts_above[index + 1] = self.counts_above[index] + self.counts[index];
        }
        self.counted = self.children.len();
    }

    pub(crate) fn count_above(&self, index: usize) -> Count {
        self.counts_above[index]
    }

    pub(crate) fn count(&self) -> Count {
        self.counts_above[self.children.len()]
    }

    pub(crate) fn count_of_first(&self) -> Count {
        self.counts.first().copied().unwrap_or_default()
    }

    pub(crate) fn is_beside(&self) -> bool {
        self.is_beside
    }

    pub(crate) fn lay_beside(&mut self, is_beside: bool) {
        if self.is_beside != is_beside {
            self.is_beside = is_beside;
            self.settled = 0;
        }
    }

    pub(crate) fn settle(&mut self) {
        if self.is_beside {
            let highest = self.heights.iter().copied().fold(0.0, f32::max);
            self.tops.fill(0.0);
            if let Some(end) = self.tops.last_mut() {
                *end = f64::from(highest);
            }
            return;
        }
        for index in self.settled..self.children.len() {
            self.tops[index + 1] = self.tops[index] + f64::from(self.heights[index]);
        }
        self.settled = self.children.len();
    }
}

#[cfg(test)]
mod tests {
    use super::{Count, Stack};
    use scribe_core::Id;

    fn ids(count: usize) -> Vec<Id> {
        (0..count).map(|_| Id::generate()).collect()
    }

    fn filled(children: &[Id]) -> Stack {
        let mut stack = Stack::default();
        for index in stack.replace(children).added {
            stack.set_height(index, 10.0);
        }
        stack.settle();
        stack
    }

    #[test]
    fn only_what_differs_is_replaced() {
        let mut children = ids(5);
        let mut stack = filled(&children);
        assert_eq!(stack.height(), 50.0);
        let removed = children.remove(2);
        let new = Id::generate();
        children.insert(2, new);
        children.insert(3, Id::generate());
        let replaced = stack.replace(&children);
        assert_eq!(replaced.removed, [removed]);
        assert_eq!(replaced.added, 2..4);
        stack.set_height(2, 1.0);
        stack.set_height(3, 2.0);
        stack.settle();
        assert_eq!(stack.children(), children);
        assert_eq!((stack.top(3), stack.top(4)), (21.0, 23.0));
        assert_eq!(stack.height(), 43.0);
    }

    #[test]
    fn what_stands_above_a_child_is_counted() {
        let mut children = ids(4);
        let mut stack = Stack::default();
        let count = |paragraphs, lines| Count { paragraphs, lines };
        for index in stack.replace(&children).added {
            stack.set_count(index, count(1, 3));
        }
        stack.settle_counts();
        assert_eq!(
            (stack.count_above(2), stack.count()),
            (count(2, 6), count(4, 12))
        );
        children.remove(1);
        stack.replace(&children);
        stack.set_count(2, count(5, 1));
        stack.settle_counts();
        assert_eq!(
            (stack.count_above(2), stack.count()),
            (count(2, 6), count(7, 7))
        );
    }

    #[test]
    fn a_height_is_found_by_position() {
        let children = ids(3);
        let mut stack = filled(&children);
        assert_eq!(stack.index_at(-5.0), Some(0));
        assert_eq!(stack.index_at(9.9), Some(0));
        assert_eq!(stack.index_at(10.0), Some(1));
        assert_eq!(stack.index_at(500.0), Some(2));
        assert_eq!(stack.index_of(children[1], 2), Some(1));
        stack.replace(&[]);
        stack.settle();
        assert_eq!((stack.index_at(0.0), stack.height()), (None, 0.0));
    }
}
