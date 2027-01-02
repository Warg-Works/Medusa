//! Classify what each typed expression does to storage, at its graph position.

use super::{
    Body, argument_value, child,
    context::{assignment, function_values},
    declaration_name,
    indexing::as_range,
    methods,
    moves::cleanup::CleanupType,
    nodes,
    readiness::Dependency,
    tokens, words,
};
use crate::{Undecided, scalar::Known, states::TypeState, types::ValueType};
use std::fmt::Write;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};
use syntax::{Element, Node, NodeKind, Token};

mod copying;
pub(super) mod handover;
mod lending;
mod origins;
use copying::Copying;
pub(super) use copying::check_copy_contracts;
use lending::ChangeKind;
use origins::{Origin, Root};

/// One use of a storage place and the declaration that owns its identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    pub range: Range<u32>,
    pub variable: Range<u32>,
    /// Storage name with tuple indices measured from the start.
    pub place: String,
    pub kind: &'static str,
}

impl Access {
    pub(super) fn projection(&self) -> &str {
        self.place
            .find(['.', '['])
            .map_or("", |at| &self.place[at..])
    }
}

/// Source facts for explaining where a move happened and how to avoid it.
#[derive(Clone)]
pub(super) enum Note {
    Generator,
    ExplicitCopy,
    CopyInto {
        statement: Range<u32>,
        local: Option<Range<u32>>,
    },
    Call(Range<u32>),
    InvokeOnce(Arc<str>),
    UnpackWhole(usize),
    Target {
        statement: Range<u32>,
        value: Range<u32>,
    },
    Destructor {
        declaration: Range<u32>,
        owner: Range<u32>,
        spelling: Option<String>,
    },
}

/// What the enclosing form does with a value; an address alone does not read it.
#[derive(Clone, Copy)]
pub(super) enum Use {
    Read,
    Take,
    Unpack,
    Move,
    Copy,
    Change,
    Iterate,
    Inferred,
    InvokeOnce(ValueType),
    Address { store: bool },
    Update,
}

impl Use {
    pub(super) fn method(access: methods::Access) -> Self {
        match access {
            methods::Access::Read => Self::Read,
            methods::Access::Write => Self::Change,
            methods::Access::Owned => Self::Take,
        }
    }

    pub(super) fn parameter(access: Option<Token<'_>>) -> Self {
        match access.map(Token::text) {
            Some("read") => Self::Read,
            Some("write") => Self::Change,
            Some("copy") => Self::Copy,
            Some("owned") => Self::Take,
            _ => Self::Inferred,
        }
    }
}

/// Name identities and decisions made by the type walk, including matched arguments.
#[derive(Default)]
pub(super) struct Facts<'a> {
    pub(super) names: HashMap<usize, Token<'a>>,
    pub(super) assignment_targets: HashMap<u32, Token<'a>>,
    pub(super) initialized: HashSet<u32>,
    pub(super) arguments: HashMap<usize, Use>,
    pub(super) formals: HashMap<usize, Token<'a>>,
    pub(super) methods: HashMap<usize, methods::Access>,
    pub(super) call_receivers: HashMap<usize, Use>,
    pub(super) indices: HashMap<usize, TypeState>,
    pub(super) callees: HashMap<usize, u32>,
    pub(super) iterations: HashMap<u32, Node<'a>>,
    parameters: HashMap<u32, ParameterAccess<'a>>,
}

/// The declared permission and type at the parameter's original binding.
#[derive(Clone, Copy)]
struct ParameterAccess<'a> {
    name: Token<'a>,
    body: u32,
    function: Option<Token<'a>>,
    word: Option<&'static str>,
    ty: Option<ValueType>,
    annotation: Option<Node<'a>>,
    variadic: bool,
    public: bool,
}

/// What ownership needs from a parameter declaration after the syntax walk.
pub(super) struct Contract {
    pub(super) name: Range<u32>,
    pub(super) spelling: String,
    pub(super) function: Option<Range<u32>>,
    pub(super) word: Option<&'static str>,
    pub(super) copyable: bool,
    pub(super) independent_copy: bool,
    pub(super) ty: Option<ValueType>,
}

/// Accesses indexed by their existing graph operations, not by source order.
#[derive(Default)]
pub(super) struct Effects {
    pub(super) initialized: HashSet<u32>,
    pub(super) match_owners: HashSet<u32>,
    pub(super) values: HashMap<usize, Access>,
    pub(super) unpacked: HashMap<usize, Vec<Access>>,
    pub(super) writes: HashMap<usize, (Access, bool)>,
    pub(super) dictionary_replacements: HashSet<Range<u32>>,
    pub(super) postfix: HashMap<usize, Access>,
    pub(super) selected_postfix: HashMap<usize, Vec<(usize, Access)>>,
    pub(super) call_choices: HashMap<usize, Vec<usize>>,
    pub(super) selections: HashSet<usize>,
    pub(super) dependencies: HashMap<usize, Vec<(usize, Dependency)>>,
    pub(super) change_sources: HashMap<usize, Vec<u32>>,
    pub(super) value_references: HashMap<usize, ValueReference>,
    pub(super) obstacles: Vec<Undecided>,
    pub(super) waiting_takes: HashMap<usize, Undecided>,
    pub(super) notes: HashMap<usize, Note>,
    pub(super) denied: HashMap<usize, Vec<report::Diagnostic>>,
    pub(super) denied_bindings: HashMap<u32, usize>,
    parameters: HashMap<u32, Vec<Contract>>,
    pub(super) handovers: HashMap<usize, Vec<handover::Handover>>,
    pub(super) handover_sites: HashSet<usize>,
    pub(super) lent: HashSet<u32>,
    pub(super) remainders: HashMap<u32, (Range<u32>, String)>,
}

/// An ownership dependency that comes from evaluating a function or a constant as a value.
pub(super) enum ValueReference {
    Function { declaration: u32, ty: Arc<str> },
    Constant(u32),
}

/// A source address from a declaration to a field, tuple part or collection item.
#[derive(Clone)]
struct Place {
    site: usize,
    range: Range<u32>,
    variable: Range<u32>,
    name: String,
    ty: Option<ValueType>,
    indexed_from: Option<ValueType>,
    destructor: Option<Note>,
    arm: Option<(Range<u32>, String)>,
}

impl Place {
    fn at(&self) -> &Range<u32> {
        self.arm.as_ref().map_or(&self.range, |(at, _)| at)
    }

    fn write_kind(&self, role: Use) -> &'static str {
        if matches!(role, Use::Address { .. }) && !self.name.contains(['.', '[']) {
            "assign"
        } else {
            "change"
        }
    }

    fn access(self, kind: &'static str) -> Access {
        Access {
            range: self.arm.map_or(self.range, |(at, _)| at),
            variable: self.variable,
            place: self.name,
            kind,
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn record_parameter(
        &mut self,
        function: Node<'a>,
        name: Token<'a>,
        word: Option<Token<'a>>,
        ty: Option<ValueType>,
        annotation: Option<Node<'a>>,
        variadic: bool,
    ) {
        self.access
            .parameters
            .entry(name.range().start)
            .or_insert(ParameterAccess {
                name,
                body: function.range().start,
                function: declaration_name(function),
                word: match word.map(Token::text) {
                    Some("read") => Some("read"),
                    Some("write") => Some("write"),
                    Some("copy") => Some("copy"),
                    Some("owned") => Some("owned"),
                    _ => None,
                },
                ty,
                annotation,
                variadic,
                public: tokens(function).any(|token| token.text() == "public")
                    || nodes(function)
                        .any(|part| part.kind() == NodeKind::Modifier && part.text() == "public"),
            });
    }

    pub(super) fn publish_accesses(&mut self, declaration: Node<'a>, first: usize) {
        let mut effects = Effects {
            initialized: std::mem::take(&mut self.access.initialized),
            ..Effects::default()
        };
        let mut types = std::mem::take(&mut self.checked.cleanup_types);
        let mut lowering = Lowering {
            body: self,
            effects: &mut effects,
            copies: HashMap::new(),
            lending: lending::Lending::default(),
            judged_arguments: HashSet::new(),
            directly_called: HashSet::new(),
            default: None,
        };
        lowering.lower(declaration);
        lowering.cleanup_types(first, &mut types);
        self.checked.cleanup_types = types;
        effects
            .obstacles
            .sort_unstable_by_key(|place| (place.range.start, place.range.end));
        for index in first..self.checked.bodies.len() {
            let (prior, rest) = self.checked.bodies.split_at_mut(index);
            let (range, graph) = &mut rest[0];
            graph.parameters = effects.parameters.remove(&range.start).unwrap_or_default();
            graph.attach_accesses(&mut effects, self.source.text(), range);
            graph.capture_reads(range, prior);
            if graph.function.is_some() {
                let first = effects
                    .obstacles
                    .partition_point(|place| place.range.start < range.start);
                if let Some(place) = effects
                    .obstacles
                    .get(first)
                    .filter(|place| range.contains(&place.range.start))
                {
                    graph.readiness.leave_out(place.clone());
                }
            }
        }
    }
}

/// Match syntax to the recorded evaluations without redoing type checks or branches.
struct Lowering<'walk, 'a, 'b> {
    body: &'walk Body<'a, 'b>,
    effects: &'walk mut Effects,
    copies: HashMap<ValueType, Copying>,
    lending: lending::Lending<'a>,
    judged_arguments: HashSet<usize>,
    directly_called: HashSet<usize>,
    default: Option<Range<u32>>,
}

impl<'a> Lowering<'_, 'a, '_> {
    fn lower(&mut self, declaration: Node<'a>) {
        self.visit(declaration);
        let body = self.body;
        for parameter in body.access.parameters.values() {
            let contract = Contract {
                name: parameter.name.range(),
                spelling: parameter.name.text().to_owned(),
                function: parameter.function.map(Token::range),
                word: if parameter.variadic {
                    Some("read")
                } else {
                    parameter.word
                },
                copyable: parameter.ty.is_some_and(|ty| self.copyable(ty)),
                independent_copy: parameter.ty.is_some_and(|ty| self.supports_copy(ty)),
                ty: parameter.ty,
            };
            self.effects
                .parameters
                .entry(parameter.body)
                .or_default()
                .push(contract);
        }
        for (&binding, &iterable) in &body.access.iterations {
            if self
                .element_access(binding, iterable)
                .is_some_and(|(_, access)| access.is_lent())
            {
                self.effects.lent.insert(binding);
            }
        }
    }

    fn cleanup_types(&mut self, first: usize, done: &mut HashMap<ValueType, CleanupType>) {
        let body = self.body;
        let types = body.types;
        let mut pending = Vec::new();
        let roots = body.checked.bodies[first..]
            .iter()
            .flat_map(|(_, graph)| graph.storage_types())
            .chain(
                body.access
                    .parameters
                    .values()
                    .filter_map(|parameter| parameter.ty),
            );
        for ty in roots {
            pending.push(ty);
            while let Some(ty) = pending.pop() {
                if done.contains_key(&ty) {
                    continue;
                }
                let kind = if ty == ValueType::NEVER
                    || self.copying(ty) != Copying::Move
                    || ["slice", "ref"]
                        .iter()
                        .any(|head| types.has_head(&ty, head))
                {
                    CleanupType::None
                } else {
                    let parts = body.records.cleanup_fields(ty).or_else(|| {
                        Some(
                            types
                                .tuple_parts(&ty)?
                                .into_iter()
                                .enumerate()
                                .map(|(index, ty)| (format!("[{index}]"), ty))
                                .collect(),
                        )
                    });
                    if let Some(parts) = parts {
                        pending.extend(parts.iter().map(|(_, ty)| *ty));
                        CleanupType::Parts(parts)
                    } else {
                        CleanupType::Whole
                    }
                };
                done.insert(ty, kind);
            }
        }
    }

    fn visit(&mut self, root: Node<'a>) {
        use self::Use as Demand;
        use NodeKind::*;
        let mut work = vec![(root, Demand::Read)];
        let mut defaults = HashSet::new();
        while let Some((node, role)) = work.pop() {
            if defaults.remove(&node.id()) {
                self.default = Some(node.range());
            } else if self
                .default
                .as_ref()
                .is_some_and(|range| !range.contains(&node.range().start))
            {
                self.default = None;
            }
            let role = if self.judged_arguments.remove(&node.id()) {
                Demand::Read
            } else {
                role
            };
            self.find_obstacle(node);
            let mut all = |role| work.extend(nodes(node).map(|part| (part, role)));
            match node.kind() {
                Name => {
                    if !self.value_reference(node) {
                        self.use_origins(self.origins(node), node, node.range(), role, None);
                        if matches!(role, Demand::Address { store: true })
                            && self.effects.denied.contains_key(&node.id())
                        {
                            // A named assignment records a binding site, not an expression site.
                            self.effects
                                .denied_bindings
                                .insert(node.range().start, node.id());
                        }
                    }
                }
                Chain => self.chain(node, role, &mut work),
                Assignment => {
                    self.assignment_notes(node);
                    self.lending_assignment(node);
                    let unpacked = super::multiple::Multiple::read(node)
                        .and_then(|multiple| multiple.unpacked_value());
                    let mut target = true;
                    let mut use_target = Demand::Address { store: true };
                    let start = work.len();
                    for part in node.children() {
                        match part {
                            Element::Token(token) if token.text().ends_with('=') => {
                                target = false;
                                if token.text() != "=" {
                                    use_target = Demand::Update;
                                    for (_, role) in &mut work[start..] {
                                        *role = use_target;
                                    }
                                }
                            }
                            Element::Node(part) => work.push((
                                part,
                                if target {
                                    use_target
                                } else if matches!(use_target, Demand::Update) {
                                    Demand::Read
                                } else if unpacked == Some(part.id()) {
                                    Demand::Unpack
                                } else {
                                    Demand::Take
                                },
                            )),
                            Element::Token(_) => {}
                        }
                    }
                }
                Field | Constant | Binding | Parameter => {
                    let parts = nodes(node).filter(|part| part.kind() != Attribute);
                    let annotated =
                        node.kind() != Constant || tokens(node).any(|token| token.text() == ":");
                    for part in parts.skip(usize::from(annotated)) {
                        if matches!(node.kind(), Field | Parameter) {
                            defaults.insert(part.id());
                        }
                        work.push((part, Demand::Take));
                    }
                }
                For | Clause => {
                    let mut parts = nodes(node);
                    let pattern = parts.next();
                    if let Some(iterable) = parts.next() {
                        if node.kind() == For
                            && let Some(pattern) = pattern
                        {
                            self.iteration_remainder(node, pattern, iterable);
                        }
                        work.push((iterable, Demand::Iterate));
                    }
                    work.extend(parts.map(|part| (part, Demand::Read)));
                }
                Conditional => {
                    for (index, part) in nodes(node).enumerate() {
                        work.push((part, if index == 1 { Demand::Read } else { role }));
                    }
                }
                Match => {
                    self.match_owners(node);
                    work.extend(nodes(node).map(|part| {
                        (
                            part,
                            if part.kind() == Suite {
                                role
                            } else {
                                Demand::Read
                            },
                        )
                    }));
                }
                Arm => {
                    let value = super::conditions::arm_value(node);
                    work.extend(nodes(node).map(|part| {
                        (
                            part,
                            if value.is_some_and(|value| part.id() == value.id()) {
                                role
                            } else {
                                Demand::Read
                            },
                        )
                    }));
                }
                Function => {
                    if let Some(parameters) = child(node, Parameters) {
                        work.push((parameters, Demand::Read));
                    }
                    if let Some(body) = child(node, Suite) {
                        work.push((body, Demand::Read));
                    } else if let Some(value) = function_values(node).1 {
                        work.push((value, Demand::Take));
                    }
                }
                Closure => {
                    let mut parts = nodes(node).peekable();
                    while let Some(part) = parts.next() {
                        work.push((
                            part,
                            if parts.peek().is_none() {
                                Demand::Take
                            } else {
                                Demand::Read
                            },
                        ));
                    }
                }
                Prefix => {
                    all(match tokens(node).next().map(Token::text) {
                        Some("move") => Demand::Move,
                        Some("write") if matches!(role, Demand::Change) => Demand::Change,
                        _ => Demand::Read,
                    });
                }
                Tuple | List | Set | Dict | Pair => all(match role {
                    Demand::Address { .. } => role,
                    _ => Demand::Take,
                }),
                Generator => {
                    for part in nodes(node) {
                        work.push((
                            part,
                            if part.kind() == Clause {
                                Demand::Read
                            } else {
                                Demand::Take
                            },
                        ));
                    }
                }
                Return | Break | Discard => all(Demand::Take),
                Paren => {
                    if matches!(role, Demand::Address { store: true } | Demand::Update)
                        && let Some(place) = self.single_address(node)
                    {
                        let kind = place.write_kind(role);
                        self.effects.writes.insert(
                            node.id(),
                            (place.access(kind), matches!(role, Demand::Address { .. })),
                        );
                    }
                    all(role);
                }
                Argument | Suite => all(role),
                File | Group | Parameters | Predicate | Record | Component | Trait | Impl | If
                | ElseIf | Else | Loop | While | Scope | Builder | Reduction | Expression
                | Interpolated | Placeholder | Binary | Comparison | Range | Step | Defer
                | Launch => all(Demand::Read),
                Error | Attribute | Modifier | Import | Generics | Generic | Contract
                | FunctionType | DynType | Pack | Path | Alias | Type | Enum | Variant | Use
                | Include | Rename | Delegate | Continue | Pass | Literal | Member | Arguments
                | Brackets | Dimension | Alternatives | Destructure => {}
            }
        }
        self.finish_lending();
    }

    fn match_owners(&mut self, node: Node<'a>) {
        let Some(subject) = nodes(node).next() else {
            return;
        };
        let Ok(ty) = self.body.type_state(subject).answer() else {
            return;
        };
        if self.copyable(ty) {
            return;
        }
        for pattern in child(node, NodeKind::Suite)
            .into_iter()
            .flat_map(nodes)
            .filter_map(|arm| nodes(arm).next())
        {
            if pattern.kind() == NodeKind::Name && pattern.text() != "_" {
                self.effects.match_owners.insert(pattern.range().start);
            }
        }
    }

    fn declared_value(&self, node: Node<'a>) -> Option<&super::Header<'a>> {
        let declared = self.body.headers.get(node.text())?;
        let name = self.body.access.names.get(&node.id())?;
        (declared.first.range() == name.range()).then_some(declared)
    }

    fn value_reference(&mut self, node: Node<'a>) -> bool {
        let body = self.body;
        let Some(header) = self.declared_value(node) else {
            return false;
        };
        let declaration = header.first.range().start;
        if header.constant {
            self.effects
                .value_references
                .insert(node.id(), ValueReference::Constant(declaration));
            return false;
        }
        let Some(signature) = body.named_signature(node) else {
            return false;
        };
        if !self.directly_called.remove(&node.id())
            && signature.parameters.iter().any(|p| {
                p.access.is_none()
                    && p.passing != super::signatures::Passing::Variadic
                    && p.ty.is_some_and(|ty| !self.copyable(ty))
            })
            && let Some(ty) = signature.callable_type
        {
            self.effects.value_references.insert(
                node.id(),
                ValueReference::Function {
                    declaration,
                    ty: body.types.display(&ty),
                },
            );
        }
        // An occurrence of a declared function does not name movable storage.
        true
    }

    fn find_obstacle(&mut self, node: Node<'a>) {
        use NodeKind::*;
        let module = match node.kind() {
            Defer => Some("M6"),
            Scope => match words(node).next().map(Token::text) {
                Some("parallel" | "task_group") => Some("M14"),
                Some("unsafe") => Some("M7"),
                Some("checked") => Some("M29"),
                Some("on") => Some("M19"),
                Some("async") => Some("M18"),
                _ => Some("M6"),
            },
            For | Clause if words(node).next().is_some_and(|word| word.text() == "parallel") => Some("M14"),
            Prefix if tokens(node).next().is_some_and(|word| word.text() == "borrow") => Some("M29"),
            Name if node.text() == "self" => Some("M6"),
            _ => match self.body.states.at(node).final_state(&self.body.inference) {
                TypeState::Later(module)
                    if !nodes(node).any(|part| matches!(self.body.states.at(part).final_state(&self.body.inference), TypeState::Later(other) if other == module)) =>
                {
                    Some(module)
                }
                _ => None,
            },
        };
        if let Some(module) = module {
            self.effects.obstacles.push(Undecided {
                range: node.range(),
                module,
            });
        }
        if node.kind() == Function
            && let Some(signature) = self.body.signatures.get(&node.id())
            && let Some(parameter) = signature
                .parameters
                .iter()
                .find(|parameter| parameter.generic)
        {
            self.effects.obstacles.push(Undecided {
                range: parameter.name.range(),
                module: "M7",
            });
        }
    }

    fn name(&self, node: Node<'a>) -> Option<Place> {
        if matches!(self.body.type_state(node), TypeState::NoValue)
            || self
                .declared_value(node)
                .is_some_and(|header| header.overloads.is_some())
        {
            return None;
        }
        let variable = self
            .body
            .access
            .names
            .get(&node.id())
            .or_else(|| self.body.access.assignment_targets.get(&node.range().start))?
            .range();
        Some(Place {
            site: node.id(),
            range: node.range(),
            variable,
            name: node.text().to_owned(),
            ty: self.body.type_state(node).answer().ok(),
            indexed_from: None,
            destructor: None,
            arm: None,
        })
    }

    fn value(&mut self, node: Node<'a>, place: Place, role: Use) {
        let ty = if place.arm.is_some() {
            place.ty
        } else {
            self.body.type_state(node).answer().ok()
        };
        if matches!(role, Use::Unpack)
            && place.destructor.is_none()
            && let Some(parts) = place.ty.and_then(|ty| self.body.types.tuple_parts(&ty))
        {
            let accesses = parts
                .into_iter()
                .enumerate()
                .map(|(index, ty)| {
                    let kind = match self.copying(ty) {
                        Copying::Copy => "copy",
                        Copying::Wait(module) => {
                            self.waiting_take(node, place.at().clone(), module);
                            "read"
                        }
                        Copying::Move if self.deny_take(&place, ty, true) => "read",
                        Copying::Move => "move",
                    };
                    Access {
                        range: place.at().clone(),
                        variable: place.variable.clone(),
                        place: format!("{}[{index}]", place.name),
                        kind,
                    }
                })
                .collect();
            self.effects.unpacked.insert(node.id(), accesses);
            return;
        }
        let kind = match role {
            Use::Address { store } => {
                if store {
                    let kind = place.write_kind(role);
                    self.effects
                        .writes
                        .insert(node.id(), (place.access(kind), true));
                }
                return;
            }
            Use::Update => {
                self.effects.writes.insert(
                    node.id(),
                    (
                        Access {
                            range: place.range.clone(),
                            variable: place.variable.clone(),
                            place: place.name.clone(),
                            kind: "change",
                        },
                        false,
                    ),
                );
                "read"
            }
            Use::Read => "read",
            Use::Change => "change",
            Use::Copy => "copy",
            Use::Move => "move",
            Use::InvokeOnce(_) => "move",
            Use::Iterate => {
                if ty.is_some_and(|ty| self.body.types.has_head(&ty, "generator")) {
                    "move"
                } else {
                    "read"
                }
            }
            Use::Take | Use::Unpack | Use::Inferred => {
                if ty.is_some_and(|ty| self.copyable(ty)) {
                    "copy"
                } else if matches!(role, Use::Take | Use::Unpack) {
                    "move"
                } else {
                    "read"
                }
            }
        };
        let ty = match role {
            Use::InvokeOnce(ty) => Some(ty),
            _ => ty,
        };
        let kind = if kind == "move"
            && let Some(ty) = ty
        {
            self.consume(&place, ty, role)
        } else {
            kind
        };
        self.effects.values.insert(node.id(), place.access(kind));
    }

    fn consume(&mut self, place: &Place, ty: ValueType, role: Use) -> &'static str {
        // A default is instantiated for each call; it does not empty the constant.
        if self
            .default
            .as_ref()
            .is_some_and(|range| range.contains(&place.range.start))
            && self
                .body
                .headers
                .get(self.text(&place.variable))
                .is_some_and(|header| header.constant && header.first.range() == place.variable)
        {
            return "read";
        }
        if place.destructor.is_none() {
            let denied = if matches!(role, Use::InvokeOnce(_)) && place.name.contains("[_]") {
                self.deny_indexed_call(place);
                true
            } else {
                self.deny_take(place, ty, false)
            };
            if denied {
                return "read";
            }
        }
        let note = if let Some(Note::Destructor {
            declaration, owner, ..
        }) = &place.destructor
        {
            Some(Note::Destructor {
                declaration: declaration.clone(),
                owner: owner.clone(),
                spelling: place.arm.as_ref().map(|(_, spelling)| spelling.clone()),
            })
        } else if matches!(role, Use::InvokeOnce(_)) {
            let written = self
                .body
                .access
                .parameters
                .get(&place.variable.start)
                .filter(|parameter| place.name == parameter.name.text())
                .and_then(|parameter| parameter.annotation)
                .filter(|annotation| annotation.kind() == NodeKind::FunctionType);
            Some(Note::InvokeOnce(written.map_or_else(
                || self.body.types.display(&ty),
                |annotation| Arc::from(annotation.text()),
            )))
        } else if self.body.types.has_head(&ty, "generator") {
            Some(Note::Generator)
        } else if matches!(role, Use::Move) && self.copyable(ty) {
            Some(Note::ExplicitCopy)
        } else {
            None
        };
        if let Some(note) = note {
            self.effects.notes.insert(place.site, note);
        }
        "move"
    }

    fn assignment_notes(&mut self, node: Node<'a>) {
        let Some((target, operator, value)) = assignment(node) else {
            return;
        };
        if operator.text() != "=" {
            return;
        }
        let local = if target.kind() == NodeKind::Name && target.text() != "_" {
            Some(target.range())
        } else {
            if self.single_address(target).is_some() {
                self.effects.notes.insert(
                    target.id(),
                    Note::Target {
                        statement: target.range(),
                        value: value.range(),
                    },
                );
            }
            None
        };
        if let Some(local) = local {
            self.copy_note(value, node.range(), Some(local));
        }
        let mut target = target;
        while target.kind() == NodeKind::Paren {
            let Some(inner) = nodes(target).next() else {
                return;
            };
            target = inner;
        }
        if let Some(index) = nodes(target)
            .last()
            .filter(|part| part.kind() == NodeKind::Brackets)
            && self
                .index_receiver(index)
                .is_some_and(|ty| self.body.types.dictionary_parts(&ty).is_some())
            && let Some(key) = nodes(index).next()
        {
            if let Some(place) = self.single_address(target) {
                self.effects.dictionary_replacements.insert(place.range);
            }
            self.copy_note(key, node.range(), None);
        }
    }

    fn copy_note(&mut self, value: Node<'a>, statement: Range<u32>, local: Option<Range<u32>>) {
        if self.single_address(value).is_some()
            && let Ok(ty) = self.body.type_state(value).answer()
            && (self.body.types.same(ty, ValueType::STR)
                || self
                    .body
                    .types
                    .list_element(&ty)
                    .is_some_and(|item| self.copyable(item)))
        {
            self.effects.notes.insert(
                super::unparenthesized(value).id(),
                Note::CopyInto { statement, local },
            );
        }
    }

    fn chain(&mut self, node: Node<'a>, role: Use, work: &mut Vec<(Node<'a>, Use)>) {
        let mut parts = nodes(node).peekable();
        let Some(base) = parts.next() else { return };
        let mut origins = self.origins(base);
        let named = super::unparenthesized(base);
        if parts
            .peek()
            .is_some_and(|part| part.kind() == NodeKind::Arguments)
            && self
                .declared_value(named)
                .is_some_and(|header| header.overloads.is_some())
        {
            self.directly_called.insert(named.id());
        }
        let prelude = base.kind() == NodeKind::Name
            && !self.body.access.names.contains_key(&base.id())
            && !self.body.headers.contains_key(base.text());
        work.push((
            base,
            if origins.iter().any(|origin| origin.place.is_some()) {
                Use::Address { store: false }
            } else {
                Use::Read
            },
        ));
        let constructor = (base.kind() == NodeKind::Name && self.name(base).is_none())
            .then(|| self.body.types.type_named(base.text()))
            .flatten()
            .filter(|ty| self.body.records.has_type(ty));
        let mut direct = true;
        let mut last_index = None;
        let mut end = base.range().end;
        while let Some(part) = parts.next() {
            match part.kind() {
                NodeKind::Member
                    if parts
                        .peek()
                        .is_some_and(|next| self.body.access.methods.contains_key(&next.id())) => {}
                NodeKind::Member => {
                    for origin in &mut origins {
                        self.project_origin(origin, part);
                    }
                    end = part.range().end;
                }
                NodeKind::Brackets => {
                    let slice = is_slice(part);
                    let stores_key = parts.peek().is_none()
                        && matches!(role, Use::Address { store: true })
                        && self
                            .index_receiver(part)
                            .is_some_and(|ty| self.body.types.dictionary_parts(&ty).is_some());
                    work.extend(
                        nodes(part)
                            .map(|index| (index, if stores_key { Use::Take } else { Use::Read })),
                    );
                    if slice
                        && origins
                            .iter()
                            .any(|origin| !origin.formed_slice && origin.place.is_some())
                    {
                        let mut sources = std::mem::take(&mut origins);
                        self.use_origins_mut(
                            &mut sources,
                            node,
                            node.range().start..end,
                            Use::Read,
                            Some(part.id()),
                        );
                        origins = sources;
                    }
                    for origin in &mut origins {
                        self.project_origin(origin, part);
                    }
                    last_index = Some(part.id());
                    end = part.range().end;
                }
                NodeKind::Arguments => {
                    let construct = if direct { constructor } else { None };
                    let fields = construct.and_then(|ty| self.body.records.constructor_fields(ty));
                    let mut positional = 0;
                    for site in nodes(part) {
                        let Some(argument) = argument_value(site) else {
                            continue;
                        };
                        let role = self
                            .body
                            .access
                            .arguments
                            .get(&argument.id())
                            .copied()
                            .unwrap_or(
                                if construct.is_some() || (prelude && base.text() == "drop") {
                                    Use::Take
                                } else if prelude && matches!(base.text(), "sum" | "min" | "max") {
                                    Use::Iterate
                                } else {
                                    Use::Read
                                },
                            );
                        let field = if site.kind() == NodeKind::Argument {
                            words(site).next().and_then(|label| {
                                fields
                                    .as_ref()?
                                    .iter()
                                    .find(|field| field.text() == label.text())
                                    .copied()
                            })
                        } else {
                            let index = positional;
                            positional += 1;
                            fields
                                .as_ref()
                                .and_then(|fields| fields.get(index).copied())
                        };
                        let role = if matches!(role, Use::Inferred)
                            && !self.body.access.callees.contains_key(&part.id())
                        {
                            Use::Read
                        } else {
                            role
                        };
                        self.call_argument(node, base, part, argument, role, field);
                        work.push((argument, role));
                    }
                    let receiver = match self.body.access.methods.get(&part.id()) {
                        Some(methods::Access::Write) => Use::Change,
                        _ => self
                            .body
                            .access
                            .call_receivers
                            .get(&part.id())
                            .copied()
                            .unwrap_or(Use::Read),
                    };
                    self.use_origins(
                        origins,
                        node,
                        node.range().start..end,
                        receiver,
                        Some(part.id()),
                    );
                    origins = vec![self.call_origin(node, base, part, direct, false)];
                    last_index = None;
                    end = part.range().end;
                }
                _ => {}
            }
            direct = false;
        }
        self.use_origins(origins, node, node.range(), role, last_index);
    }

    fn use_origins(
        &mut self,
        mut origins: Vec<Origin<'a>>,
        node: Node<'a>,
        written: Range<u32>,
        role: Use,
        after: Option<usize>,
    ) {
        self.use_origins_mut(&mut origins, node, written, role, after);
    }

    fn use_origins_mut(
        &mut self,
        origins: &mut [Origin<'a>],
        node: Node<'a>,
        written: Range<u32>,
        role: Use,
        after: Option<usize>,
    ) {
        if matches!(role, Use::Address { store: false }) {
            return;
        }
        let ty = self.body.type_state(node).answer().ok();
        let choice = origins.iter().any(|origin| origin.chosen);
        if let Some(after) = after
            && choice
            && matches!(role, Use::InvokeOnce(_))
        {
            let sites: Vec<_> = origins.iter().map(|origin| origin.site.id()).collect();
            self.effects.selections.extend(sites.iter().copied());
            self.effects.call_choices.insert(after, sites);
        }
        for origin in origins {
            let at = if origin.chosen { origin.site } else { node };
            let place = origin.access_place(at, &written);
            if matches!(role, Use::Take | Use::Unpack | Use::Move)
                && let Some(ty) = ty
                && let Copying::Wait(module) = self.copying(ty)
            {
                self.waiting_take(at, written.clone(), module);
                continue;
            }
            if matches!(
                role,
                Use::Change | Use::Update | Use::Address { store: true }
            ) {
                let change = if let Some(place) = &place
                    && !place.name.contains(['.', '['])
                    && !origin.formed_slice
                {
                    if matches!(role, Use::Change) {
                        ChangeKind::WholeValue
                    } else {
                        ChangeKind::WholeStore
                    }
                } else {
                    ChangeKind::Part
                };
                self.check_origin_change(origin, place.as_ref(), at, &written, change);
            }
            let Some(mut place) = place else {
                if let Some(ty) = ty
                    && self.takes_value(role, ty)
                    && let Some(error) = self.unnamed_take(origin, &written, ty, role)
                {
                    self.refuse(at.id(), error);
                }
                continue;
            };
            if origin.formed_slice {
                continue;
            }
            if let Some(after) = after
                && written != node.range()
            {
                place.ty = place.ty.or(ty);
                if !origin.chosen {
                    let kind = match role {
                        Use::Change => "change",
                        Use::InvokeOnce(ty) => self.consume(&place, ty, role),
                        _ => "read",
                    };
                    if matches!(role, Use::InvokeOnce(_))
                        && let Some(note) = self.effects.notes.remove(&place.site)
                    {
                        self.effects.notes.insert(after, note);
                    }
                    self.effects.postfix.insert(after, place.access(kind));
                    continue;
                }
            }
            place.ty = place.ty.or(ty);
            self.value(at, place, role);
            if let Some(after) = after
                && origin.chosen
                && let Some(access) = self.effects.values.get(&at.id())
                && (matches!(access.kind, "read" | "copy" | "change")
                    || matches!(role, Use::InvokeOnce(_)))
            {
                let access = self
                    .effects
                    .values
                    .remove(&at.id())
                    .expect("selected access");
                self.effects.selections.insert(at.id());
                self.effects
                    .selected_postfix
                    .entry(after)
                    .or_default()
                    .push((at.id(), access));
            }
        }
    }

    fn refuse(&mut self, site: usize, error: report::Diagnostic) {
        let errors = self.effects.denied.entry(site).or_default();
        if !errors
            .iter()
            .any(|earlier| earlier.code == error.code && earlier.message == error.message)
        {
            errors.push(error);
        }
    }

    fn takes_value(&mut self, role: Use, ty: ValueType) -> bool {
        match role {
            Use::Take | Use::Unpack => !self.copyable(ty),
            Use::Move | Use::InvokeOnce(_) => true,
            Use::Read
            | Use::Copy
            | Use::Change
            | Use::Iterate
            | Use::Inferred
            | Use::Address { .. }
            | Use::Update => false,
        }
    }

    fn place_spelling(&self, place: &Place) -> String {
        place.arm.as_ref().map_or_else(
            || self.text(&place.range).to_owned(),
            |(_, written)| written.clone(),
        )
    }

    fn index_receiver(&self, brackets: Node<'a>) -> Option<ValueType> {
        self.body
            .access
            .indices
            .get(&brackets.id())?
            .resolve(&self.body.inference)
            .answer()
            .ok()
    }

    fn index(&self, place: &mut Place, brackets: Node<'a>) {
        let types = self.body.types;
        let receiver = self.index_receiver(brackets);
        if let Some(ty) = receiver
            && types.is_interned_tuple(&ty)
            && let Some(Known::Integer(index)) = nodes(brackets)
                .next()
                .and_then(|value| self.body.known_value(value))
            && let Ok(offset) = usize::try_from(index.magnitude)
            && let Some((position, item)) = types.tuple_item(&ty, offset, index.negative)
        {
            let _ = write!(place.name, "[{position}]");
            place.ty = Some(item);
        } else {
            place.name.push_str("[_]");
            place.ty = None;
            place.indexed_from = receiver;
        }
        place.range.end = brackets.range().end;
    }

    fn field(&self, place: &mut Place, member: Node<'a>) {
        if let Some(field) = words(member).next() {
            place.ty = place
                .ty
                .and_then(|ty| self.body.place_field_type(&ty, field.text()));
            place.name.push('.');
            place.name.push_str(field.text());
            place.range.end = member.range().end;
        }
    }

    fn copyable(&mut self, ty: ValueType) -> bool {
        self.copying(ty) == Copying::Copy
    }

    fn copying(&mut self, ty: ValueType) -> Copying {
        copying::copying(self.body.types, self.body.records, &mut self.copies, ty)
    }

    fn waiting_take(&mut self, site: Node<'_>, range: Range<u32>, module: &'static str) {
        self.effects
            .waiting_takes
            .entry(site.id())
            .and_modify(|reason| reason.module = reason.module.min(module))
            .or_insert(Undecided { range, module });
    }
}

fn is_slice(part: Node<'_>) -> bool {
    part.kind() == NodeKind::Brackets && nodes(part).any(|index| as_range(index).is_some())
}
