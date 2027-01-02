//! Find a branch that changes whether the reported place has a value.

use super::{Action, BlockId, BranchSite, Effect, Exit, Moves, condition_range, contains};
use std::collections::VecDeque;

/// The bad side either performs the reported move or fails to supply a value.
pub(super) enum Reason {
    Move,
    Supply,
}

/// The source condition and the side on which the reported use fails.
pub(super) struct Deciding<'a> {
    pub(super) site: &'a BranchSite,
    pub(super) truth: bool,
    pub(super) reason: Reason,
}

// Possible last effects of a suffix of the path to the use.
const KEEP: u8 = 1;
const GIVE: u8 = 2;
const TAKE: u8 = 4;
const EMPTY: u8 = 8;
const SAME_PASS: u32 = 4;

impl<'a> Moves<'a> {
    pub(super) fn deciding_condition(
        &self,
        use_block: BlockId,
        use_at: usize,
        origin: Option<usize>,
    ) -> Option<Deciding<'a>> {
        let target = &self.events[use_block][use_at];
        let covers = |place| {
            self.within(target.binding, place)
                .any(|part| part == target.place)
        };
        let overlaps = |place| {
            self.overlapping(target.binding, target.place)
                .any(|part| part == place)
        };
        let last = |block: BlockId, before: usize| {
            self.events[block][..before].iter().rev().find_map(|event| {
                if event.binding != target.binding {
                    return None;
                }
                match event.action {
                    Action::Reset | Action::Initialize(..) => Some(GIVE),
                    Action::DeclareEmpty => Some(EMPTY),
                    Action::Use(_, _, Effect::Store) if covers(event.place) => Some(GIVE),
                    Action::Use(_, _, Effect::Move(id)) if overlaps(event.place) => {
                        Some(if Some(id) == origin { TAKE } else { EMPTY })
                    }
                    _ => None,
                }
            })
        };
        let mut effects = vec![0; self.events.len()];
        let mut last_effects = vec![None; self.events.len()];
        let at_use = last(use_block, use_at).unwrap_or(KEEP);
        effects[use_block] = at_use | (at_use << SAME_PASS);
        let mut work = VecDeque::from([use_block]);
        // The high bits count only paths that do not go around a loop again.
        let carries = KEEP | (KEEP << SAME_PASS);
        while let Some(block) = work.pop_front() {
            for edge in &self.incoming[block] {
                let from = edge.from;
                if from == use_block || self.entries[from].is_none() {
                    continue;
                }
                let mut paths = effects[block];
                if paths & carries != 0 {
                    let local = *last_effects[from]
                        .get_or_insert_with(|| last(from, self.events[from].len()).unwrap_or(KEEP));
                    // Replace KEEP in each half with the last effect of this block.
                    paths = (paths & !carries) | ((paths & carries) * local);
                }
                let old = effects[from];
                effects[from] |= if self.back_edges.contains(&from) {
                    paths & ((1 << SAME_PASS) - 1)
                } else {
                    paths
                };
                if effects[from] != old {
                    work.push_back(from);
                }
            }
        }
        self.exits
            .iter()
            .enumerate()
            .filter_map(|(block, exit)| {
                let Exit::Branch {
                    yes,
                    no,
                    condition: Some(site),
                } = exit
                else {
                    return None;
                };
                if block == use_block || effects[*yes] == 0 || effects[*no] == 0 {
                    return None;
                }
                for (truth, bad, good) in [
                    (true, effects[*yes], effects[*no]),
                    (false, effects[*no], effects[*yes]),
                ] {
                    let same_pass_take = TAKE << SAME_PASS;
                    let takes = ((bad & TAKE != 0 && good & TAKE == 0)
                        || (bad & same_pass_take != 0 && good & same_pass_take == 0))
                        && good & (KEEP | GIVE) != 0;
                    let supplies = good & GIVE != 0 && bad & GIVE == 0 && bad & KEEP != 0;
                    if !takes && !supplies {
                        continue;
                    }
                    let mut entry = self.entries[block].clone()?;
                    for at in 0..self.events[block].len() {
                        self.apply(block, at, &mut entry);
                    }
                    if takes && contains(&entry.live, target.place) {
                        return Some(Deciding {
                            site,
                            truth,
                            reason: Reason::Move,
                        });
                    }
                    if supplies
                        && origin.map_or_else(
                            || contains(&entry.uninitialized, target.binding),
                            |id| contains(&entry.gone, id),
                        )
                    {
                        return Some(Deciding {
                            site,
                            truth,
                            reason: Reason::Supply,
                        });
                    }
                }
                None
            })
            .max_by_key(|choice| condition_range(choice.site).start)
    }
}
