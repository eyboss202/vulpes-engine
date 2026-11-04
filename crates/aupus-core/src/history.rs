//! Undo/redo history of snapshots.
//!
//! The UI edits the current value freely (e.g. while a slider is dragged)
//! and calls [`History::commit`] when an interaction ends; consecutive
//! changes during one interaction therefore become a single undo step.

/// Snapshot-based undo/redo.
#[derive(Debug, Clone)]
pub struct History<T: Clone + PartialEq> {
    committed: T,
    undo: Vec<T>,
    redo: Vec<T>,
    limit: usize,
}

impl<T: Clone + PartialEq> History<T> {
    /// Default number of undo steps kept.
    pub const DEFAULT_LIMIT: usize = 200;

    /// Starts a history at `initial`.
    pub fn new(initial: T) -> Self {
        History {
            committed: initial,
            undo: Vec::new(),
            redo: Vec::new(),
            limit: Self::DEFAULT_LIMIT,
        }
    }

    /// Records `current` as a new step if it differs from the last
    /// committed value. Returns whether a step was recorded.
    pub fn commit(&mut self, current: &T) -> bool {
        if *current == self.committed {
            return false;
        }
        let previous = std::mem::replace(&mut self.committed, current.clone());
        self.undo.push(previous);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
        true
    }

    /// Undoes the last step, writing the restored value into `current`.
    pub fn undo(&mut self, current: &mut T) -> bool {
        self.commit(current);
        match self.undo.pop() {
            Some(prev) => {
                let now = std::mem::replace(&mut self.committed, prev);
                self.redo.push(now);
                *current = self.committed.clone();
                true
            }
            None => false,
        }
    }

    /// Redoes the last undone step.
    pub fn redo(&mut self, current: &mut T) -> bool {
        if *current != self.committed {
            // A new edit invalidates the redo branch.
            self.commit(current);
            return false;
        }
        match self.redo.pop() {
            Some(next) => {
                let now = std::mem::replace(&mut self.committed, next);
                self.undo.push(now);
                *current = self.committed.clone();
                true
            }
            None => false,
        }
    }

    /// Whether there is something to undo (counting uncommitted edits).
    pub fn can_undo(&self, current: &T) -> bool {
        !self.undo.is_empty() || *current != self.committed
    }

    /// Whether there is something to redo.
    pub fn can_redo(&self, current: &T) -> bool {
        !self.redo.is_empty() && *current == self.committed
    }

    /// Forgets all steps and restarts at `value` (after reloading a file).
    pub fn reset(&mut self, value: T) {
        self.committed = value;
        self.undo.clear();
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_until_commit() {
        let mut v = 0;
        let mut h = History::new(v);
        // Two changes during one interaction (e.g. a slider drag).
        v += 1;
        v += 1;
        assert!(h.commit(&v));
        v = 3;
        assert!(h.commit(&v));
        assert!(h.undo(&mut v));
        assert_eq!(v, 2);
        assert!(h.undo(&mut v));
        assert_eq!(v, 0);
        assert!(!h.undo(&mut v));
        assert!(h.redo(&mut v));
        assert_eq!(v, 2);
        assert!(h.redo(&mut v));
        assert_eq!(v, 3);
        assert!(!h.redo(&mut v));
    }

    #[test]
    fn undo_includes_uncommitted_edit() {
        let mut v = 10;
        let mut h = History::new(v);
        v = 11; // not committed yet
        assert!(h.can_undo(&v));
        assert!(h.undo(&mut v));
        assert_eq!(v, 10);
        assert!(h.redo(&mut v));
        assert_eq!(v, 11);
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut v = 0;
        let mut h = History::new(v);
        v = 1;
        h.commit(&v);
        h.undo(&mut v);
        v = 5;
        assert!(!h.can_redo(&v));
        assert!(!h.redo(&mut v));
        assert_eq!(v, 5);
        h.undo(&mut v);
        assert_eq!(v, 0);
    }

    #[test]
    fn limit_is_enforced() {
        let mut v = 0;
        let mut h = History::new(v);
        h.limit = 3;
        for i in 1..=10 {
            v = i;
            h.commit(&v);
        }
        let mut steps = 0;
        while h.undo(&mut v) {
            steps += 1;
        }
        assert_eq!(steps, 3);
        assert_eq!(v, 7);
    }
}
