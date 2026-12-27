//! An image and its position within a single message or draft.

use std::sync::Arc;

/// Which way to move in the order the pictures appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

/// A snapshot of the pictures with one of them selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection<T> {
    pictures: Arc<[T]>,
    index: usize,
}

impl<T> Selection<T> {
    /// Select a picture by its position, even when two files have the same path.
    pub fn at(pictures: Arc<[T]>, index: usize) -> Option<Self> {
        (index < pictures.len()).then_some(Self { pictures, index })
    }

    /// The file for all actions on this selection.
    pub fn current(&self) -> &T {
        &self.pictures[self.index]
    }

    pub(super) fn has_previous(&self) -> bool {
        self.index > 0
    }

    pub(super) fn has_next(&self) -> bool {
        self.index + 1 < self.pictures.len()
    }

    /// Move one place within the message or draft, stopping at its ends.
    pub fn neighbour(&self, direction: Direction) -> Option<Self> {
        let index = match direction {
            Direction::Previous => self.index.checked_sub(1)?,
            Direction::Next => self.index + 1,
        };
        Self::at(self.pictures.clone(), index)
    }
}
