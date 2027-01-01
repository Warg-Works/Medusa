//! Record source values that need a later type-checking module.

use super::{Body, collections::dictionary_operands, conditions::match_values, nodes};
use crate::{Undecided, states::TypeState};
use syntax::{Node, NodeKind};

impl<'a> Body<'a, '_> {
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
            TypeState::Failed | TypeState::Never | TypeState::Later(_)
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
