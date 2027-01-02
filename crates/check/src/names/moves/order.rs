//! Keep which owner was initialized before which, on any path, for the order of clean-up.

/// Rows of one followed binding, each with one bit for every other binding.
#[derive(Clone, Copy)]
enum Row {
    /// On some path it was initialized before the other one.
    Before,
    /// On some path it was initialized behind the other one.
    After,
    /// Some path has the other one and lacks it.
    Lacks,
    /// Some path has it and lacks the other one.
    LackedBy,
}

const ROWS: usize = 4;

/// Where the facts lie in the words of a flow state: who has a value on some path, who has
/// none on some path, and four rows for each followed binding. A pair of two bindings that
/// are not followed always has the order of the source, so it needs no bit.
#[derive(Default)]
pub(super) struct Layout {
    followed: Vec<Option<usize>>,
    bindings: Vec<usize>,
    words: usize,
}

impl Layout {
    pub(super) fn new(followed: impl Iterator<Item = bool>) -> Self {
        let mut layout = Self::default();
        for (binding, follows) in followed.enumerate() {
            layout
                .followed
                .push(follows.then_some(layout.bindings.len()));
            if follows {
                layout.bindings.push(binding);
            }
        }
        layout.words = layout.followed.len().div_ceil(64);
        layout
    }

    /// The facts of a body in which no binding has a value yet.
    pub(super) fn empty(&self) -> Vec<u64> {
        let mut facts = vec![0; self.words * (2 + ROWS * self.bindings.len())];
        for binding in 0..self.followed.len() {
            super::set(&mut facts[self.words..2 * self.words], binding, true);
        }
        facts
    }

    pub(super) fn follows(&self, binding: usize) -> bool {
        self.followed[binding].is_some()
    }

    fn start(&self, slot: usize, row: Row) -> usize {
        self.words * (2 + ROWS * slot + row as usize)
    }

    fn get(&self, facts: &[u64], slot: usize, row: Row, other: usize) -> bool {
        super::contains(&facts[self.start(slot, row)..], other)
    }

    fn put(&self, facts: &mut [u64], slot: usize, row: Row, other: usize, on: bool) {
        super::set(&mut facts[self.start(slot, row)..], other, on);
    }

    /// Each path on which the binding has no value initializes it, behind all that it has.
    pub(super) fn appear(&self, facts: &mut [u64], binding: usize) {
        for (slot, &other) in self.bindings.iter().enumerate() {
            if other == binding {
                continue;
            }
            if self.get(facts, slot, Row::LackedBy, binding) {
                self.put(facts, slot, Row::Before, binding, true);
                self.put(facts, slot, Row::LackedBy, binding, false);
            }
            let lacks = super::contains(&facts[self.words..], other);
            self.put(facts, slot, Row::Lacks, binding, lacks);
        }
        if let Some(slot) = self.followed[binding] {
            let lacks = self.start(slot, Row::Lacks);
            let after = self.start(slot, Row::After);
            for word in 0..self.words {
                facts[after + word] |= facts[lacks + word];
                facts[lacks + word] = 0;
                facts[self.start(slot, Row::LackedBy) + word] = facts[self.words + word];
            }
            self.put(facts, slot, Row::LackedBy, binding, false);
        }
        super::set(&mut facts[..self.words], binding, true);
        super::set(&mut facts[self.words..], binding, false);
    }

    /// No path has a value for the binding any more, so its place in the order is gone.
    pub(super) fn vanish(&self, facts: &mut [u64], binding: usize) {
        for (slot, &other) in self.bindings.iter().enumerate() {
            if other == binding {
                continue;
            }
            for row in [Row::Before, Row::After, Row::Lacks] {
                self.put(facts, slot, row, binding, false);
            }
            let present = super::contains(&facts[..self.words], other);
            self.put(facts, slot, Row::LackedBy, binding, present);
        }
        if let Some(slot) = self.followed[binding] {
            for row in [Row::Before, Row::After, Row::LackedBy] {
                let start = self.start(slot, row);
                facts[start..start + self.words].fill(0);
            }
            let start = self.start(slot, Row::Lacks);
            facts.copy_within(..self.words, start);
            self.put(facts, slot, Row::Lacks, binding, false);
        }
        super::set(&mut facts[..self.words], binding, false);
        super::set(&mut facts[self.words..], binding, true);
    }

    /// Whether some path initialized `first` before `second`. Without a followed one of the
    /// two this is the order of their first assignments in the source, which the caller has.
    pub(super) fn before(&self, facts: &[u64], first: usize, second: usize, source: bool) -> bool {
        if let Some(slot) = self.followed[first] {
            self.get(facts, slot, Row::Before, second)
        } else if let Some(slot) = self.followed[second] {
            self.get(facts, slot, Row::After, first)
        } else {
            source
        }
    }
}
