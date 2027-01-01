//! Record source values that need a later type-checking module.

use super::{Body, collections::dictionary_operands, conditions::match_values, nodes};
use crate::{Undecided, states::TypeState};
use syntax::{Node, NodeKind};

impl<'a> Body<'a, '_> {
    pub(super) fn has_optional_peers(
        &self,
        values: impl Iterator<Item = Node<'a>> + Clone,
    ) -> bool {
        !values.clone().any(|value| self.has_failure(value))
            && values.clone().any(|value| self.bare_none(value))
            && values.clone().any(|value| {
                matches!(
                    self.type_state(value),
                    TypeState::Known(_) | TypeState::Open(_)
                )
            })
    }

    /// A bare `None` alongside a typed peer may introduce an option at their join.
    pub(super) fn defer_optional_peers(
        &mut self,
        owner: Node<'a>,
        values: impl Iterator<Item = Node<'a>> + Clone,
    ) -> bool {
        if !self.has_optional_peers(values.clone()) {
            return false;
        }
        self.hold_peer_literals(values, "M6");
        self.leave_to(owner, "M6");
        true
    }

    /// The state of the first of these values that a later module types, or no
    /// value when none does.
    pub(super) fn first_later(&self, values: impl IntoIterator<Item = Node<'a>>) -> TypeState {
        values
            .into_iter()
            .map(|value| self.type_state(value))
            .find(|state| matches!(state, TypeState::Later(_)))
            .unwrap_or(TypeState::NoValue)
    }

    pub(super) fn leave_to(&mut self, node: Node<'_>, module: &'static str) {
        if !matches!(
            self.states.at(node),
            TypeState::Failed(_) | TypeState::Never | TypeState::Later(_)
        ) {
            self.states.set(node, TypeState::Later(module));
        }
    }

    pub(super) fn inherit_undecided(&mut self, node: Node<'a>) {
        let state = match node.kind() {
            NodeKind::Match => self.first_later(match_values(node)),
            NodeKind::Dict => self.first_later(dictionary_operands(node)),
            NodeKind::Paren
            | NodeKind::Prefix
            | NodeKind::Binary
            | NodeKind::Conditional
            | NodeKind::Generator
            | NodeKind::List
            | NodeKind::Set
            | NodeKind::Tuple => self.first_later(nodes(node)),
            NodeKind::Chain => self.first_later(nodes(node).next()),
            _ => TypeState::NoValue,
        };
        if let TypeState::Later(module) = state {
            self.leave_to(node, module);
        }
    }

    pub(super) fn publish_undecided(&mut self) {
        let places = self
            .states
            .later(&self.inference)
            .map(|(range, module)| Undecided { range, module });
        self.checked.undecided.extend(places);
    }
}
