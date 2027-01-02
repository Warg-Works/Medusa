//! Resolve empty-list types and the operations waiting for their elements.

use crate::types::{TypeNames, ValueType, builtin_name};
use crate::{
    Checked,
    numbers::{Number, integer_type},
    states::{CheckResult, Failure, Stop, TypeState},
};
use report::{Diagnostic, Source, Span};
use std::{
    collections::{HashMap, HashSet, VecDeque},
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
    failure: Option<Failure>,
    reported: bool,
    later: Option<&'static str>,
    shape: Option<Shape>,
    element_shape: Option<Pending>,
    waiting: Vec<Ready<'a>>,
    uses: Vec<EvidenceUse>,
}

/// An item supplied by a use, ordered before its deferred check can run.
struct EvidenceUse {
    order: usize,
    site: Range<u32>,
    answer: Option<(ValueType, Range<u32>)>,
}

/// Parts of an open value. Item and dictionary shapes say whether their peers agree.
#[derive(Clone)]
pub(super) enum Shape {
    Value(TypeState),
    Tuple(Vec<TypeState>),
    Items(&'static str, Vec<TypeState>, bool),
    Dict(ValueType, TypeState, bool),
    Generator(TypeState),
    Slice(TypeState, Pending),
    DictionaryKey(Pending),
    DictionaryLiteral,
}

impl Shape {
    fn parts(&self) -> &[TypeState] {
        match self {
            Self::Tuple(parts) | Self::Items(_, parts, _) => parts,
            Self::Value(value)
            | Self::Dict(_, value, _)
            | Self::Generator(value)
            | Self::Slice(value, _) => std::slice::from_ref(value),
            Self::DictionaryKey(_) | Self::DictionaryLiteral => &[],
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
    Collection {
        kind: OpenItems,
        origin: Range<u32>,
        name: Option<Token<'a>>,
        evidence: Option<Evidence>,
        waiting: bool,
    },
    Operation(Option<CheckResult>),
}

/// A comprehension with no item of its own to decide one or both type parts.
#[derive(Clone, Copy)]
pub(super) enum OpenItems {
    Set,
    Generator,
    Dictionary(Option<ValueType>, Option<ValueType>),
}

impl OpenItems {
    fn diagnostic(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Set => (
                "element",
                "this set",
                "Add an element type annotation, such as set[int].",
            ),
            Self::Generator => (
                "element",
                "this generator",
                "Replace the item expression with one that can produce a value.",
            ),
            Self::Dictionary(None, _) => (
                "key",
                "this dictionary",
                "Write the key type first, as in dict[str, int] for string keys.",
            ),
            Self::Dictionary(Some(_), _) => (
                "value",
                "this dictionary",
                "Write the value type second, as in dict[str, int] for integer values.",
            ),
        }
    }
}

/// An element's type, its interned collection type and the first evidence for it.
#[derive(Clone)]
pub(super) struct Evidence {
    element: ValueType,
    collection: ValueType,
    place: Range<u32>,
}

impl Evidence {
    fn projected(&self, pending: Pending) -> &ValueType {
        if pending.element {
            &self.element
        } else {
            &self.collection
        }
    }
}

/// Work to revisit when one input either settles or fails.
#[derive(Clone)]
pub(super) enum Ready<'a> {
    Append {
        receiver: Pending,
        argument: Pending,
        site: Node<'a>,
    },
    Evidence {
        receiver: Pending,
        argument: Pending,
        site: Range<u32>,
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
    findings: Findings,
    write_inputs: HashMap<Range<u32>, Pending>,
    aliases: HashMap<Range<u32>, Pending>,
    next_use: usize,
    dictionary_keys: HashMap<Pending, Pending>,
}

/// Inferred literal types and the evidence consulted by writes on the next walk.
#[derive(Clone, Default)]
pub(super) struct Findings {
    literals: HashMap<(u32, u32), Evidence>,
    writes: HashMap<Range<u32>, Range<u32>>,
}

impl<'a, 'b> Inference<'a, 'b> {
    pub(super) fn new(types: &'b TypeNames<'a>, findings: Findings) -> Self {
        Self {
            types,
            variables: Vec::new(),
            ready: VecDeque::new(),
            final_modules: Vec::new(),
            findings,
            write_inputs: HashMap::new(),
            aliases: HashMap::new(),
            next_use: 0,
            dictionary_keys: HashMap::new(),
        }
    }

    pub(super) fn findings(&self) -> Option<Findings> {
        let mut found = self.findings.clone();
        for (index, var) in self.variables.iter().enumerate() {
            let origin = match &var.kind {
                VariableKind::List {
                    origin: Some(origin),
                    ..
                }
                | VariableKind::Collection { origin, .. } => origin,
                _ => continue,
            };
            let root = self.root(Pending {
                index,
                element: false,
                reads_items: false,
            });
            let var = &self.variables[root.index];
            let evidence = match &var.kind {
                VariableKind::List { evidence, .. }
                | VariableKind::Collection {
                    evidence,
                    waiting: false,
                    ..
                } => evidence,
                _ => continue,
            };
            if let Some(evidence) = evidence {
                found
                    .literals
                    .entry((origin.start, origin.end))
                    .or_insert_with(|| evidence.clone());
            }
        }
        for (site, &input) in &self.write_inputs {
            if !found.writes.contains_key(site)
                && let Some(evidence) = self.nested_evidence_place(input)
            {
                found.writes.insert(site.clone(), evidence);
            }
        }
        (found.literals.len() != self.findings.literals.len()).then_some(found)
    }

    pub(super) fn write_to(&mut self, site: Range<u32>, input: Pending) {
        self.write_inputs.insert(site, input);
    }

    pub(super) fn receiver_place(&self, site: Range<u32>) -> Option<Range<u32>> {
        self.findings.writes.get(&site).cloned()
    }

    pub(super) fn alias(&mut self, site: Range<u32>, input: Pending) {
        self.aliases.insert(site, input);
    }

    pub(super) fn alias_at(&self, site: Range<u32>) -> Option<Pending> {
        self.aliases.get(&site).copied()
    }

    pub(super) fn list_literal(&mut self, node: Node<'_>) -> Pending {
        self.list_variable(Some(node.range()))
    }

    pub(super) fn open_collection(&mut self, kind: OpenItems, node: Node<'_>) -> Pending {
        let origin = node.range();
        let evidence = self
            .findings
            .literals
            .get(&(origin.start, origin.end))
            .cloned();
        let kind = if let (OpenItems::Dictionary(..), Some(evidence)) = (kind, &evidence)
            && let Some((key, value)) = self.types.dictionary_parts(&evidence.collection)
        {
            OpenItems::Dictionary(Some(key), Some(value))
        } else {
            kind
        };
        self.variable(VariableKind::Collection {
            kind,
            origin,
            name: None,
            evidence,
            waiting: false,
        })
    }

    pub(super) fn wait_for_dictionary_part(&mut self, input: Pending) {
        if let VariableKind::Collection { waiting, .. } = &mut self.variables[input.index].kind {
            *waiting = true;
        }
    }

    pub(super) fn dictionary_contract(&self, input: Pending) -> Option<(ValueType, ValueType)> {
        let VariableKind::Collection { evidence, .. } = &self.variables[input.index].kind else {
            return None;
        };
        self.types.dictionary_parts(&evidence.as_ref()?.collection)
    }

    pub(super) fn settle_dictionary_part(
        &mut self,
        input: Pending,
        is_key: bool,
        answer: CheckResult,
        place: Range<u32>,
    ) {
        let Ok(ty) = answer else {
            self.publish_dictionary_key(input, answer);
            self.variables[input.index].kind = VariableKind::Operation(None);
            self.resolve_check(input, answer);
            return;
        };
        let VariableKind::Collection {
            kind: OpenItems::Dictionary(key, value),
            waiting,
            evidence,
            ..
        } = &mut self.variables[input.index].kind
        else {
            return;
        };
        *waiting = false;
        *evidence = None;
        if is_key {
            *key = Some(ty);
        } else {
            *value = Some(ty);
        }
        let value = *value;
        if is_key {
            self.publish_dictionary_key(input, Ok(ty));
        }
        if let Some(value) = value {
            self.give_collection_element(input, value, place);
        }
    }

    pub(super) fn collection_kind(&self, input: Pending) -> Option<OpenItems> {
        let input = self.root(input);
        match self.variables[input.index].kind {
            VariableKind::Collection { kind, .. } if !input.element => Some(kind),
            _ => None,
        }
    }

    /// The result is a separate value, but there is only one element type to solve.
    pub(super) fn list_reader(&mut self, mut source: Pending) -> Option<Pending> {
        while let Some(Shape::Slice(_, input)) = self.shape(source) {
            source = *input;
        }
        let list = self.list(source).filter(|&list| self.is_open_list(list))?;
        let reader = self.list_variable(None);
        self.unify_lists(list, reader).then_some(Pending {
            reads_items: true,
            ..reader
        })
    }

    fn list_variable(&mut self, origin: Option<Range<u32>>) -> Pending {
        let evidence = origin
            .as_ref()
            .and_then(|range| self.findings.literals.get(&(range.start, range.end)))
            .cloned();
        self.variable(VariableKind::List {
            name: None,
            origin,
            evidence,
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

    /// These forms have a length before any of their items have a type.
    pub(super) fn has_length(&self, pending: Pending) -> bool {
        self.list(pending).is_some()
            || matches!(
                self.collection_kind(pending),
                Some(OpenItems::Set | OpenItems::Dictionary(..))
            )
            || matches!(
                self.shape(pending),
                Some(
                    Shape::Tuple(_)
                        | Shape::Items("list" | "set", ..)
                        | Shape::Slice(..)
                        | Shape::Dict(..)
                        | Shape::DictionaryLiteral
                )
            )
    }

    pub(super) fn element_shape(&self, pending: Pending) -> Option<Pending> {
        self.variables[self.list(pending)?.index].element_shape
    }

    /// The element whose structure is already tracked independently of this list.
    pub(super) fn stored_element(&self, pending: Pending) -> Option<Pending> {
        let list = self.list(pending)?;
        self.nested(list).or_else(|| self.element_shape(list))
    }

    /// Type parts whose open variables can explain why this value is still open.
    fn open_parts(&self, pending: Pending) -> impl Iterator<Item = Pending> + '_ {
        self.stored_element(pending).into_iter().chain(
            self.shape(pending)
                .into_iter()
                .flat_map(Shape::parts)
                .filter_map(|part| match part {
                    TypeState::Open(input) => Some(*input),
                    _ => None,
                }),
        )
    }

    fn variable(&mut self, kind: VariableKind<'a>) -> Pending {
        let index = self.variables.len();
        self.variables.push(Variable {
            kind,
            parent: index,
            size: 1,
            failure: None,
            reported: false,
            later: None,
            shape: None,
            element_shape: None,
            waiting: Vec::new(),
            uses: Vec::new(),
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
            } else if let VariableKind::Collection { name: label, .. } =
                &mut self.variables[pending.index].kind
            {
                if label.is_none_or(|earlier| name.range().start < earlier.range().start) {
                    *label = Some(name);
                }
            } else if let Some(shape) = self.shape(pending) {
                work.extend(shape.parts().iter().filter_map(|state| match state {
                    TypeState::Open(input) => Some(*input),
                    _ => None,
                }));
            }
        }
    }

    pub(super) fn list_may_need(&mut self, pending: Pending, module: &'static str) {
        if let Some(owner) = self
            .list(pending)
            .or_else(|| self.collection_kind(pending).map(|_| self.root(pending)))
        {
            self.variables[owner.index].later.get_or_insert(module);
        }
    }

    pub(super) fn known(&self, pending: Pending) -> Option<ValueType> {
        let pending = self.root(pending);
        self.variables[pending.index].known(pending).cloned()
    }

    pub(super) fn failed(&self, pending: Pending) -> bool {
        self.failure(pending).is_some()
    }

    pub(super) fn failure(&self, pending: Pending) -> Option<Failure> {
        self.variables[self.root(pending).index].failure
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
        if matches!(
            self.collection_kind(pending),
            Some(OpenItems::Set | OpenItems::Generator)
        ) {
            return Some(Pending {
                element: true,
                reads_items: true,
                ..pending
            });
        }
        if let Some(Shape::Slice(TypeState::Open(item), _)) = self.shape(pending) {
            return Some(*item);
        }
        self.stored_element(pending).or_else(|| {
            self.element(Pending {
                reads_items: true,
                ..pending
            })
        })
    }

    pub(super) fn contextual_element_owner(&self, pending: Pending) -> Option<Pending> {
        if !pending.reads_items || !pending.element {
            return None;
        }
        let owner = Pending {
            element: false,
            ..self.root(pending)
        };
        self.collection_kind(owner)
            .map(|_| owner)
            .or_else(|| self.element_owner(pending))
    }

    pub(super) fn dictionary_slot(
        &mut self,
        pending: Pending,
        index: ValueType,
        place: Range<u32>,
    ) -> Option<Pending> {
        self.give_dictionary_key(pending, index, place);
        let OpenItems::Dictionary(Some(key), _) = self.collection_kind(pending)? else {
            return None;
        };
        self.types.same(key, index).then_some(Pending {
            element: true,
            reads_items: true,
            ..pending
        })
    }

    pub(super) fn read_dictionary_key(&mut self, input: Pending) -> Option<TypeState> {
        if let Some(Shape::Dict(key, _, true)) = self.shape(input) {
            return Some(TypeState::Known(*key));
        }
        let OpenItems::Dictionary(key, _) = self.collection_kind(input)? else {
            return None;
        };
        if let Some(key) = key {
            return Some(TypeState::Known(key));
        }
        Some(TypeState::Open(self.dictionary_key(input)))
    }

    fn dictionary_key(&mut self, input: Pending) -> Pending {
        let owner = self.root(input);
        if let Some(&slot) = self.dictionary_keys.get(&owner) {
            slot
        } else {
            let slot = self.operation();
            self.remember_shape(slot, Shape::DictionaryKey(owner));
            self.dictionary_keys.insert(owner, slot);
            slot
        }
    }

    pub(super) fn give_dictionary_key(
        &mut self,
        owner: Pending,
        key: ValueType,
        place: Range<u32>,
    ) {
        if let Some(OpenItems::Dictionary(None, _)) = self.collection_kind(owner) {
            let slot = self.dictionary_key(owner);
            self.record_use(slot, place, Some(key));
        }
    }

    pub(super) fn wait_for_dictionary_key(
        &mut self,
        owner: Pending,
        index: Pending,
        place: Range<u32>,
    ) {
        if let Some(OpenItems::Dictionary(None, _)) = self.collection_kind(owner) {
            let slot = self.dictionary_key(owner);
            self.wait_for_evidence(slot, index, place);
        }
    }

    fn set_dictionary_key(
        &mut self,
        owner: Pending,
        key: ValueType,
        value: Option<ValueType>,
        place: Range<u32>,
    ) {
        let owner = self.root(owner);
        let VariableKind::Collection { kind, .. } = &mut self.variables[owner.index].kind else {
            return;
        };
        *kind = OpenItems::Dictionary(Some(key), value);
        self.publish_dictionary_key(owner, Ok(key));
        if let Some(value) = value {
            self.give_collection_element(owner, value, place);
        }
    }

    fn publish_dictionary_key(&mut self, owner: Pending, answer: CheckResult) {
        if let Some(slot) = self.dictionary_keys.remove(&owner) {
            self.resolve_check(slot, answer);
        }
    }

    /// Writes can supply the value type of a dictionary, not its key type.
    pub(super) fn dictionary_value_owner(&self, pending: Pending) -> Option<Pending> {
        if !pending.element {
            return None;
        }
        let owner = self.root(Pending {
            element: false,
            ..pending
        });
        matches!(self.collection_kind(owner), Some(OpenItems::Dictionary(..))).then_some(owner)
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
            _ => None,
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
            let uses = std::mem::take(&mut other.uses);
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
            root.uses.extend(uses);
            root.uses.sort_by_key(|entry| entry.order);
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

    fn evidence_place(&self, pending: Pending) -> Option<Range<u32>> {
        let pending = self.root(pending);
        match &self.variables[pending.index].kind {
            VariableKind::List { evidence, .. } => {
                evidence.as_ref().map(|evidence| evidence.place.clone())
            }
            VariableKind::Collection { evidence, .. } => Some(evidence.as_ref()?.place.clone()),
            VariableKind::Operation(_) => None,
        }
    }

    fn nested_evidence_place(&self, input: Pending) -> Option<Range<u32>> {
        let mut pending = vec![input];
        let mut seen = HashSet::new();
        let mut first: Option<Range<u32>> = None;
        while let Some(input) = pending.pop() {
            if !seen.insert(self.root(input)) {
                continue;
            }
            let mut parts = self.open_parts(input).peekable();
            if parts.peek().is_none()
                && let Some(place) = self.evidence_place(input)
                && first
                    .as_ref()
                    .is_none_or(|earlier| place.start < earlier.start)
            {
                first = Some(place);
            }
            pending.extend(parts);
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
                        } else if let VariableKind::Collection { kind, waiting, .. } =
                            self.variables[input.index].kind
                        {
                            if waiting {
                                return None;
                            }
                            let ty = if input.element {
                                hole
                            } else {
                                match kind {
                                    OpenItems::Set => self.types.apply("set", [hole]),
                                    OpenItems::Generator => self.types.apply("generator", [hole]),
                                    OpenItems::Dictionary(key, value) => self
                                        .types
                                        .dictionary(key.unwrap_or(hole), value.unwrap_or(hole)),
                                }
                            };
                            active.remove(&input);
                            built.insert(input, ty);
                            types.push(ty);
                        } else if let Some(shape) = self.shape(input) {
                            let build = match shape {
                                Shape::Tuple(parts) => Part::Build(input, "tuple", parts.len()),
                                Shape::Items(head, _, true) => Part::Build(input, head, 1),
                                Shape::Dict(key, _, true) => Part::Dictionary(input, *key),
                                Shape::Items(_, _, false) | Shape::Dict(_, _, false) => {
                                    return None;
                                }
                                Shape::Generator(_) => Part::Build(input, "generator", 1),
                                Shape::Slice(..) => Part::Build(input, "slice", 1),
                                Shape::Value(_) => Part::Build(input, "", 1),
                                Shape::DictionaryKey(_) | Shape::DictionaryLiteral => return None,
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

    /// A nested list has a form even while its innermost item is open.
    pub(super) fn has_form(&self, input: Pending) -> bool {
        self.list(input)
            .is_some_and(|list| self.nested(list).is_some())
            || self.partial_type(input).is_some()
    }

    pub(super) fn same_known_type(&self, a: ValueType, b: ValueType) -> bool {
        self.types.same(a, b)
    }

    /// Queue a concrete item contract at the list whose element it decides.
    pub(super) fn supply_element(
        &mut self,
        pending: Pending,
        mut element: ValueType,
        place: Range<u32>,
    ) {
        let pending = self.root(pending);
        if self.collection_kind(pending).is_some() {
            self.record_use(pending, place, Some(element));
            return;
        }
        let Some(mut list) = self.list(pending) else {
            return;
        };
        while self.is_open_list(list) {
            match self.nested(list) {
                Some(child) if self.known(child).is_none() => {
                    let Some(inner) = self.types.list_element(&element) else {
                        return;
                    };
                    list = child;
                    element = inner;
                }
                _ => {
                    self.record_use(list, place, Some(element));
                    return;
                }
            }
        }
    }

    pub(super) fn give_collection_context(
        &mut self,
        pending: Pending,
        ty: ValueType,
        place: Range<u32>,
    ) {
        let element = match self.collection_kind(pending) {
            Some(OpenItems::Set) => self.types.applied_part(&ty, "set", 0),
            Some(OpenItems::Generator) => self.types.applied_part(&ty, "generator", 0),
            Some(OpenItems::Dictionary(key, value)) => {
                let Some((want_key, want_value)) = self.types.dictionary_parts(&ty) else {
                    return;
                };
                if key.is_some_and(|ty| !self.types.same(ty, want_key))
                    || value.is_some_and(|ty| !self.types.same(ty, want_value))
                {
                    return;
                }
                self.give_dictionary_key(pending, want_key, place.clone());
                Some(want_value)
            }
            None => None,
        };
        if let Some(element) = element {
            self.supply_element(pending, element, place);
        }
    }

    fn give_collection_element(&mut self, pending: Pending, element: ValueType, place: Range<u32>) {
        let pending = self.root(pending);
        let var = &mut self.variables[pending.index];
        let VariableKind::Collection {
            kind,
            evidence,
            waiting,
            ..
        } = &mut var.kind
        else {
            return;
        };
        if var.failure.is_some() || evidence.is_some() {
            return;
        }
        let collection = match *kind {
            OpenItems::Set => self.types.apply("set", [element]),
            OpenItems::Generator => self.types.apply("generator", [element]),
            OpenItems::Dictionary(Some(key), _) => {
                *kind = OpenItems::Dictionary(Some(key), Some(element));
                self.types.dictionary(key, element)
            }
            OpenItems::Dictionary(None, _) => {
                *kind = OpenItems::Dictionary(None, Some(element));
                return;
            }
        };
        *evidence = Some(Evidence {
            element,
            collection,
            place,
        });
        if !*waiting {
            self.release(pending);
        }
    }

    fn set_list_evidence(&mut self, pending: Pending, element: ValueType, place: Range<u32>) {
        let var = &mut self.variables[pending.index];
        let VariableKind::List { evidence, .. } = &mut var.kind else {
            unreachable!("an open list has an element");
        };
        if evidence.is_some() || var.failure.is_some() {
            return;
        }
        *evidence = Some(Evidence {
            collection: self.types.list(element),
            element,
            place,
        });
        self.release(pending);
    }

    fn record_use(&mut self, receiver: Pending, site: Range<u32>, ty: Option<ValueType>) {
        let entry = &mut self.variables[receiver.index].uses;
        if let Some(use_at) = entry.iter_mut().find(|entry| entry.site == site) {
            use_at.answer = ty.map(|ty| (ty, site));
        } else {
            self.next_use += 1;
            entry.push(EvidenceUse {
                order: self.next_use,
                site: site.clone(),
                answer: ty.map(|ty| (ty, site)),
            });
        }
        self.decide_use(receiver);
    }

    fn skip_one(&mut self, receiver: Pending, site: &Range<u32>) {
        self.variables[receiver.index]
            .uses
            .retain(|entry| entry.site != *site);
        self.decide_use(receiver);
    }

    pub(super) fn skip_use(&mut self, receiver: Pending, site: Range<u32>) {
        let receiver = self.root(receiver);
        for hole in self.evidence_holes(receiver) {
            if hole != receiver {
                self.skip_one(hole, &site);
            }
        }
        self.skip_one(receiver, &site);
    }

    pub(super) fn skip_unanswered(&mut self, receiver: Pending, site: Range<u32>) {
        for hole in self.evidence_holes(receiver) {
            let uses = &mut self.variables[hole.index].uses;
            uses.retain(|entry| entry.site != site || entry.answer.is_some());
            self.decide_use(hole);
        }
    }

    fn decide_use(&mut self, receiver: Pending) {
        let Some((ty, place)) = self.variables[receiver.index]
            .uses
            .first()
            .and_then(|entry| entry.answer.clone())
        else {
            return;
        };
        self.set_evidence(receiver, ty, place);
    }

    fn set_evidence(&mut self, receiver: Pending, ty: ValueType, place: Range<u32>) {
        if let Some(Shape::DictionaryKey(owner)) = self.shape(receiver)
            && let Some(OpenItems::Dictionary(None, value)) = self.collection_kind(*owner)
        {
            self.set_dictionary_key(*owner, ty, value, place);
        } else if self.collection_kind(receiver).is_some() {
            self.give_collection_element(receiver, ty, place);
        } else if self.list(receiver).is_some() {
            self.set_list_evidence(receiver, ty, place);
        }
    }

    /// When an earlier use still cannot answer, try the next available evidence.
    pub(super) fn finish_uses(&mut self) -> bool {
        let mut found = false;
        for index in 0..self.variables.len() {
            let pending = Pending {
                index,
                element: false,
                reads_items: false,
            };
            let var = &self.variables[index];
            if var.parent != index || var.failure.is_some() || self.known(pending).is_some() {
                continue;
            }
            if let Some((ty, place)) = var.uses.iter().find_map(|entry| entry.answer.clone()) {
                self.variables[index].uses.clear();
                self.set_evidence(pending, ty, place);
                found = true;
            }
        }
        found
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
    pub(super) fn abandon_anonymous_list(&mut self, pending: Pending, cause: Failure) {
        let mut work = vec![pending];
        let mut seen = HashSet::new();
        while let Some(input) = work.pop() {
            let input = self.root(Pending {
                element: false,
                ..input
            });
            if !seen.insert(input) || self.known(input).is_some() || self.failed(input) {
                continue;
            }
            if self.variables[input.index].name().is_some() {
                continue;
            }
            work.extend(self.open_parts(input));
            let var = &mut self.variables[input.index];
            if !var.reported && !matches!(var.kind, VariableKind::Operation(_)) {
                var.failure = Some(cause);
                self.release(input);
            }
        }
    }

    pub(super) fn depend(&mut self, receiver: Pending, argument: Pending, site: Node<'a>) {
        if self.element(receiver).is_some() || self.collection_kind(receiver).is_some() {
            let receiver = self.root(receiver);
            let nested = self.nested(receiver);
            if (self.shape(argument).is_some() || self.collection_kind(argument).is_some())
                && nested.is_none()
                && let Some(list) = self.list(receiver)
            {
                self.variables[list.index]
                    .element_shape
                    .get_or_insert(argument);
            }
            if self.known(receiver).is_none() {
                if nested.is_none() {
                    self.record_use(receiver, site.range(), None);
                } else if !nested.is_some_and(|child| self.same_type(child, argument)) {
                    for hole in self.evidence_holes(receiver) {
                        self.record_use(hole, site.range(), None);
                    }
                }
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

    /// Empty collection parts whose own evidence might be supplied by this use.
    fn evidence_holes(&self, receiver: Pending) -> Vec<Pending> {
        let mut holes = Vec::new();
        let mut work = vec![receiver];
        let mut seen = HashSet::new();
        while let Some(input) = work.pop() {
            let input = self.root(input);
            if !seen.insert(input) || self.known(input).is_some() || self.failed(input) {
                continue;
            }
            if let Some(list) = self.list(input) {
                if let Some(child) = self.nested(list) {
                    work.push(child);
                } else {
                    holes.push(list);
                }
            } else if self.collection_kind(input).is_some()
                || matches!(self.shape(input), Some(Shape::DictionaryKey(_)))
            {
                holes.push(input);
            } else if let Some(shape) = self.shape(input) {
                work.extend(shape.parts().iter().filter_map(|part| match part {
                    TypeState::Open(part) => Some(*part),
                    _ => None,
                }));
            }
        }
        holes
    }

    /// A use of a whole open value reserves its turn before its source type is known.
    pub(super) fn wait_for_evidence(
        &mut self,
        receiver: Pending,
        argument: Pending,
        place: Range<u32>,
    ) {
        let holes = self.evidence_holes(receiver);
        if holes.is_empty() {
            return;
        }
        for hole in holes {
            self.record_use(hole, place.clone(), None);
        }
        self.wait_for(
            argument,
            Ready::Evidence {
                receiver,
                argument,
                site: place,
            },
        );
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
            var.failure = match answer {
                Err(Stop::Failed(cause)) => Some(cause),
                _ => None,
            };
            *result = Some(answer);
            self.release(pending);
        }
    }

    pub(super) fn constrain(
        &mut self,
        pending: Pending,
        evidence: Node<'_>,
        ty: Option<ValueType>,
        failure: Option<Failure>,
        source: &Arc<Source>,
        checked: &mut Checked,
    ) {
        let pending = self.root(pending);
        if self.collection_kind(pending).is_some() {
            if let Some(ty) = ty.filter(|_| failure.is_none()) {
                self.supply_element(pending, ty, evidence.range());
            } else {
                self.skip_use(pending, evidence.range());
            }
            return;
        }
        let Some(pending) = self.list(pending) else {
            return;
        };
        let child = self.nested(pending);
        let wrong_shape = ty
            .as_ref()
            .zip(child.and_then(|nested| self.partial_type(nested)))
            .is_some_and(|(ty, shape)| !self.types.parts_can_match(*ty, shape));
        let var = &mut self.variables[pending.index];
        if var.failure.is_some() {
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
        if failure.is_some() {
            var.reported = true;
            self.skip_use(pending, evidence.range());
            return;
        }
        let Some(ty) = ty else {
            self.skip_use(pending, evidence.range());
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
            var.failure = Some(crate::states::report_error(
                checked,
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
            ));
            if let Some(child) = child {
                // The related span already explains the unresolved nesting.
                self.report_type_error(child);
            }
            self.release(pending);
        } else {
            self.supply_element(pending, ty, evidence.range());
        }
    }

    /// The earliest binding that explains each unresolved part.
    fn unresolved_names(&self) -> Vec<Option<Token<'a>>> {
        let mut names = Vec::new();
        for (index, var) in self.variables.iter().enumerate() {
            if index == var.parent
                && let Some(name) = var.name()
            {
                names.push((index, name));
            }
        }
        names.sort_by_key(|&(_, name)| name.range().start);
        let mut labels = vec![None; self.variables.len()];
        let mut parts = Vec::new();
        for (index, name) in names {
            parts.push(Pending {
                index,
                element: false,
                reads_items: false,
            });
            while let Some(part) = parts.pop() {
                let part = self.root(Pending {
                    element: false,
                    ..part
                });
                if labels[part.index].is_none() && !self.failed(part) && self.known(part).is_none()
                {
                    labels[part.index] = Some(name);
                    parts.extend(self.open_parts(part));
                }
            }
        }
        labels
    }

    /// Edges from an open input to the values and checks waiting for it.
    fn waiting_edges(&self) -> Vec<Vec<usize>> {
        let mut edges = vec![Vec::new(); self.variables.len()];
        for (index, var) in self.variables.iter().enumerate() {
            if var.parent != index || var.failure.is_some() {
                continue;
            }
            for action in &var.waiting {
                let dependent = match action {
                    Ready::Append { receiver, .. } | Ready::Evidence { receiver, .. } => *receiver,
                    Ready::Operation { output, .. } => *output,
                };
                let dependent = self.root(dependent);
                if self.known(dependent).is_none()
                    && !self.failed(dependent)
                    && self.stopped(dependent).is_none()
                {
                    edges[index].push(dependent.index);
                }
            }
        }
        edges
    }

    pub(super) fn publish(&mut self, source: &Arc<Source>, checked: &mut Checked) -> bool {
        let mut parents = vec![Vec::new(); self.variables.len()];
        let mut children = vec![None; self.variables.len()];
        let mut later = vec![None; self.variables.len()];
        let mut work = VecDeque::new();
        let waiting = self.waiting_edges();
        for (index, var) in self.variables.iter().enumerate() {
            if index != var.parent || var.failure.is_some() {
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
            for next in parents[index]
                .iter()
                .copied()
                .chain(children[index])
                .chain(waiting[index].iter().copied())
            {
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
        let labels = self.unresolved_names();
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
        // A dependency cycle has no leaf. Explain it once at its first unresolved value.
        let mut in_cycle = vec![false; self.variables.len()];
        for cycle in waiting_cycles(&waiting, &later) {
            for &index in &cycle {
                in_cycle[index] = true;
            }
            if cycle.iter().any(|&index| self.variables[index].reported) {
                continue;
            }
            let first = cycle
                .into_iter()
                .filter_map(|index| {
                    let name = labels[index];
                    let (origin, kind) = match &self.variables[index].kind {
                        VariableKind::List { .. } => {
                            (origins[index].iter().min_by_key(|at| at.start), None)
                        }
                        VariableKind::Collection { origin, kind, .. } => {
                            (Some(origin), Some(*kind))
                        }
                        _ => return None,
                    };
                    let place = name.map(|name| name.range()).or_else(|| origin.cloned())?;
                    Some((place, name, kind))
                })
                .min_by_key(|(place, ..)| place.start);
            messages.extend(first);
        }
        // A list waiting on another part has no independent hole to report.
        for (index, var) in self.variables.iter().enumerate() {
            if in_cycle[index] {
                continue;
            }
            if index == var.parent
                && var.failure.is_none()
                && !var.reported
                && later[index].is_none()
                && children[index].is_none()
                && var.element_shape.is_none()
                && let VariableKind::List { evidence: None, .. } = var.kind
            {
                if let Some(name) = labels[index] {
                    messages.push((name.range(), Some(name), None));
                } else {
                    messages.extend(
                        origins[index]
                            .iter()
                            .cloned()
                            .map(|place| (place, None, None)),
                    );
                }
            }
            if var.failure.is_none()
                && !var.reported
                && later[index].is_none()
                && let VariableKind::Collection {
                    kind,
                    ref origin,
                    evidence: None,
                    waiting: false,
                    ..
                } = var.kind
            {
                let name = labels[index];
                messages.push((
                    name.map_or_else(|| origin.clone(), |token| token.range()),
                    name,
                    Some(kind),
                ));
            }
        }
        messages.sort_by_key(|(place, ..)| place.start);
        messages.dedup_by(|(a, ..), (b, ..)| a == b);
        let unresolved = !messages.is_empty();
        checked
            .diagnostics
            .extend(messages.into_iter().map(|(place, name, kind)| {
                let (part, label, help) = kind.map_or(
                    (
                        "element",
                        "this list",
                        "Add an element type annotation, such as list[int].",
                    ),
                    OpenItems::diagnostic,
                );
                Diagnostic::error(
                    "M2007",
                    format!(
                        "Cannot infer the {part} type of {}",
                        name.map_or(label, |name| name.text())
                    ),
                )
                .at(Span::new(source, place))
                .with_help(help)
            }));
        self.final_modules = later;
        unresolved
    }
}

/// Find strongly connected groups without recursing through the source's dependency chain.
fn waiting_cycles(edges: &[Vec<usize>], later: &[Option<&str>]) -> Vec<Vec<usize>> {
    let mut reverse = vec![Vec::new(); edges.len()];
    let mut seen: Vec<_> = later.iter().map(Option::is_some).collect();
    for (from, next) in edges.iter().enumerate() {
        for &to in next {
            reverse[to].push(from);
        }
    }
    let mut order = Vec::new();
    let mut work = Vec::new();
    for root in 0..edges.len() {
        if seen[root] || edges[root].is_empty() {
            continue;
        }
        work.push((root, false));
        while let Some((node, finished)) = work.pop() {
            if finished {
                order.push(node);
            } else if !std::mem::replace(&mut seen[node], true) {
                work.push((node, true));
                work.extend(edges[node].iter().map(|&next| (next, false)));
            }
        }
    }
    for node in &order {
        seen[*node] = false;
    }
    let mut cycles = Vec::new();
    let mut group = Vec::new();
    let mut visit = Vec::new();
    for root in order.into_iter().rev() {
        visit.push(root);
        while let Some(node) = visit.pop() {
            if !std::mem::replace(&mut seen[node], true) {
                group.push(node);
                visit.extend(reverse[node].iter().copied());
            }
        }
        if group.len() > 1 || (group.len() == 1 && edges[root].contains(&root)) {
            cycles.push(std::mem::take(&mut group));
        }
        group.clear();
    }
    cycles
}

impl<'a> Variable<'a> {
    fn name(&self) -> Option<Token<'a>> {
        match self.kind {
            VariableKind::List { name, .. } | VariableKind::Collection { name, .. } => name,
            VariableKind::Operation(_) => None,
        }
    }

    fn known(&self, pending: Pending) -> Option<&ValueType> {
        if self.failure.is_some() {
            return None;
        }
        match &self.kind {
            VariableKind::List { evidence, .. }
            | VariableKind::Collection {
                evidence,
                waiting: false,
                ..
            } => Some(evidence.as_ref()?.projected(pending)),
            VariableKind::Collection { waiting: true, .. } => None,
            VariableKind::Operation(ty) => ty.as_ref()?.as_ref().ok(),
        }
    }
}

pub(super) fn fits_integer_literal(node: Node<'_>, ty: &ValueType) -> bool {
    integer_type(builtin_name(ty)).is_some()
        && Number::from_literal(node)
            .is_some_and(|number| number.fits(builtin_name(ty)) == Some(true))
}
