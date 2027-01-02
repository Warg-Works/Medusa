//! Check a delayed receiver use on paths where that receiver was selected.

use super::{BlockId, Moves, State, edges};
use std::collections::{HashMap, VecDeque};

impl Moves<'_> {
    /// A joined state may include moves made on an arm that chose a different place.
    /// Only replay for a use that looks invalid in that joined state.
    pub(super) fn selected_state(
        &self,
        arm: BlockId,
        use_block: BlockId,
        use_at: usize,
    ) -> Option<State> {
        let mut state = self.entries[arm].clone()?;
        let arm_events = &self.events[arm];
        if arm == use_block {
            for event in &arm_events[..use_at] {
                self.apply(event, &mut state);
            }
            return Some(state);
        }

        // The normal entry state of the arm already accounts for all paths before the choice.
        // Do not go around to a new evaluation of the receiver, or past the use we are checking.
        for event in arm_events {
            self.apply(event, &mut state);
        }
        let mut states = HashMap::new();
        let mut work = VecDeque::new();
        let push =
            |block, state: &State, states: &mut HashMap<BlockId, State>, work: &mut VecDeque<_>| {
                if block == arm {
                    return;
                }
                let changed = match states.entry(block) {
                    std::collections::hash_map::Entry::Occupied(mut entry) => {
                        entry.get_mut().merge(state)
                    }
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        entry.insert(state.clone());
                        true
                    }
                };
                if changed && block != use_block {
                    work.push_back(block);
                }
            };
        for (to, _) in edges(self.exits[arm]) {
            push(to, &state, &mut states, &mut work);
        }
        while let Some(block) = work.pop_front() {
            let mut out = states[&block].clone();
            for event in &self.events[block] {
                self.apply(event, &mut out);
            }
            for (to, _) in edges(self.exits[block]) {
                push(to, &out, &mut states, &mut work);
            }
        }
        let mut state = states.remove(&use_block)?;
        for event in &self.events[use_block][..use_at] {
            self.apply(event, &mut state);
        }
        Some(state)
    }
}
