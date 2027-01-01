//! Record source values that need a later type-checking module.

use super::{Body, collections::dictionary_operands, conditions::match_values, nodes};
use crate::{Undecided, states::TypeState, types::ValueType};
use report::{Diagnostic, Span};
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

    pub(super) fn publish_undecided(&mut self, declaration: Node<'a>) {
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

        // Standalone empty lists have no binding at which inference can point.
        // Report the largest unresolved literal, not each of its nested items.
        let mut empty: Vec<_> = self
            .list_shapes
            .values()
            .filter_map(|&(value, _)| match self.type_state(value) {
                TypeState::Missing => Some(value.range()),
                _ => None,
            })
            .collect();
        if empty.is_empty() {
            return;
        }
        let body = declaration.range();
        if crate::has_syntax_error(declaration, self.syntax_errors)
            || self.checked.diagnostics.iter().any(|error| {
                error.severity == report::Severity::Error
                    && error
                        .span
                        .as_ref()
                        .is_some_and(|span| body.contains(&span.start))
            })
        {
            return;
        }
        empty.sort_unstable_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
        let mut prior_end = 0;
        for range in empty {
            if range.end <= prior_end {
                continue;
            }
            prior_end = range.end;
            self.checked.diagnostics.push(
                Diagnostic::error("M2007", "Cannot infer the element type of this list")
                    .at(Span::new(self.source, range))
                    .with_help("Add an element type annotation, such as list[int]."),
            );
        }
    }

    pub(super) fn type_empty_items(
        &mut self,
        value: Node<'_>,
        expected: &str,
    ) -> Option<ValueType> {
        let (_, depth) = self.list_shapes.get(&value.id())?;
        let mut rest = expected;
        for _ in 0..*depth {
            let Some(element) = super::list_element(rest) else {
                return Some(format!("{}?{}", "list[".repeat(*depth), "]".repeat(*depth)).into());
            };
            rest = element;
        }
        let mut work = vec![(value, expected)];
        while let Some((node, ty)) = work.pop() {
            self.remember(node, ty.into());
            if let Some(element) = super::list_element(ty) {
                work.extend(
                    nodes(node)
                        .filter(|child| self.list_shapes.contains_key(&child.id()))
                        .map(|child| (child, element)),
                );
            }
        }
        Some(expected.into())
    }
}
