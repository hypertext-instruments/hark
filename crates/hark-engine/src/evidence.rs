//! Collects the entries that made a condition true.
//!
//! Entries are added as parts of the condition pass, and taken back when what they were
//! part of turns out to be false.

/// The entries that support what has been evaluated so far.
#[derive(Debug, Default)]
pub(crate) struct Evidence {
    entries: Vec<usize>,

    /// Above zero while evaluating something whose entries do not count.
    muted: usize,
}

/// A point to go back to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark(usize);

impl Evidence {
    pub(crate) fn add(&mut self, entry: usize) {
        if self.muted == 0 {
            self.entries.push(entry);
        }
    }

    pub(crate) fn mark(&self) -> Mark {
        Mark(self.entries.len())
    }

    pub(crate) fn undo(&mut self, mark: Mark) {
        self.entries.truncate(mark.0);
    }

    pub(crate) const fn mute(&mut self) {
        self.muted += 1;
    }

    pub(crate) const fn unmute(&mut self) {
        self.muted -= 1;
    }

    /// The entries in file order, each once.
    pub(crate) fn into_entries(mut self) -> Vec<usize> {
        self.entries.sort_unstable();
        self.entries.dedup();
        self.entries
    }
}
