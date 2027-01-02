//! Keep each leaf of a conditional value at its own evaluation point.

use super::{Lowering, Place, Use, nodes, tokens};
use syntax::{Node, NodeKind};

pub(super) fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == NodeKind::Paren {
        let Some(inner) = nodes(node).next() else {
            break;
        };
        node = inner;
    }
    node
}

/// The leaves of a choice in source order, or `None` for an ordinary expression.
pub(super) fn alternatives(node: Node<'_>) -> Option<Vec<Node<'_>>> {
    let node = unparenthesized(node);
    if !matches!(node.kind(), NodeKind::Conditional | NodeKind::Match) {
        return None;
    }
    let mut leaves = Vec::new();
    let mut work = vec![node];
    while let Some(node) = work.pop() {
        let node = unparenthesized(node);
        match node.kind() {
            NodeKind::Conditional => {
                let mut parts = nodes(node);
                if let (Some(first), Some(last)) = (parts.next(), parts.nth(1)) {
                    work.extend([last, first]);
                }
            }
            NodeKind::Match => {
                let start = work.len();
                work.extend(crate::names::conditions::match_values(node));
                work[start..].reverse();
            }
            _ => leaves.push(node),
        }
    }
    Some(leaves)
}

pub(super) fn moved(node: Node<'_>) -> Option<Node<'_>> {
    let node = unparenthesized(node);
    (node.kind() == NodeKind::Prefix && tokens(node).next()?.text() == "move")
        .then(|| nodes(node).next())
        .flatten()
}

/// The chosen leaf and the address obtained by putting a common suffix on it.
pub(super) struct ArmPlace<'a> {
    site: Node<'a>,
    place: Place,
}

impl<'a> Lowering<'_, 'a, '_> {
    pub(super) fn arm_places(&self, base: Node<'a>) -> Vec<ArmPlace<'a>> {
        alternatives(base)
            .into_iter()
            .flatten()
            .filter_map(|site| self.place(site).map(|place| ArmPlace { site, place }))
            .collect()
    }

    pub(super) fn project_arms(&self, places: &mut [ArmPlace<'a>], base: Node<'a>, part: Node<'a>) {
        for ArmPlace { site, place } in places {
            let (_, written) = place
                .arm
                .get_or_insert_with(|| (place.range.clone(), site.text().to_owned()));
            written.push_str(part.text());
            match part.kind() {
                NodeKind::Member => self.field(place, part),
                NodeKind::Brackets => self.index(place, part),
                _ => unreachable!("place projection"),
            }
            place.range = base.range().start..part.range().end;
        }
    }

    pub(super) fn use_arms(&mut self, places: Vec<ArmPlace<'a>>, value: Node<'a>, role: Use) {
        for ArmPlace { site, mut place } in places {
            if place.arm.is_some() && place.ty.is_none() {
                place.ty = self.body.type_state(value).answer().ok();
            }
            self.value(site, place, role);
        }
    }

    pub(super) fn place_spelling(&self, place: &Place) -> String {
        place.arm.as_ref().map_or_else(
            || self.text(&place.range).to_owned(),
            |(_, written)| written.clone(),
        )
    }
}
