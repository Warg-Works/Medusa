//! Resolve empty-list types and the operations waiting for their elements.

use crate::types::{TypeNames, ValueType, builtin_name};
use crate::{
    Checked,
    numbers::{Number, integer_type},
    states::{CheckResult, Stop, TypeState},
};
use report::{Diagnostic, Source, Span};
use std::{
    collections::{HashSet, VecDeque},
    ops::Range,
    sync::Arc,
};
use syntax::{Node, Token};

/// An unresolved type, either the list itself or one element read from it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Pending {
    index: usize,
    element: bool,
    // This view can take type evidence without making every index of the source do so.
    reads_items: bool,
}

/// One body-local type variable, the work it unblocks and its source occurrences.
struct Variable<'a> {
    kind: VariableKind<'a>,
    parent: usize,
    size: usize,
    failed: bool,
    reported: bool,
    later: Option<&'static str>,
    shape: Option<Shape>,
    element_shape: Option<Pending>,
    waiting: Vec<Ready<'a>>,
}

/// Parts of an open value. Item and dictionary shapes say whether their peers agree.
#[derive(Clone)]
pub(super) enum Shape {
    Value(TypeState),
    Tuple(Vec<TypeState>),
    Items(&'static str, Vec<TypeState>, bool),
    Dict(ValueType, TypeState, bool),
    Generator(TypeState),
    Slice(TypeState),
}

impl Shape {
    fn parts(&self) -> &[TypeState] {
        match self {
            Self::Tuple(parts) | Self::Items(_, parts, _) => parts,
            Self::Value(value)
            | Self::Dict(_, value, _)
            | Self::Generator(value)
            | Self::Slice(value) => std::slice::from_ref(value),
        }
    }
}

/// List types may get evidence from several appends. An operation is typed once.
enum VariableKind<'a> {
    List {
        name: Option<Token<'a>>,
        origin: Option<Range<u32>>,
        evidence: Option<Evidence>,
        nested: Option<(Pending, Range<u32>)>,
    },
    Operation(Option<CheckResult>),
}

/// An element's type, its interned list type and the first evidence for it.
struct Evidence {
    element: ValueType,
    list: ValueType,
    place: Range<u32>,
}

impl Evidence {
    fn projected(&self, pending: Pending) -> &ValueType {
        if pending.element {
            &self.element
        } else {
            &self.list
        }
    }
}

/// Work to revisit when one input either settles or fails.
#[derive(Clone, Copy)]
pub(super) enum Ready<'a> {
    Append {
        receiver: Pending,
        argument: Pending,
        site: Node<'a>,
    },
    Operation {
        input: Pending,
        output: Pending,
    },
}

/// Open element types with independent identity for each inferred list.
pub(super) struct Inference<'a, 'b> {
    types: &'b TypeNames<'a>,
    variables: Vec<Variable<'a>>,
    ready: VecDeque<Ready<'a>>,
    final_modules: Vec<Option<&'static str>>,
}

impl<'a, 'b> Inference<'a, 'b> {
    pub(super) fn new(types: &'b TypeNames<'a>) -> Self {
        Self {
            types,
            variables: Vec::new(),
            ready: VecDeque::new(),
            final_modules: Vec::new(),
        }
    }

    pub(super) fn list_literal(&mut self, node: Node<'_>) -> Pending {
        self.list_variable(Some(node.range()))
    }

    /// The result is a separate value, but there is only one element type to solve.
    pub(super) fn list_reader(&mut self, source: Pending) -> Option<Pending> {
        let list = self.list(source).filter(|&list| self.is_open_list(list))?;
        let reader = self.list_variable(None);
        self.unify_lists(list, reader).then_some(Pending {
            reads_items: true,
            ..reader
        })
    }

    fn list_variable(&mut self, origin: Option<Range<u32>>) -> Pending {
        self.variable(VariableKind::List {
            name: None,
            origin,
            evidence: None,
            nested: None,
        })
    }

    pub(super) fn operation(&mut self) -> Pending {
        self.variable(VariableKind::Operation(None))
    }

    pub(super) fn remember_shape(&mut self, pending: Pending, shape: Shape) {
        self.variables[pending.index].shape = Some(shape);
    }

    pub(super) fn shape(&self, pending: Pending) -> Option<&Shape> {
        self.variables[self.root(pending).index].shape.as_ref()
    }

    pub(super) fn element_shape(&self, pending: Pending) -> Option<Pending> {
        self.variables[self.list(pending)?.index].element_shape
    }

    /// The element whose structure is already tracked independently of this list.
    pub(super) fn stored_element(&self, pending: Pending) -> Option<Pending> {
        let list = self.list(pending)?;
        self.element_shape(list).or_else(|| self.nested(list))
    }

    fn variable(&mut self, kind: VariableKind<'a>) -> Pending {
        let index = self.variables.len();
        self.variables.push(Variable {
            kind,
            parent: index,
            size: 1,
            failed: false,
            reported: false,
            later: None,
            shape: None,
            element_shape: None,
            waiting: Vec::new(),
        });
        Pending {
            index,
            element: false,
            reads_items: false,
        }
    }

    pub(super) fn final_module(&self, pending: Pending) -> Option<&'static str> {
        self.final_modules
            .get(self.root(pending).index)
            .copied()
            .flatten()
    }

    pub(super) fn name_list(&mut self, pending: Pending, name: Token<'a>) {
        let mut work = vec![pending];
        let mut seen = HashSet::new();
        while let Some(pending) = work.pop() {
            if !seen.insert(pending) {
                continue;
            }
            if let Some(list) = self.list(pending) {
                if let VariableKind::List { name: label, .. } = &mut self.variables[list.index].kind
                    && label.is_none_or(|earlier| name.range().start < earlier.range().start)
                {
                    *label = Some(name);
                }
                work.extend(self.stored_element(list));
            } else if let Some(shape) = self.shape(pending) {
                work.extend(shape.parts().iter().filter_map(|state| match state {
                    TypeState::Open(input) => Some(*input),
                    _ => None,
                }));
            }
        }
    }

    pub(super) fn list_may_need(&mut self, pending: Pending, module: &'static str) {
        if let Some(list) = self.list(pending) {
            self.variables[list.index].later.get_or_insert(module);
        }
    }

    pub(super) fn known(&self, pending: Pending) -> Option<ValueType> {
        let pending = self.root(pending);
        self.variables[pending.index].known(pending).cloned()
    }

    pub(super) fn failed(&self, pending: Pending) -> bool {
        self.variables[self.root(pending).index].failed
    }

    pub(super) fn stopped(&self, pending: Pending) -> Option<Stop> {
        match &self.variables[self.root(pending).index].kind {
            VariableKind::Operation(Some(Err(stop))) => Some(*stop),
            _ => None,
        }
    }

    pub(super) fn element(&self, pending: Pending) -> Option<Pending> {
        let list = self.list(pending)?;
        Some(self.nested(list).unwrap_or(Pending {
            element: true,
            reads_items: pending.reads_items,
            ..list
        }))
    }

    /// For a reader that passes through the type, unlike a plain index of `[]`.
    pub(super) fn read_element(&self, pending: Pending) -> Option<Pending> {
        self.stored_element(pending).or_else(|| {
            self.element(Pending {
                reads_items: true,
                ..pending
            })
        })
    }

    pub(super) fn contextual_element_owner(&self, pending: Pending) -> Option<Pending> {
        if pending.reads_items {
            self.element_owner(pending)
        } else {
            None
        }
    }

    pub(super) fn element_owner(&self, pending: Pending) -> Option<Pending> {
        let pending = self.root(pending);
        (pending.element
            && matches!(
                self.variables[pending.index].kind,
                VariableKind::List { .. }
            ))
        .then_some(Pending {
            element: false,
            ..pending
        })
    }

    pub(super) fn same_type(&self, a: Pending, b: Pending) -> bool {
        self.root(a) == self.root(b)
    }

    fn root(&self, mut pending: Pending) -> Pending {
        while self.variables[pending.index].parent != pending.index {
            pending.index = self.variables[pending.index].parent;
        }
        pending.reads_items = false;
        pending
    }

    fn list(&self, pending: Pending) -> Option<Pending> {
        let pending = self.root(pending);
        if !matches!(
            self.variables[pending.index].kind,
            VariableKind::List { .. }
        ) {
            None
        } else if pending.element {
            self.nested(pending)
        } else {
            Some(pending)
        }
    }

    fn nested(&self, list: Pending) -> Option<Pending> {
        match &self.variables[list.index].kind {
            VariableKind::List { nested, .. } => {
                nested.as_ref().map(|(child, _)| self.root(*child))
            }
            VariableKind::Operation(_) => None,
        }
    }

    fn contains_list(&self, mut outer: Pending, inner: Pending) -> bool {
        loop {
            if outer == inner {
                return true;
            }
            let Some(child) = self.nested(outer) else {
                return false;
            };
            outer = child;
        }
    }

    /// An open value supplied as an element gives the receiver a list shape now.
    pub(super) fn nest(
        &mut self,
        receiver: Pending,
        child: Option<Pending>,
        site: Node<'a>,
    ) -> bool {
        let Some(receiver) = self.list(receiver).filter(|&list| self.is_open_list(list)) else {
            return false;
        };
        let child = if let Some(child) = child {
            let Some(child) = self.list(child).filter(|&list| self.is_open_list(list)) else {
                return false;
            };
            if self.contains_list(child, receiver) {
                return false;
            }
            child
        } else if self.nested(receiver).is_some() {
            return true;
        } else {
            self.list_literal(site)
        };
        if let Some(current) = self.nested(receiver) {
            return self.unify_lists(current, child);
        }
        let VariableKind::List { nested, .. } = &mut self.variables[receiver.index].kind else {
            unreachable!("receiver is a list");
        };
        *nested = Some((child, site.range()));
        self.depend(receiver, child, site);
        true
    }

    /// Equality of open list types is separate from the identity of the bindings.
    pub(super) fn unify_lists(&mut self, a: Pending, b: Pending) -> bool {
        let (Some(a), Some(b)) = (self.list(a), self.list(b)) else {
            return false;
        };
        let (mut a, mut b) = (a, b);
        loop {
            if a == b {
                return true;
            }
            if !self.is_open_list(a)
                || !self.is_open_list(b)
                || self.contains_list(a, b)
                || self.contains_list(b, a)
            {
                return false;
            }
            if self.variables[a.index].size < self.variables[b.index].size {
                std::mem::swap(&mut a, &mut b);
            }
            let a_child = self.nested(a);
            let b_child = self.nested(b);
            let other = &mut self.variables[b.index];
            other.parent = a.index;
            let waiting = std::mem::take(&mut other.waiting);
            let (size, reported, later) = (other.size, other.reported, other.later);
            let element_shape = other.element_shape;
            let VariableKind::List {
                name: other_name,
                nested: other_child,
                ..
            } = &mut other.kind
            else {
                unreachable!("both variables are lists");
            };
            let (other_name, other_child) = (*other_name, other_child.take());
            let root = &mut self.variables[a.index];
            root.size += size;
            root.reported |= reported;
            root.later = root.later.or(later);
            root.element_shape = root.element_shape.or(element_shape);
            root.waiting.extend(waiting);
            let VariableKind::List { name, nested, .. } = &mut root.kind else {
                unreachable!("both variables are lists");
            };
            if let Some(other) = other_name
                && name.is_none_or(|name| other.range().start < name.range().start)
            {
                *name = Some(other);
            }
            if nested.is_none() {
                *nested = other_child;
            }
            match (a_child, b_child) {
                (Some(first), Some(last)) => {
                    a = first;
                    b = last;
                }
                _ => return true,
            }
        }
    }

    pub(super) fn evidence_place(&self, pending: Pending) -> Option<Range<u32>> {
        let pending = self.root(pending);
        match &self.variables[pending.index].kind {
            VariableKind::List { evidence, .. } => {
                evidence.as_ref().map(|evidence| evidence.place.clone())
            }
            VariableKind::Operation(_) => None,
        }
    }

    pub(super) fn nested_evidence_place(&self, input: Pending) -> Option<Range<u32>> {
        let mut pending = vec![input];
        let mut seen = HashSet::new();
        let mut first: Option<Range<u32>> = None;
        while let Some(input) = pending.pop() {
            if !seen.insert(self.root(input)) {
                continue;
            }
            if let Some(place) = self.evidence_place(input)
                && first
                    .as_ref()
                    .is_none_or(|earlier| place.start < earlier.start)
            {
                first = Some(place);
            }
            if let Some(shape) = self.shape(input) {
                pending.extend(shape.parts().iter().filter_map(|part| match part {
                    TypeState::Open(part) => Some(*part),
                    _ => None,
                }));
            }
        }
        first
    }

    pub(super) fn is_open_list(&self, pending: Pending) -> bool {
        self.list(pending).is_some() && self.known(pending).is_none() && !self.failed(pending)
    }

    /// Read a type with holes, but not one whose own check can still change it.
    pub(super) fn partial_type(&self, input: Pending) -> Option<ValueType> {
        enum Part {
            Read(TypeState),
            Build(Pending, &'static str, usize),
            Dictionary(Pending, ValueType),
        }
        let mut work = vec![Part::Read(TypeState::Open(input))];
        let mut types = Vec::new();
        let mut active = HashSet::new();
        let mut built = std::collections::HashMap::new();
        let hole = self.types.open_part();
        while let Some(part) = work.pop() {
            match part {
                Part::Read(state) => match state.resolve(self) {
                    TypeState::Known(ty) => types.push(ty),
                    TypeState::Open(input) => {
                        let input = self.root(input);
                        if let Some(&ty) = built.get(&input) {
                            types.push(ty);
                        } else if !active.insert(input) {
                            return None;
                        } else if let Some(list) = self.list(input) {
                            work.push(Part::Build(input, "list", 1));
                            let element = self
                                .element_shape(list)
                                .or(self.element(list))
                                .expect("list element");
                            work.push(Part::Read(TypeState::Open(element)));
                        } else if let Some(element) = self
                            .element_owner(input)
                            .and_then(|owner| self.element_shape(owner))
                        {
                            work.push(Part::Build(input, "", 1));
                            work.push(Part::Read(TypeState::Open(element)));
                        } else if let Some(shape) = self.shape(input) {
                            let build = match shape {
                                Shape::Tuple(parts) => Part::Build(input, "tuple", parts.len()),
                                Shape::Items(head, _, true) => Part::Build(input, head, 1),
                                Shape::Dict(key, _, true) => Part::Dictionary(input, *key),
                                Shape::Items(_, _, false) | Shape::Dict(_, _, false) => {
                                    return None;
                                }
                                Shape::Generator(_) => Part::Build(input, "generator", 1),
                                Shape::Slice(_) => Part::Build(input, "slice", 1),
                                Shape::Value(_) => Part::Build(input, "", 1),
                            };
                            let parts = match shape {
                                Shape::Items(_, items, _) => std::slice::from_ref(items.first()?),
                                _ => shape.parts(),
                            };
                            work.push(build);
                            work.extend(parts.iter().rev().cloned().map(Part::Read));
                        } else if self.element_owner(input).is_some() {
                            active.remove(&input);
                            types.push(hole);
                        } else {
                            return None;
                        }
                    }
                    _ => return None,
                },
                Part::Build(input, head, count) => {
                    let start = types.len() - count;
                    let ty = if head.is_empty() {
                        types.pop().expect("forwarded value")
                    } else {
                        self.types.apply(head, types.drain(start..))
                    };
                    active.remove(&input);
                    built.insert(input, ty);
                    types.push(ty);
                }
                Part::Dictionary(input, key) => {
                    let value = types.pop().expect("dictionary value");
                    let ty = self.types.dictionary(key, value);
                    active.remove(&input);
                    built.insert(input, ty);
                    types.push(ty);
                }
            }
        }
        types.pop().filter(|&ty| ty != hole)
    }

    pub(super) fn same_known_type(&self, a: ValueType, b: ValueType) -> bool {
        self.types.same(a, b)
    }

    pub(super) fn give_element(&mut self, pending: Pending, element: ValueType, place: Range<u32>) {
        let Some(pending) = self.list(pending).filter(|&list| self.is_open_list(list)) else {
            return;
        };
        if let Some(child) = self.nested(pending)
            && self.known(child).is_none()
        {
            let mut child = child;
            let mut element = element;
            while let Some(inner) = self.types.list_element(&element) {
                element = inner;
                if let Some(next) = self.nested(child) {
                    child = next;
                } else {
                    self.set_element(child, element, place);
                    break;
                }
            }
            return;
        }
        self.set_element(pending, element, place);
    }

    fn set_element(&mut self, pending: Pending, element: ValueType, place: Range<u32>) {
        let var = &mut self.variables[pending.index];
        let VariableKind::List { evidence, .. } = &mut var.kind else {
            unreachable!("an open list has an element");
        };
        if evidence.is_some() || var.failed {
            return;
        }
        *evidence = Some(Evidence {
            list: self.types.list(element),
            element,
            place,
        });
        self.release(pending);
    }

    pub(super) fn report_type_error(&mut self, pending: Pending) {
        let mut work = vec![pending];
        let mut seen = HashSet::new();
        while let Some(input) = work.pop() {
            let input = self.root(input);
            if !seen.insert(input) {
                continue;
            }
            self.variables[input.index].reported = true;
            if let Some(list) = self.list(input) {
                work.extend(self.nested(list));
                work.extend(self.element_shape(list));
            } else if let Some(shape) = self.shape(input) {
                work.extend(shape.parts().iter().filter_map(|state| match state {
                    TypeState::Open(input) => Some(*input),
                    _ => None,
                }));
            }
        }
    }

    /// A failed operand cannot supply a type to the anonymous literal beside it.
    /// Keep a reported literal open: the diagnostic can still read its parts.
    pub(super) fn abandon_anonymous_list(&mut self, pending: Pending) {
        let mut work = vec![pending];
        let mut seen = HashSet::new();
        while let Some(input) = work.pop() {
            if !seen.insert(self.root(input)) {
                continue;
            }
            if let Some(list) = self.list(input)
                && matches!(
                    self.variables[list.index].kind,
                    VariableKind::List { name: None, .. }
                )
                && self.is_open_list(list)
                && !self.variables[list.index].reported
            {
                work.extend(self.nested(list));
                self.variables[list.index].failed = true;
                self.release(list);
            } else if let Some(shape) = self.shape(input) {
                work.extend(shape.parts().iter().filter_map(|part| match part {
                    TypeState::Open(input) => Some(*input),
                    _ => None,
                }));
            }
        }
    }

    pub(super) fn depend(&mut self, receiver: Pending, argument: Pending, site: Node<'a>) {
        if self.element(receiver).is_some() {
            if self.shape(argument).is_some()
                && let Some(list) = self.list(receiver)
            {
                self.variables[list.index]
                    .element_shape
                    .get_or_insert(argument);
            }
            self.wait_for(
                argument,
                Ready::Append {
                    receiver,
                    argument,
                    site,
                },
            );
        }
    }

    pub(super) fn wait_for(&mut self, input: Pending, work: Ready<'a>) {
        if self.known(input).is_some() || self.failed(input) || self.stopped(input).is_some() {
            self.ready.push_back(work);
        } else {
            let input = self.root(input);
            self.variables[input.index].waiting.push(work);
        }
    }

    pub(super) fn next(&mut self) -> Option<Ready<'a>> {
        self.ready.pop_front()
    }

    fn release(&mut self, pending: Pending) {
        let pending = self.root(pending);
        self.ready
            .extend(self.variables[pending.index].waiting.drain(..));
    }

    pub(super) fn resolve_check(&mut self, pending: Pending, answer: CheckResult) {
        debug_assert!(
            !matches!(answer, Err(Stop::Open(_))),
            "a ready check still has an open input"
        );
        let var = &mut self.variables[pending.index];
        if let VariableKind::Operation(result) = &mut var.kind {
            var.failed = matches!(answer, Err(Stop::Failed(_)));
            *result = Some(answer);
            self.release(pending);
        }
    }

    pub(super) fn constrain(
        &mut self,
        pending: Pending,
        evidence: Node<'_>,
        ty: Option<ValueType>,
        failed: bool,
        source: &Arc<Source>,
        checked: &mut Checked,
    ) {
        let Some(pending) = self.list(pending) else {
            return;
        };
        let nested = self.nested(pending);
        let wrong_shape = ty
            .as_ref()
            .zip(nested.and_then(|nested| self.partial_type(nested)))
            .is_some_and(|(ty, shape)| !self.types.parts_can_match(*ty, shape));
        let var = &mut self.variables[pending.index];
        if var.failed {
            return;
        }
        let VariableKind::List {
            name,
            evidence: first,
            nested,
            ..
        } = &mut var.kind
        else {
            return;
        };
        if failed {
            var.failed = true;
            self.release(pending);
            return;
        }
        let Some(ty) = ty else {
            return;
        };
        let conflict = if let Some(first) = first {
            (!self.types.same(first.element, ty) && !fits_integer_literal(evidence, &first.element))
                .then(|| (self.types.display(&first.element), first.place.clone()))
        } else {
            wrong_shape
                .then(|| Arc::from("a list with the inferred nesting"))
                .zip(nested.as_ref().map(|(_, place)| place.clone()))
        };
        if let Some((expected, place)) = conflict {
            var.failed = true;
            checked.diagnostics.push(
                Diagnostic::error(
                    "M2008",
                    format!(
                        "Element{} has type {}, expected {expected}",
                        name.map_or_else(String::new, |name| format!(" of {}", name.text())),
                        self.types.display(&ty),
                    ),
                )
                .at(Span::new(source, evidence.range()))
                .with_related("Element type inferred here", Span::new(source, place)),
            );
            self.release(pending);
        } else {
            self.give_element(pending, ty, evidence.range());
        }
    }

    pub(super) fn publish(&mut self, source: &Arc<Source>, checked: &mut Checked) -> bool {
        let mut parents = vec![Vec::new(); self.variables.len()];
        let mut children = vec![None; self.variables.len()];
        let mut later = vec![None; self.variables.len()];
        let mut work = VecDeque::new();
        for (index, var) in self.variables.iter().enumerate() {
            if index != var.parent || var.failed {
                continue;
            }
            let list = Pending {
                index,
                element: false,
                reads_items: false,
            };
            if let Some(child) = self.nested(list) {
                parents[child.index].push(index);
                children[index] = Some(child.index);
            }
            if self.known(list).is_none() && var.later.is_some() {
                later[index] = var.later;
                work.push_back(index);
            }
        }
        // A later use of an inner list also leaves its still-open outer lists undecided.
        while let Some(index) = work.pop_front() {
            for next in parents[index].iter().copied().chain(children[index]) {
                let pending = Pending {
                    index: next,
                    element: false,
                    reads_items: false,
                };
                if later[next].is_none() && !self.failed(pending) && self.known(pending).is_none() {
                    later[next] = later[index];
                    work.push_back(next);
                }
            }
        }
        let mut origins = vec![Vec::new(); self.variables.len()];
        for (index, var) in self.variables.iter().enumerate() {
            if let VariableKind::List {
                origin: Some(place),
                ..
            } = &var.kind
            {
                let list = self.root(Pending {
                    index,
                    element: false,
                    reads_items: false,
                });
                if self.is_open_list(list) {
                    origins[list.index].push(place.clone());
                }
            }
        }
        let mut messages = Vec::new();
        for (index, var) in self.variables.iter().enumerate() {
            if index == var.parent
                && !var.failed
                && !var.reported
                && later[index].is_none()
                && parents[index].is_empty()
                && let VariableKind::List {
                    name,
                    evidence: None,
                    ..
                } = var.kind
            {
                let mut leaf = index;
                while name.is_none()
                    && let Some(next) = children[leaf]
                {
                    leaf = next;
                }
                if self.variables[leaf].failed || self.variables[leaf].reported {
                    continue;
                }
                let VariableKind::List { name, .. } = self.variables[leaf].kind else {
                    continue;
                };
                if let Some(name) = name {
                    messages.push((name.range(), Some(name)));
                } else {
                    messages.extend(origins[leaf].iter().cloned().map(|place| (place, None)));
                }
            }
        }
        messages.sort_by_key(|(place, _)| place.start);
        messages.dedup_by(|(a, _), (b, _)| a == b);
        let unresolved = !messages.is_empty();
        checked
            .diagnostics
            .extend(messages.into_iter().map(|(place, name)| {
                Diagnostic::error(
                    "M2007",
                    name.map_or_else(
                        || "Cannot infer the element type of this list".to_owned(),
                        |name| format!("Cannot infer the element type of {}", name.text()),
                    ),
                )
                .at(Span::new(source, place))
                .with_help("Add an element type annotation, such as list[int].")
            }));
        self.final_modules = later;
        unresolved
    }
}

impl Variable<'_> {
    fn known(&self, pending: Pending) -> Option<&ValueType> {
        if self.failed {
            return None;
        }
        match &self.kind {
            VariableKind::List { evidence, .. } => Some(evidence.as_ref()?.projected(pending)),
            VariableKind::Operation(ty) => ty.as_ref()?.as_ref().ok(),
        }
    }
}

pub(super) fn fits_integer_literal(node: Node<'_>, ty: &ValueType) -> bool {
    integer_type(builtin_name(ty)).is_some()
        && Number::from_literal(node)
            .is_some_and(|number| number.fits(builtin_name(ty)) == Some(true))
}
