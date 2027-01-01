//! Record source values that need a later type-checking module.

use super::{Body, collections::dictionary_operands, conditions::match_values, nodes};
use crate::{Undecided, states::TypeState};
use syntax::{Node, NodeKind};

impl<'a> Body<'a, '_> {
    pub(super) fn later_module(&self, node: Node<'_>) -> Option<&'static str> {
        match self.type_state(node) {
            TypeState::Later(module) => Some(module),
            _ => None,
        }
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
        let module = match node.kind() {
            NodeKind::Match => match_values(node).find_map(|value| self.later_module(value)),
            NodeKind::Dict => dictionary_operands(node).find_map(|value| self.later_module(value)),
            NodeKind::Paren
            | NodeKind::Prefix
            | NodeKind::Binary
            | NodeKind::Conditional
            | NodeKind::Generator
            | NodeKind::List
            | NodeKind::Set
            | NodeKind::Tuple => nodes(node).find_map(|child| self.later_module(child)),
            NodeKind::Chain => nodes(node).next().and_then(|base| self.later_module(base)),
            _ => None,
        };
        if let Some(module) = module {
            self.leave_to(node, module);
        }
    }

    pub(super) fn publish_undecided(&mut self) {
        let mut places: Vec<_> = self
            .states
            .later()
            .map(|(range, module)| Undecided { range, module })
            .collect();
        places.extend(self.later_bindings.values().filter_map(|&(name, module)| {
            let range = name.range();
            self.checked
                .type_at(range.start)
                .is_none()
                .then_some(Undecided { range, module })
        }));
        self.checked.undecided.extend(places);
    }
}
