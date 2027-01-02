//! Collect file declarations before checking name uses in their signatures and bodies.

use crate::declarations::{ValueName, check_constants, value_name};
use crate::inference::{Inference, Pending};
use crate::scalar::Known;
use crate::states::{CheckResult, Failure, Gaps, Site, States, Stop, TypeState};
use crate::types::{TypeNames, TypePosition, ValueType, scalar_name, type_positions};
use crate::{Checked, has_syntax_error, syntax_error_in};
use flow::{BlockId, OperationKind, OperationType};
use report::{Diagnostic, Source, Span};
use signatures::Signature;
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::sync::Arc;
use syntax::{Element, Node, NodeKind, Token, TokenKind};

mod access;
mod arithmetic;
mod bits;
mod builtins;
mod callable_origins;
mod calls;
mod casts;
mod collections;
mod comparison;
mod conditions;
mod context;
mod deferred;
mod division;
#[cfg(feature = "testing")]
mod fault;
mod flow;
mod indexing;
mod joins;
mod literals;
mod members;
mod methods;
mod moves;
mod multiple;
mod readiness;
mod rules;
mod signatures;
mod undecided;
mod values;
mod writes;
pub use access::Access;
pub(crate) use casts::cast_site;
pub(crate) use flow::Graph;
pub(crate) use moves::cleanup::{CleanupType, schedule as cleanup_schedule};

/// The declarations for one visible file name, indexed by overload signature.
struct Header<'a> {
    first: Token<'a>,
    overloads: Option<HashMap<Vec<SignaturePart<'a>>, (Token<'a>, usize)>>,
    constant: bool,
    constant_type: Option<ValueType>,
    failed_constant_type: bool,
    failed_signature: bool,
    later: Option<&'static str>,
    imported_module: bool,
    known: Option<Known>,
}

type Headers<'a> = HashMap<&'a str, Header<'a>>;

pub(super) fn check(
    source: &Arc<Source>,
    root: Node<'_>,
    checked: &mut Checked,
    syntax_errors: &[u32],
    ownership: bool,
) {
    let mut declarations = Vec::new();
    let mut levels = vec![nodes(root)];
    while let Some(children) = levels.last_mut() {
        match children.next() {
            Some(group) if group.kind() == NodeKind::Group => {
                if let Some(suite) = child(group, NodeKind::Suite) {
                    levels.push(nodes(suite));
                }
            }
            Some(node) if node.kind() != NodeKind::Error => declarations.push(node),
            Some(_) => {}
            None => {
                levels.pop();
            }
        }
    }

    let types = TypeNames::collect(
        &declarations,
        source,
        &mut checked.diagnostics,
        syntax_errors,
    );
    let mut headers = Headers::new();
    let mut signatures = HashMap::new();
    for &declaration in &declarations {
        let names = if declaration.kind() == NodeKind::Import {
            import_names(declaration)
        } else {
            declaration_name(declaration).into_iter().collect()
        };
        for name in names {
            let signature = if declaration.kind() == NodeKind::Function {
                child(declaration, NodeKind::Parameters).and_then(|parameters| {
                    let contract = Signature::read(declaration, &types, syntax_errors, |_| false)?;
                    signatures.insert(declaration.id(), contract);
                    Some((signature(declaration, parameters, &types), declaration.id()))
                })
            } else {
                None
            };
            let constant = declaration.kind() == NodeKind::Constant
                && value_name(name.text()) == ValueName::Constant;
            let constant_annotation = constant
                .then(|| annotated_value(declaration).map(|(ty, _)| ty))
                .flatten();
            let constant_type = constant_annotation
                .filter(|&ty| types.known_annotation(ty, |_| false))
                .and_then(|ty| types.annotation(ty));
            let failed_constant_type = constant
                && constant_type.is_none()
                && (constant_annotation.is_some()
                    || damaged_initializer(declaration, syntax_errors).is_some());
            let failed_signature = declaration.kind() == NodeKind::Function && signature.is_none();
            let header = Header {
                first: name,
                overloads: None,
                constant,
                constant_type,
                failed_constant_type,
                failed_signature,
                later: (declaration.kind() == NodeKind::Import).then_some("M9"),
                imported_module: declaration.kind() == NodeKind::Import
                    && words(declaration)
                        .next()
                        .is_some_and(|word| word.text() == "import"),
                known: None,
            };
            if let Some(earlier) = register(&mut headers, header, signature) {
                checked.diagnostics.push(
                    Diagnostic::error("M2003", format!("Duplicate declaration of {}", name.text()))
                        .at(Span::new(source, name.range()))
                        .with_related("First declared here", Span::new(source, earlier.range())),
                );
            }
        }
    }
    let constant_order = check_constants(
        &declarations,
        |name| !file_function(&headers, name) && types.cast_target(name).is_some(),
        source,
        &mut checked.diagnostics,
        syntax_errors,
    );
    let records = members::Records::collect(&declarations, &headers, &types, syntax_errors);
    let operators = rules::Operators::collect(&declarations, &signatures, &types);
    // A representative of the calling convention, never a declaration location.
    let mut flexible_calls = HashMap::<ValueType, usize>::new();
    for (&id, signature) in &signatures {
        if signature.has_flexible_inputs()
            && !signature.failed_type
            && let Some(ty) = &signature.callable_type
        {
            flexible_calls
                .entry(types.canonical(*ty))
                .and_modify(|first| *first = (*first).min(id))
                .or_insert(id);
        }
    }
    let ordered_ids: HashSet<_> = constant_order.iter().map(|node| node.id()).collect();
    let ordered = constant_order.into_iter().chain(
        declarations
            .into_iter()
            .filter(|node| !ordered_ids.contains(&node.id())),
    );
    let mut gaps = Gaps::default();
    #[cfg(feature = "testing")]
    let fault = fault::Fault::from_environment();
    for declaration in ordered {
        if declaration.kind() != NodeKind::Import {
            let first_graph = checked.bodies.len();
            let first_message = checked.diagnostics.len();
            let mut findings = crate::inference::Findings::default();
            loop {
                let mut body = Body {
                    source,
                    headers: &headers,
                    signatures: &signatures,
                    flexible_calls: &flexible_calls,
                    types: &types,
                    records: &records,
                    operators: &operators,
                    checked,
                    syntax_errors,
                    #[cfg(feature = "testing")]
                    fault: fault::InBody::new(fault.as_ref()),
                    scopes: Vec::new(),
                    states: States::default(),
                    conversions: HashMap::new(),
                    inference: Inference::new(&types, findings),
                    literals: literals::Literals::default(),
                    callable_origins: callable_origins::Origins::default(),
                    known: HashMap::new(),
                    deferred: HashMap::new(),
                    deferred_diagnostics: Vec::new(),
                    type_messages: Vec::new(),
                    pending_errors: Vec::new(),
                    arithmetic_prefixes: Vec::new(),
                    origins: HashMap::new(),
                    access: access::Facts::default(),
                    cast_arguments: HashSet::new(),
                    graph: Graph::new(),
                    late_slot: None,
                    late_operations: HashMap::new(),
                    block: 0,
                    joins: Vec::new(),
                    first_join: 0,
                    first_scope: 0,
                };
                body.check_uses(declaration);
                while body.inference.finish_uses() {
                    body.settle_open_types();
                }
                if let Some(found) = body.inference.findings() {
                    findings = found;
                    drop(body);
                    checked.diagnostics.truncate(first_message);
                    checked.bodies.truncate(first_graph);
                    continue;
                }
                body.check_unsettled_prefixes();
                body.checked
                    .diagnostics
                    .append(&mut body.deferred_diagnostics);
                body.finish_literals();
                let constant = (declaration.kind() == NodeKind::Constant)
                    .then(|| {
                        let name = declaration_name(declaration)?;
                        let value = nodes(declaration).last()?;
                        let known = match annotated_value(declaration) {
                            Some((annotation, _)) if !body.has_failure(annotation) => types
                                .annotation(annotation)
                                .and_then(|ty| body.initializer_value(name, value, &ty)),
                            Some(_) => None,
                            None => body.known_value(value),
                        };
                        Some((name, body.type_state(value), known))
                    })
                    .flatten();
                body.finish_type_messages();
                body.finish_default_help();
                let body_has_error = has_syntax_error(declaration, syntax_errors)
                    || body.checked.diagnostics.iter().any(|error| {
                        error.severity == report::Severity::Error
                            && error
                                .span
                                .as_ref()
                                .is_some_and(|span| declaration.range().contains(&span.start))
                    });
                let unresolved = body.inference.publish(source, body.checked);
                #[cfg(feature = "testing")]
                body.fault.apply(&mut body.states, &mut body.inference);
                body.states.gaps(
                    &body.inference,
                    body_has_error || unresolved,
                    &body.pending_errors,
                    &mut gaps,
                );
                for place in body.pending_errors.drain(..).flatten() {
                    gaps.unreported(place);
                }
                body.states.publish(&body.inference, body.checked, &types);
                if body.graph.has_operations() {
                    if declaration.kind() == NodeKind::Constant {
                        body.graph.constant =
                            declaration_name(declaration).map(|name| name.range().start);
                    }
                    body.checked.bodies.push((
                        declaration.range(),
                        std::mem::replace(&mut body.graph, Graph::new()),
                    ));
                }
                body.publish_late_operations(first_graph);
                if ownership {
                    body.publish_accesses(declaration, first_graph);
                }
                body.publish_undecided();
                drop(body);
                if let Some((name, state, known)) = constant
                    && let Some(header) = headers.get_mut(name.text())
                    && header.first.range() == name.range()
                {
                    let failed = header.failed_constant_type
                        || matches!(state, TypeState::Failed(_))
                        || body_has_error;
                    // A failed value does not erase a written type, and reveals no value.
                    if failed {
                        header.known = None;
                        header.failed_constant_type = header.constant_type.is_none();
                    } else {
                        match state {
                            TypeState::Known(ty) => {
                                header.constant_type = header.constant_type.or(Some(ty));
                            }
                            TypeState::Later("M11") => header.later = Some("M11"),
                            _ => {}
                        }
                        header.known = known;
                    }
                }
                break;
            }
        }
    }
    checked
        .diagnostics
        .extend(gaps.places().into_iter().map(|range| {
            Diagnostic::error(crate::CHECKER_GAP, "Medusa could not check this value")
                .at(Span::new(source, range))
                .with_cause("This is a fault in Medusa, not in your program.")
                .with_help("Report it with this line and your version of Medusa.")
        }));
    if ownership {
        access::check_copy_contracts(
            source,
            root,
            &types,
            &records,
            syntax_errors,
            &mut checked.diagnostics,
        );
        readiness::resolve(checked, syntax_errors);
        moves::check(source, checked);
    }
    checked.types = types.into_table();
}

fn register<'a>(
    headers: &mut Headers<'a>,
    mut new: Header<'a>,
    signature: Option<(Vec<SignaturePart<'a>>, usize)>,
) -> Option<Token<'a>> {
    match headers.entry(new.first.text()) {
        Entry::Vacant(slot) => {
            new.overloads = signature.map(|(key, id)| HashMap::from([(key, (new.first, id))]));
            slot.insert(new);
            None
        }
        Entry::Occupied(mut slot) => {
            let header = slot.get_mut();
            if new.failed_signature {
                return None;
            }
            if header.failed_signature {
                new.overloads = signature.map(|(key, id)| HashMap::from([(key, (new.first, id))]));
                *header = new;
                return None;
            }
            match (&mut header.overloads, signature) {
                (Some(overloads), Some((key, id))) => match overloads.entry(key) {
                    Entry::Occupied(existing) => Some(existing.get().0),
                    Entry::Vacant(empty) => {
                        empty.insert((new.first, id));
                        None
                    }
                },
                _ => Some(header.first),
            }
        }
    }
}

fn file_function(headers: &Headers<'_>, name: &str) -> bool {
    headers
        .get(name)
        .is_some_and(|header| header.overloads.is_some() || header.failed_signature)
}

pub(super) fn declaration_name(node: Node<'_>) -> Option<Token<'_>> {
    match node.kind() {
        NodeKind::Function => words(node).skip_while(|token| token.text() != "fn").nth(1),
        NodeKind::Alias
        | NodeKind::Type
        | NodeKind::Enum
        | NodeKind::Record
        | NodeKind::Component
        | NodeKind::Trait => words(node).nth(1),
        NodeKind::Constant => words(node).next(),
        _ => None,
    }
}

pub(super) fn import_names(node: Node<'_>) -> Vec<Token<'_>> {
    // The single-file checker knows import bindings, not the contents of other files.
    let mut keywords = words(node);
    match keywords.next().map(Token::text) {
        Some("from") => keywords.skip(1).collect(),
        Some("import") => {
            if keywords.next().is_some_and(|token| token.text() == "as") {
                keywords.take(1).collect()
            } else {
                child(node, NodeKind::Path)
                    .and_then(|path| words(path).last())
                    .into_iter()
                    .collect()
            }
        }
        _ => Vec::new(),
    }
}

/// A type or a piece of source syntax that distinguishes overload declarations.
#[derive(Eq, Hash, PartialEq)]
enum SignaturePart<'a> {
    Type(ValueType),
    Syntax(&'a str),
}

fn signature<'a>(
    function: Node<'a>,
    parameters: Node<'a>,
    types: &TypeNames<'_>,
) -> Vec<SignaturePart<'a>> {
    use SignaturePart::{Syntax, Type};
    let mut key = Vec::new();
    let generics = child(function, NodeKind::Generics);
    if let Some(generics) = generics {
        key.push(Syntax(generics.text()));
    }
    key.push(Syntax("("));
    let positional_only = nodes(parameters).find_map(|parameter| {
        tokens(parameter)
            .any(|token| token.text() == "/")
            .then(|| parameter.range().start)
    });
    for parameter in nodes(parameters).filter(|node| node.kind() == NodeKind::Parameter) {
        let start = key.len();
        for element in parameter.children() {
            match element {
                Element::Node(node) if node.kind() == NodeKind::Attribute => {}
                Element::Node(node) => {
                    // On a generic signature, the parameter may refer to a local type name.
                    key.push(if generics.is_some() {
                        Syntax(scalar_name(node.text()))
                    } else {
                        types
                            .annotation(node)
                            .map(|ty| types.canonical(ty))
                            .map_or_else(|| Syntax(node.text()), Type)
                    });
                }
                Element::Token(token) if token.kind() == TokenKind::Newline => {}
                Element::Token(token) => match token.text() {
                    "=" => break,
                    ":" => {
                        if positional_only.is_some_and(|end| parameter.range().start < end)
                            || key.get(start) == Some(&Syntax("*"))
                        {
                            key.pop();
                        }
                        key.push(Syntax(":"));
                    }
                    "/" => {}
                    text => key.push(Syntax(text)),
                },
            }
        }
        if key.len() > start {
            key.push(Syntax(","));
        }
    }
    key
}

/// Work remaining within a node, including a binding installed after its initializer.
struct Frame<'a, 'b, I> {
    node: Node<'a>,
    children: I,
    skip: Option<usize>,
    bind_after: Option<Token<'a>>,
    pattern: Option<PendingPattern<'a>>,
    scope: bool,
    in_body: bool,
    expected: Option<context::Expected>,
    result_type: Option<context::Expected>,
    child_context: Option<(context::Route, context::Expected)>,
    call: Option<calls::BoundCall<'a, 'b>>,
    postfix: Option<members::Postfix<'a>>,
    outer_graph: Option<OuterBody>,
    function: Option<Node<'a>>,
    match_subject: Option<Node<'a>>,
    comprehension: Option<collections::Comprehension<'a>>,
    multiple: Option<multiple::Multiple<'a>>,
    place_only: bool,
    path: values::Path<'a>,
}

/// Checker state suspended while visiting a nested function or closure.
struct OuterBody {
    graph: Graph,
    block: BlockId,
    first_join: usize,
    first_scope: usize,
}

/// A loop or comprehension pattern waits until the iterable has been evaluated.
struct PendingPattern<'a> {
    target: Node<'a>,
    iterable: Node<'a>,
    ready: bool,
}

/// How a local binding may be updated after declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BindingKind {
    Variable,
    Fixed,
    Constant,
    TypeParameter,
}

/// The identity and current type of a local declaration.
#[derive(Clone)]
struct Binding<'a> {
    origin: Option<Token<'a>>,
    type_origin: Option<Token<'a>>,
    kind: BindingKind,
    state: TypeState,
    known: Option<Known>,
    callable: Option<callable_origins::CallableValue>,
}

type Scope<'a> = HashMap<&'a str, Binding<'a>>;

/// The visible local bindings and intermediate expression types of one declaration.
struct Body<'a, 'b> {
    source: &'b Arc<Source>,
    headers: &'b Headers<'a>,
    signatures: &'b HashMap<usize, Signature<'a>>,
    flexible_calls: &'b HashMap<ValueType, usize>,
    types: &'b TypeNames<'a>,
    records: &'b members::Records<'a>,
    operators: &'b rules::Operators<'a>,
    checked: &'b mut Checked,
    syntax_errors: &'b [u32],
    #[cfg(feature = "testing")]
    fault: fault::InBody<'a, 'b>,
    scopes: Vec<Scope<'a>>,
    states: States,
    conversions: HashMap<usize, ValueType>,
    inference: Inference<'a, 'b>,
    literals: literals::Literals<'a>,
    callable_origins: callable_origins::Origins,
    known: HashMap<usize, Known>,
    deferred: HashMap<Pending, deferred::Deferred<'a, 'b>>,
    deferred_diagnostics: Vec<Diagnostic>,
    type_messages: Vec<deferred::TypeMessage<'a, 'b>>,
    pending_errors: Vec<Option<std::ops::Range<u32>>>,
    arithmetic_prefixes: Vec<arithmetic::WaitingPrefix<'a>>,
    origins: HashMap<usize, Token<'a>>,
    access: access::Facts<'a>,
    cast_arguments: HashSet<usize>,
    graph: Graph,
    late_slot: Option<Pending>,
    late_operations: HashMap<Pending, Vec<flow::GraphEntry>>,
    block: BlockId,
    joins: Vec<joins::Join<'a>>,
    first_join: usize,
    first_scope: usize,
}

/// A visible name that can qualify a value but is not itself a value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NonValueName {
    Type,
    Module,
}

impl<'a, 'b> Body<'a, 'b> {
    fn check_uses(&mut self, declaration: Node<'a>) {
        use NodeKind::*;
        let mut levels: Vec<Frame<'a, 'b, _>> = Vec::new();
        let mut next = Some((declaration, None::<context::Expected>, 0, false));
        loop {
            if let Some((node, expected, entry, place_only)) = next.take() {
                self.block = entry;
                if let Some(parent) = levels.last() {
                    let enclosing = levels.iter().rev().nth(1).map(|frame| frame.node);
                    // `write T` has a parameter-shaped tree in either kind of
                    // brackets. Type arguments have already taken their own walk.
                    let write_index = parent.node.kind() == Parameter
                        && enclosing.is_some_and(|node| node.kind() == Brackets);
                    let annotation = if (!write_index && annotation_child(parent.node, node))
                        || self.type_operand(enclosing, parent.node, node)
                    {
                        self.check_annotation(node);
                        true
                    } else {
                        self.check_type_arguments(parent.node, node)
                    };
                    if annotation {
                        let parent = levels.last_mut().expect("annotation has a parent");
                        parent.path.completed(self, parent.node, node, Some(entry));
                        continue;
                    }
                    if (parent.node.kind() == Brackets || write_index)
                        && self.reject_non_value_use(node, None)
                    {
                        let parent = levels.last_mut().expect("an index has a parent");
                        parent.path.completed(self, parent.node, node, Some(entry));
                        continue;
                    }
                }
                let expected = expected
                    .as_ref()
                    .and_then(|expected| self.collection_context(node, expected))
                    .or(expected);
                match node.kind() {
                    Name => {
                        let name = node.text();
                        let mut identity = None;
                        if self.reject_non_value_use(node, levels.last().map(|frame| frame.node))
                            || (self.local(name).is_none()
                                && !self.headers.contains_key(name)
                                && self.report_later_type(node, false))
                        {
                            // Its own diagnostic is the answer for this occurrence.
                        } else if let Some(binding) = self.local(name) {
                            identity = binding.origin;
                            let known = binding.known;
                            let origin = binding.type_origin.or(binding.origin);
                            let state = binding.state.clone();
                            let has_callable_origin = binding.callable.is_some();
                            if let Some(origin) = origin {
                                self.origins.insert(node.id(), origin);
                                self.use_default_source(
                                    origin,
                                    levels.last().map(|frame| frame.node),
                                );
                            }
                            match state {
                                TypeState::Open(pending) => {
                                    self.remember_pending(node, pending);
                                    if let Some(expected) = expected
                                        .as_ref()
                                        .filter(|expected| expected.constrains_list())
                                    {
                                        self.apply_list_context(
                                            node,
                                            &expected.ty,
                                            expected.origin.clone(),
                                        );
                                    }
                                }
                                TypeState::Known(ty) => {
                                    self.remember(node, ty);
                                    if let Some(input) = self.inference_input(node) {
                                        self.inference.alias(node.range(), input);
                                    }
                                }
                                state => self.states.set(node, state),
                            }
                            self.remember_value(node, known);
                            if has_callable_origin {
                                self.read_callable(node, levels.last().map(|frame| frame.node));
                            }
                        } else if let Some(header) = self.headers.get(name) {
                            identity = Some(header.first);
                            let known = header.known;
                            self.origins.insert(node.id(), header.first);
                            let signature = self.named_signature(node);
                            let callee = levels
                                .last()
                                .is_some_and(|frame| call_base(frame.node, node));
                            if header.failed_constant_type
                                || header.failed_signature
                                || self.types.failed_type_name(name)
                                || signature.is_some_and(|signature| signature.failed_type)
                            {
                                self.states
                                    .set(node, TypeState::Failed(Failure::Declaration));
                            } else if callee
                                && (header.later.is_some()
                                    || header.overloads.is_some()
                                    || self.types.type_named(name).is_some())
                            {
                                self.states.set(node, TypeState::NoValue);
                            } else if let Some(module) = header.later {
                                self.leave_to(node, module);
                            } else if let Some(ty) =
                                header.constant_type.or_else(|| signature?.callable_type)
                            {
                                self.remember(node, ty);
                                if let Some(id) = self.named_signature_id(node) {
                                    self.callable_origins.save(
                                        node,
                                        Some(callable_origins::CallableValue::Function(id)),
                                    );
                                }
                            } else if header.overloads.is_some() {
                                self.leave_to(node, "M10");
                            } else {
                                self.states.set(node, TypeState::NoValue);
                            }
                            self.remember_value(node, known);
                        } else if name == "None" {
                            self.leave_to(node, "M6");
                        } else if builtin_use(node, levels.last().map(|frame| frame.node)) {
                            let base = levels
                                .last()
                                .is_some_and(|frame| chain_base(frame.node, node));
                            self.states.set(
                                node,
                                if base || builtin_type_name(name) {
                                    TypeState::NoValue
                                } else {
                                    TypeState::Later("M10")
                                },
                            );
                        } else if !has_syntax_error(node, self.syntax_errors) {
                            self.reject(
                                node,
                                Diagnostic::error("M2002", format!("Unknown name {name}"))
                                    .at(Span::new(self.source, node.range())),
                            );
                        }
                        self.states.expect(node);
                        self.observe_expression(node);
                        if let Some(identity) = identity {
                            self.access.names.insert(node.id(), identity);
                        }
                        if !place_only {
                            self.evaluate(node, identity.map(|name| name.range().start));
                        }
                        if let Some(parent) = levels.last_mut() {
                            parent.path.completed(self, parent.node, node, Some(entry));
                        }
                    }
                    Pack => {
                        // A pack in an expression's brackets needs generic expansion.
                        self.leave_to(node, "M7");
                        if let Some(parent) = levels.last_mut() {
                            parent.path.completed(self, parent.node, node, Some(entry));
                        }
                    }
                    Binary if self.reject_non_value_use(node, None) => {
                        if let Some(parent) = levels.last_mut() {
                            parent.path.completed(self, parent.node, node, Some(entry));
                        }
                    }
                    Error | Attribute | Import | Generics => {
                        if let Some(parent) = levels.last_mut() {
                            parent.path.completed(self, parent.node, node, Some(entry));
                        }
                    }
                    kind => {
                        let outer_graph = matches!(kind, Function | Closure).then(|| OuterBody {
                            graph: std::mem::replace(&mut self.graph, Graph::new()),
                            block: std::mem::replace(&mut self.block, 0),
                            first_join: std::mem::replace(&mut self.first_join, self.joins.len()),
                            first_scope: std::mem::replace(
                                &mut self.first_scope,
                                self.scopes.len(),
                            ),
                        });
                        let entry = self.block;
                        let in_body = matches!(kind, Function | Closure)
                            || levels
                                .last()
                                .is_some_and(|frame: &Frame<'_, '_, _>| frame.in_body);
                        let direct_function_suite = kind == Suite
                            && levels.last().is_some_and(|frame: &Frame<'_, '_, _>| {
                                frame.node.kind() == Function
                            });
                        let scope = !direct_function_suite
                            && matches!(
                                kind,
                                Function
                                    | Suite
                                    | Closure
                                    | Alias
                                    | Type
                                    | Record
                                    | Component
                                    | Trait
                                    | Enum
                                    | Predicate
                                    | For
                                    | Arm
                                    | Generator
                            );
                        if scope {
                            self.scopes.push(HashMap::new());
                            if let Some(module) = receiver_module(kind) {
                                self.implicit_receiver("Self", module);
                            }
                            if kind == Function
                                && declaration_name(node).is_some()
                                && !nodes(node)
                                    .any(|part| part.kind() == Modifier && part.text() == "static")
                                && let Some(module) = levels
                                    .iter()
                                    .rev()
                                    .take_while(|frame| {
                                        !matches!(frame.node.kind(), Function | Closure)
                                    })
                                    .find_map(|frame| receiver_module(frame.node.kind()))
                            {
                                self.implicit_receiver("self", module);
                            }
                            if kind == Suite
                                && let Some(name) =
                                    levels.last().and_then(|frame| with_binder(frame.node))
                            {
                                self.declare(name, BindingKind::Fixed, None);
                                self.defer_binding(name, "M6");
                            }
                            self.enter_scope(node);
                            if kind == Predicate
                                && let Some(ty) = levels
                                    .iter()
                                    .rev()
                                    .find(|frame| frame.node.kind() == Type)
                                    .and_then(|frame| declaration_name(frame.node))
                                    .and_then(|name| self.types.named_refinement_base(name.text()))
                            {
                                self.scopes
                                    .last_mut()
                                    .expect("predicate scope")
                                    .get_mut("value")
                                    .expect("predicate value")
                                    .state = TypeState::Known(ty);
                            }
                        }
                        if matches!(kind, If | Match) || joins::is_loop(kind) {
                            self.begin_join(node, entry, expected.as_ref());
                        }
                        let parent = levels.last();
                        let comprehension = (kind == Generator).then(|| {
                            collections::Comprehension::new(
                                node,
                                parent.map(|frame| frame.node),
                                levels.iter().rev().nth(1).map(|frame| frame.node),
                            )
                        });
                        let comprehension_key = comprehension.and_then(|parts| parts.key);
                        let match_suite =
                            kind == Suite && parent.is_some_and(|frame| frame.node.kind() == Match);
                        let match_subject = match kind {
                            Match => nodes(node).next(),
                            Suite if match_suite => parent.and_then(|frame| frame.match_subject),
                            Arm => parent.and_then(|frame| frame.match_subject),
                            _ => None,
                        };
                        let (mut skip, bind_after) = if in_body {
                            local_binding(node)
                        } else {
                            if kind == Field
                                && let Some(name) = words(node).next()
                            {
                                self.valid_value_name(name);
                            }
                            (None, None)
                        };
                        let damaged_initializer = (bind_after.is_some() || kind == Constant)
                            .then(|| damaged_initializer(node, self.syntax_errors))
                            .flatten();
                        let multiple = (kind == Assignment
                            && in_body
                            && !has_syntax_error(node, self.syntax_errors))
                        .then(|| multiple::Multiple::read(node))
                        .flatten();
                        if kind == Parameter && has_syntax_error(node, self.syntax_errors) {
                            skip = annotated_value(node).map(|(_, value)| value.id());
                        }
                        let mut pattern = None;
                        if let Some((cast, _)) = self.visible_cast(node) {
                            self.cast_arguments.insert(cast.arguments.id());
                        }
                        if matches!(kind, For | Arm | Clause) {
                            let mut parts = nodes(node);
                            if let Some(target) = parts.next() {
                                skip = Some(target.id());
                                if kind == Arm {
                                    let state = if target.kind() == Name {
                                        match_subject.map_or(TypeState::Missing, |subject| {
                                            self.type_state(subject)
                                        })
                                    } else {
                                        TypeState::Later("M6")
                                    };
                                    self.bind_pattern(target, state, true, None);
                                } else if let Some(iterable) = parts.next().filter(|iterable| {
                                    !matches!(iterable.kind(), Suite | Error)
                                        && !has_syntax_error(*iterable, self.syntax_errors)
                                }) {
                                    pattern = Some(PendingPattern {
                                        target,
                                        iterable,
                                        ready: false,
                                    });
                                } else {
                                    self.bind_pattern(
                                        target,
                                        TypeState::Failed(Failure::Syntax),
                                        false,
                                        None,
                                    );
                                }
                            }
                        }
                        let (result_type, expression_body) = match kind {
                            Function => {
                                let (result, body) = context::function_values(node);
                                let ty = if let Some(signature) = self.signatures.get(&node.id()) {
                                    signature.result
                                } else if declaration_name(node).is_none() {
                                    result.and_then(|ty| self.types.annotation(ty))
                                } else {
                                    result.map_or_else(
                                        || Some(ValueType::UNIT),
                                        |ty| self.types.annotation(ty),
                                    )
                                };
                                (
                                    ty.map(|ty| {
                                        let mut expected = context::Expected::literal(ty);
                                        expected.origin = result.map(Node::range);
                                        expected
                                    }),
                                    body,
                                )
                            }
                            Closure => (None, None),
                            _ => (
                                levels.last().and_then(|frame| frame.result_type.clone()),
                                None,
                            ),
                        };
                        let child_context = if let Some(key) = comprehension_key {
                            context::dictionary_context(
                                self.types,
                                key,
                                nodes(node).next(),
                                expected.as_ref(),
                            )
                        } else {
                            self.child_context(
                                node,
                                bind_after,
                                expected.as_ref(),
                                result_type.as_ref(),
                                expression_body,
                                match_suite,
                            )
                        };
                        let guard_miss = parent.and_then(|frame| frame.path.next_arm_block());
                        let call = levels
                            .last_mut()
                            .filter(|_| kind == Arguments)
                            .and_then(|frame| frame.postfix.as_mut())
                            .and_then(|postfix| postfix.bind(self, node));
                        let function = match kind {
                            Function => Some(node),
                            Closure => None,
                            _ => levels.last().and_then(|frame| frame.function),
                        };
                        let path = values::Path::new(
                            node,
                            entry,
                            self,
                            match_suite,
                            guard_miss,
                            multiple.is_none(),
                        );
                        levels.push(Frame {
                            node,
                            children: evaluation_children(
                                node,
                                multiple.as_ref().map(|parts| parts.values_start()),
                                comprehension_key,
                            )
                            .filter(move |child| {
                                damaged_initializer.is_none_or(|start| child.range().start < start)
                            }),
                            skip,
                            bind_after,
                            pattern,
                            scope,
                            in_body,
                            expected,
                            result_type,
                            child_context,
                            call,
                            postfix: (kind == Chain && !self.has_failure(node))
                                .then(|| members::Postfix::new(node))
                                .flatten(),
                            outer_graph,
                            function,
                            match_subject,
                            comprehension,
                            multiple,
                            place_only,
                            path,
                        });
                    }
                }
            }
            let Some(frame) = levels.last_mut() else {
                break;
            };
            // The iterable is the first non-pattern child. The binding becomes
            // visible to guards and the body only after that child is complete.
            if frame.pattern.as_ref().is_some_and(|pattern| pattern.ready) {
                let pattern = frame.pattern.take().expect("a pending loop pattern");
                let iterable = pattern.iterable;
                self.block = frame.path.end.unwrap_or_else(|| self.graph.detached());
                let inputs = self.open_inputs([iterable]);
                let item = if frame.node.kind() == NodeKind::For
                    && let Some(input) = self.inference_input(iterable)
                    && self.inference.has_form(input)
                {
                    self.inference
                        .read_dictionary_key(input)
                        .or_else(|| self.inference.read_element(input).map(TypeState::Open))
                } else {
                    None
                };
                let state = if let Some(item) = item {
                    item
                } else if !inputs.is_empty()
                    && indexing::as_range(iterable).is_none()
                    && !self.open_iterable_refused(iterable)
                {
                    let output = self.defer(inputs, move |body| body.iterable_element(iterable));
                    TypeState::Open(output)
                } else {
                    TypeState::checked(self.iterable_element(iterable))
                };
                if matches!(state, TypeState::Known(_))
                    && let Some(range) = indexing::as_range(iterable)
                {
                    self.remember_range_default(pattern.target, range);
                }
                if frame.node.kind() == NodeKind::Clause {
                    frame.path.start_iteration(self);
                    self.block = frame.path.end.unwrap_or_else(|| self.graph.detached());
                }
                self.bind_pattern(
                    pattern.target,
                    state,
                    frame.node.kind() == NodeKind::Clause,
                    Some(iterable),
                );
            }
            let child = frame.children.next();
            if let Some(postfix) = &mut frame.postfix {
                if let Some(block) = frame.path.end {
                    self.block = block;
                }
                let reachable = frame
                    .path
                    .end
                    .is_some_and(|block| self.graph.reachable(block));
                postfix.next(self, child, reachable);
            }
            if child.is_none()
                && let Some(multiple) = &mut frame.multiple
                && let Some(place) = multiple.next_place(self, frame.path.end)
            {
                let entry = frame.path.enter(self, frame.node, place);
                next = Some((place, None, entry, true));
                continue;
            }
            match child {
                Some(node)
                    if frame.skip != Some(node.id())
                        && !(node.kind() == Argument
                            && self.cast_arguments.contains(&frame.node.id())) =>
                {
                    if let Some(pattern) = &mut frame.pattern {
                        pattern.ready = node.id() == pattern.iterable.id();
                    }
                    let expected = frame
                        .multiple
                        .as_ref()
                        .and_then(|multiple| multiple.context(self, node))
                        .or_else(|| {
                            if matches!(frame.node.kind(), Field | Constant | Parameter)
                                && annotated_value(frame.node)
                                    .is_some_and(|(annotation, _)| self.has_failure(annotation))
                            {
                                return None;
                            }
                            frame
                                .child_context
                                .as_ref()
                                .and_then(|(route, expected)| route.expected(node, expected))
                        })
                        .or_else(|| frame.call.as_mut().and_then(|call| call.context(node)))
                        .or_else(|| self.fixed_assignment_context(frame.node, node));
                    let entry = frame.path.enter(self, frame.node, node);
                    if frame.node.kind() == For && node.kind() == Suite {
                        self.initialize_iteration(entry);
                    }
                    let place_only = frame.place_only && frame.node.kind() == Paren
                        || frame.node.kind() == Assignment
                            && context::assignment(frame.node).is_some_and(|(target, op, _)| {
                                op.text() == "=" && target.id() == node.id()
                            });
                    next = Some((node, expected, entry, place_only));
                }
                Some(_) => {}
                None => {
                    let mut frame = levels.pop().expect("the current frame exists");
                    let kind = frame.node.kind();
                    frame.path.finish(self, frame.node);
                    let mut end = frame.path.end;
                    if joins::is_loop(kind) || matches!(kind, If | Match) {
                        if kind == If {
                            self.join_implicit_edge(end);
                        }
                        end = self.finish_join();
                    }
                    self.block = end.unwrap_or_else(|| self.graph.detached());
                    if let Some(call) = frame.call {
                        self.check_arguments(frame.node, call);
                    }
                    let reachable = end.is_some_and(|block| self.graph.reachable(block));
                    if frame.multiple.is_none() {
                        let postfix = frame.postfix.and_then(|postfix| postfix.result(self));
                        let range_site = matches!(kind, Range | Paren)
                            .then(|| {
                                levels
                                    .iter()
                                    .rev()
                                    .find(|parent| parent.node.kind() != Paren)
                            })
                            .flatten();
                        let slice = range_site.is_some_and(|parent| parent.node.kind() == Brackets)
                            && indexing::as_range(frame.node).is_some();
                        let iterated = range_site.is_some_and(|parent| {
                            parent.pattern.as_ref().is_some_and(|pattern| pattern.ready)
                        });
                        if slice {
                            self.states.set(frame.node, TypeState::NoValue);
                        } else if kind == Parameter
                            && levels
                                .last()
                                .is_some_and(|parent| parent.node.kind() == Brackets)
                        {
                            let cause = if has_syntax_error(frame.node, self.syntax_errors) {
                                Failure::Syntax
                            } else if let Some(cause) = self.failed_operand(nodes(frame.node)) {
                                cause
                            } else {
                                self.index_error(
                                    frame.node.range(),
                                    "An index cannot begin with write".to_owned(),
                                )
                            };
                            self.mark_failed(frame.node, cause);
                        } else if kind == Range {
                            let state = self.finish_range(frame.node, iterated);
                            self.states.set(frame.node, state);
                            self.states.expect(frame.node);
                            if !iterated {
                                self.evaluate(frame.node, None);
                            }
                        } else {
                            self.finish(
                                frame.node,
                                frame.bind_after,
                                frame.expected.as_ref(),
                                postfix,
                                reachable,
                                frame.comprehension,
                            );
                            if kind != Loop
                                && value_expression(frame.node)
                                && !frame.place_only
                                && frame.outer_graph.is_none()
                            {
                                self.evaluate(frame.node, None);
                            }
                        }
                        self.save_callable_expression(frame.node);
                    }
                    if frame.scope
                        && let Some(block) = end
                    {
                        let for_suite = kind == Suite
                            && levels
                                .last()
                                .is_some_and(|parent| parent.node.kind() == For);
                        let count = 1 + usize::from(for_suite);
                        let range = frame.node.range();
                        let at = if kind == Function {
                            context::function_values(frame.node)
                                .1
                                .map_or(range.end..range.end, |value| value.range())
                        } else {
                            range.end..range.end
                        };
                        self.leave_scopes(block, at, self.scopes.len() - count);
                    }
                    end = end.and_then(|block| self.finish_edge(frame.node, frame.function, block));
                    if end.is_none() && frame.outer_graph.is_none() {
                        self.states.set(frame.node, TypeState::Never);
                    }
                    if !self.has_failure(frame.node)
                        && let Some(failure) = self.failed_operand(nodes(frame.node))
                    {
                        self.states.set(frame.node, TypeState::Failed(failure));
                    }
                    if self.has_failure(frame.node) {
                        self.abandon_failed_literal_inputs(frame.node);
                    }
                    if frame.scope {
                        self.scopes.pop();
                    }
                    self.settle_open_types();
                    if let Some(outer) = frame.outer_graph {
                        let mut graph = std::mem::replace(&mut self.graph, outer.graph);
                        let inline = value_expression(frame.node);
                        graph.inline = inline;
                        graph.short_closure = kind == Closure;
                        graph.function = (kind == Function)
                            .then(|| declaration_name(frame.node))
                            .flatten()
                            .map(|name| name.range().start);
                        let body = self.checked.bodies.len();
                        self.checked.bodies.push((frame.node.range(), graph));
                        self.block = outer.block;
                        self.first_join = outer.first_join;
                        self.first_scope = outer.first_scope;
                        if inline {
                            self.graph_entry(flow::GraphEntry::Closure {
                                block: outer.block,
                                body,
                            });
                            self.evaluate(frame.node, None);
                        }
                        end = Some(outer.block);
                    }
                    if let Some(parent) = levels.last_mut() {
                        if parent.node.kind() == NodeKind::Generator && kind == NodeKind::Clause {
                            parent.path.take_iterations(&mut frame.path);
                        }
                        parent.path.completed(self, parent.node, frame.node, end);
                    }
                }
            }
        }
    }

    fn local(&self, name: &str) -> Option<&Binding<'a>> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    fn enter_scope(&mut self, node: Node<'a>) {
        use NodeKind::{Attribute, Closure, Function, Generics, Parameter, Parameters, Predicate};
        if let Some(generics) = child(node, Generics) {
            for name in nodes(generics).filter_map(|item| words(item).next()) {
                self.declare(name, BindingKind::TypeParameter, None);
            }
        }
        if matches!(node.kind(), Function | Closure) {
            if node.kind() == Function {
                if let Some(signature) = self.signatures.get(&node.id()) {
                    self.declare_parameters(node, signature);
                    return;
                }
                if let Some(signature) =
                    Signature::read(node, self.types, self.syntax_errors, |name| {
                        self.local(name).is_some()
                    })
                {
                    self.declare_parameters(node, &signature);
                    return;
                }
            }
            if let Some(parameters) = child(node, Parameters) {
                for parameter in nodes(parameters).filter(|item| item.kind() == Parameter) {
                    if let Some(name) = words(parameter).last() {
                        if !self.valid_value_name(name) {
                            continue;
                        }
                        if self.shadowed_constant(name.text()).is_some() {
                            self.declare(name, BindingKind::Fixed, None);
                            continue;
                        }
                        if name.text() == "_" {
                            continue;
                        }
                        let annotation = nodes(parameter).find(|node| node.kind() != Attribute);
                        let ty =
                            annotation.and_then(|annotation| self.types.annotation(annotation));
                        let word = words(parameter)
                            .next()
                            .filter(|word| word.text() != name.text());
                        let variadic = tokens(parameter).any(|token| token.text() == "*");
                        self.record_parameter(node, name, word, ty, annotation, variadic);
                        // For closures and recovered headers, keep the first binding.
                        let scope = self.scopes.last_mut().expect("function scope");
                        scope.entry(name.text()).or_insert(Binding {
                            origin: Some(name),
                            type_origin: None,
                            kind: BindingKind::Fixed,
                            state: ty.map_or(
                                if node.kind() == Closure {
                                    TypeState::Later("M10")
                                } else {
                                    TypeState::Missing
                                },
                                TypeState::Known,
                            ),
                            known: None,
                            callable: None,
                        });
                    }
                }
            } else if node.kind() == Closure
                && let Some(binder) = words(node).last()
            {
                self.declare(binder, BindingKind::Fixed, None);
                self.defer_binding(binder, "M10");
            }
        } else if node.kind() == Predicate {
            self.scopes.last_mut().expect("predicate scope").insert(
                "value",
                Binding {
                    origin: None,
                    type_origin: None,
                    kind: BindingKind::Fixed,
                    state: TypeState::Missing,
                    known: None,
                    callable: None,
                },
            );
        }
    }

    fn implicit_receiver(&mut self, name: &'a str, module: &'static str) {
        self.scopes.last_mut().expect("receiver scope").insert(
            name,
            Binding {
                origin: None,
                type_origin: None,
                kind: BindingKind::Fixed,
                state: TypeState::Later(module),
                known: None,
                callable: None,
            },
        );
    }

    fn declared_here(&mut self, name: Token<'a>) -> Option<&mut Binding<'a>> {
        self.scopes
            .last_mut()?
            .get_mut(name.text())
            .filter(|binding| {
                binding
                    .origin
                    .is_some_and(|origin| origin.range() == name.range())
            })
    }

    fn defer_binding(&mut self, name: Token<'a>, module: &'static str) {
        if let Some(binding) = self.declared_here(name)
            && !matches!(binding.state, TypeState::Failed(_))
        {
            binding.state = TypeState::Later(module);
            self.save_binding_use(name, TypeState::Later(module));
        }
    }

    fn save_binding_use(&mut self, name: Token<'a>, state: TypeState) -> Site {
        let range = name.range();
        let site = Site::Binding(range.start);
        self.states.set_site(site, range.clone(), state);
        self.states.observe(range, site);
        site
    }

    fn bind_pattern(
        &mut self,
        pattern: Node<'a>,
        state: TypeState,
        initialized: bool,
        iterable: Option<Node<'a>>,
    ) {
        let mut pending = vec![(pattern, state)];
        while let Some((node, state)) = pending.pop() {
            match node.kind() {
                NodeKind::Name => {
                    if let Some(name) = words(node).next() {
                        let ty = match &state {
                            TypeState::Known(ty) => Some(*ty),
                            _ => None,
                        };
                        if self.declare(name, BindingKind::Fixed, ty)
                            && let Some(binding) = self.declared_here(name)
                        {
                            binding.state = state.clone();
                            self.save_binding_use(name, state);
                            if let Some(iterable) = iterable {
                                self.access.iterations.insert(name.range().start, iterable);
                            }
                            if initialized {
                                self.access.initialized.insert(name.range().start);
                            }
                        }
                    }
                }
                NodeKind::Paren => pending.extend(nodes(node).map(|child| (child, state.clone()))),
                NodeKind::Arguments | NodeKind::Argument | NodeKind::Destructure => {
                    let start = pending.len();
                    pending.extend(nodes(node).map(|child| {
                        (
                            child,
                            match state {
                                TypeState::Failed(_) | TypeState::Later(_) | TypeState::Never => {
                                    state.clone()
                                }
                                _ => TypeState::Later("M6"),
                            },
                        )
                    }));
                    pending[start..].reverse();
                }
                NodeKind::Tuple => {
                    let targets: Vec<_> = nodes(node).collect();
                    let parts = self.project_parts(state, targets.len(), node.range());
                    pending.extend(targets.into_iter().zip(parts).rev());
                }
                NodeKind::Alternatives => {
                    if let Some(first) = nodes(node).next() {
                        pending.push((first, state));
                    }
                }
                _ => {}
            }
        }
    }

    fn declare(&mut self, name: Token<'a>, kind: BindingKind, ty: Option<ValueType>) -> bool {
        let spelling = name.text();
        if spelling == "_" || self.scopes.is_empty() {
            return false;
        }
        if kind == BindingKind::Fixed && !self.valid_value_name(name) {
            return false;
        }
        let same_block = self.scopes.last().and_then(|scope| scope.get(spelling));
        let conflict = same_block
            .and_then(|binding| binding.origin)
            .map(|origin| (origin, false))
            .or_else(|| {
                self.shadowed_constant(spelling)
                    .map(|origin| (origin, true))
            });
        if let Some((origin, shadowing)) = conflict {
            let message = if shadowing {
                format!("Cannot shadow constant {spelling}")
            } else {
                format!("Duplicate declaration of {spelling}")
            };
            self.checked.diagnostics.push(
                Diagnostic::error("M2003", message)
                    .at(Span::new(self.source, name.range()))
                    .with_related(
                        "First declared here",
                        Span::new(self.source, origin.range()),
                    ),
            );
            return false;
        }
        let state = if kind == BindingKind::TypeParameter {
            TypeState::Later("M7")
        } else {
            let state = ty.map_or(TypeState::Missing, TypeState::Known);
            let site = self.save_binding_use(name, state.clone());
            self.operation(
                OperationKind::Declare,
                name.range(),
                Some(name.range().start),
                OperationType::At(site),
            );
            state
        };
        self.scopes.last_mut().expect("declaration scope").insert(
            spelling,
            Binding {
                origin: Some(name),
                type_origin: None,
                kind,
                state,
                known: None,
                callable: None,
            },
        );
        true
    }

    fn shadowed_constant(&self, name: &str) -> Option<Token<'a>> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| {
                scope
                    .get(name)
                    .filter(|binding| binding.kind == BindingKind::Constant)?
                    .origin
            })
            .or_else(|| {
                self.headers
                    .get(name)
                    .filter(|header| header.constant)
                    .map(|header| header.first)
            })
    }

    fn remember(&mut self, node: Node<'_>, ty: ValueType) {
        if matches!(
            self.states.at(node),
            TypeState::Failed(_) | TypeState::Never | TypeState::Later(_)
        ) {
            return;
        }
        self.states.set(node, TypeState::Known(ty));
        self.observe_expression(node);
    }

    fn remember_pending(&mut self, node: Node<'_>, pending: Pending) {
        if matches!(
            self.states.at(node),
            TypeState::Failed(_) | TypeState::Never | TypeState::Later(_)
        ) {
            return;
        }
        self.states.set(node, TypeState::Open(pending));
        self.observe_expression(node);
    }

    /// Read the original open value even after its type became known.
    fn inference_input(&self, node: Node<'_>) -> Option<Pending> {
        match self.states.at(node) {
            TypeState::Open(input) => Some(input),
            TypeState::Known(_) => self.inference.alias_at(node.range()).or_else(|| {
                let origin = self.origins.get(&node.id())?;
                self.inference.alias_at(origin.range())
            }),
            _ => None,
        }
    }

    fn observe_expression(&mut self, node: Node<'_>) {
        if matches!(node.kind(), NodeKind::Name | NodeKind::Literal)
            && self.literals.site(node).is_none()
        {
            self.states
                .observe(node.range(), Site::Expression(node.id()));
        }
    }

    fn type_state(&self, node: Node<'_>) -> TypeState {
        self.states.at(node).resolve(&self.inference)
    }

    fn has_failure(&self, node: Node<'_>) -> bool {
        matches!(self.type_state(node), TypeState::Failed(_))
    }

    fn failed_operand<'n>(&self, mut operands: impl Iterator<Item = Node<'n>>) -> Option<Failure> {
        operands.find_map(|child| match self.type_state(child) {
            TypeState::Failed(cause) => Some(cause),
            _ => None,
        })
    }

    fn failure(&self, node: Node<'_>) -> Option<Failure> {
        match self.type_state(node) {
            TypeState::Failed(cause) => Some(cause),
            _ if has_syntax_error(node, self.syntax_errors) => Some(Failure::Syntax),
            _ => None,
        }
    }

    fn mark_failed(&mut self, node: Node<'_>, cause: Failure) {
        if !self.has_failure(node) {
            self.states.set(node, TypeState::Failed(cause));
        }
    }

    fn report_error(&mut self, error: Diagnostic) -> Failure {
        crate::states::report_error(self.checked, error)
    }

    fn reject(&mut self, node: Node<'_>, error: Diagnostic) {
        let cause = self.report_error(error);
        self.mark_failed(node, cause);
    }

    fn carry_failure(&mut self, node: Node<'_>, from: Node<'_>) {
        let cause = self.failure(from).unwrap_or(Failure::Unreported);
        self.mark_failed(node, cause);
    }

    fn place_answer(&mut self, node: Node<'_>, answer: CheckResult) -> Option<ValueType> {
        match answer {
            Ok(ty) => Some(ty),
            Err(Stop::Open(input)) => {
                self.remember_pending(node, input);
                None
            }
            Err(Stop::Later(module)) => {
                self.leave_to(node, module);
                None
            }
            Err(stop) => {
                self.states.set(node, TypeState::checked(Err(stop)));
                None
            }
        }
    }

    fn non_value_name(&self, name: &str) -> Option<NonValueName> {
        if let Some(binding) = self.local(name) {
            return (binding.kind == BindingKind::TypeParameter).then_some(NonValueName::Type);
        }
        if let Some(header) = self.headers.get(name) {
            return if header.imported_module {
                Some(NonValueName::Module)
            } else {
                self.types
                    .is_declared_type(name)
                    .then_some(NonValueName::Type)
            };
        }
        if builtin_module(name) {
            Some(NonValueName::Module)
        } else {
            builtin_type_name(name).then_some(NonValueName::Type)
        }
    }

    /// A complete name or type-shaped form can stand only where its parent
    /// accepts a qualifier, a constructor, or a type argument.
    fn reject_non_value_use(&mut self, form: Node<'a>, parent: Option<Node<'a>>) -> bool {
        let head = if form.kind() == NodeKind::Name {
            Some(form)
        } else {
            self.type_union_head(form)
        };
        let Some(head) = head else { return false };
        let name = head.text();
        let Some(kind) = self.non_value_name(name) else {
            return false;
        };
        if self.types.failed_type_name(name)
            || parent.is_some_and(|parent| allows_non_value(parent, form, kind))
        {
            return false;
        }
        self.reject_non_value(head, kind);
        if form.id() != head.id() {
            self.carry_failure(form, head);
        }
        true
    }

    fn reject_non_value(&mut self, node: Node<'a>, kind: NonValueName) {
        let name = node.text();
        let form = if kind == NonValueName::Type {
            "type"
        } else {
            "module"
        };
        let mut error = Diagnostic::error("M2035", format!("{name} is a {form}, not a value"))
            .at(Span::new(self.source, node.range()));
        if kind == NonValueName::Type {
            if let Some(variant) = self.types.first_variant(name) {
                error = error.with_help(format!("Name a variant, such as {name}.{variant}."));
            } else if self.records.has_type(&self.types.named(name)) {
                error = error.with_help(format!("Call it to make one, such as {name}(...)."));
            }
        }
        self.reject(node, error);
    }

    fn type_union_head(&self, node: Node<'a>) -> Option<Node<'a>> {
        let mut work = vec![node];
        let mut first: Option<Node<'a>> = None;
        while let Some(part) = work.pop() {
            match part.kind() {
                NodeKind::Binary if tokens(part).all(|op| op.text() == "|") => {
                    work.extend(nodes(part))
                }
                NodeKind::Paren => work.push(nodes(part).next()?),
                NodeKind::Chain => {
                    let mut links = nodes(part);
                    let base = links.next().filter(|base| base.kind() == NodeKind::Name)?;
                    if links.any(|link| link.kind() != NodeKind::Brackets)
                        || tokens(part).any(|token| !matches!(token.text(), "?" | "??"))
                    {
                        return None;
                    }
                    work.push(base);
                }
                NodeKind::Name
                    if self.non_value_name(part.text()) == Some(NonValueName::Type)
                        && !self.types.failed_type_name(part.text()) =>
                {
                    if first.is_none_or(|prior| part.range().start < prior.range().start) {
                        first = Some(part);
                    }
                }
                _ => return None,
            }
        }
        first
    }

    fn type_operand(&self, enclosing: Option<Node<'a>>, parent: Node<'a>, node: Node<'a>) -> bool {
        enclosing.is_some_and(|chain| {
            if chain.kind() != NodeKind::Chain || parent.kind() != NodeKind::Arguments {
                return false;
            }
            let mut links = nodes(chain);
            links.next().is_some_and(|base| {
                base.kind() == NodeKind::Name
                    && matches!(base.text(), "sizeof" | "alignof")
                    && self.local(base.text()).is_none()
                    && !self.headers.contains_key(base.text())
            }) && links.next().is_some_and(|first| first.id() == parent.id())
                && nodes(parent)
                    .next()
                    .is_some_and(|first| first.id() == node.id())
                && node.kind() != NodeKind::Argument
        })
    }

    /// Brackets after a type or a known generic callee contain type arguments, not values.
    fn check_type_arguments(&mut self, chain: Node<'a>, group: Node<'a>) -> bool {
        if chain.kind() != NodeKind::Chain || group.kind() != NodeKind::Brackets {
            return false;
        }
        let mut links = nodes(chain);
        let Some(base) = links.next().filter(|base| base.kind() == NodeKind::Name) else {
            return false;
        };
        let name = base.text();
        let Some(first) = links.next() else {
            return false;
        };
        let direct = first.id() == group.id();
        let non_value = self.non_value_name(name);
        let arguments = (direct && non_value == Some(NonValueName::Type))
            || (direct && self.named_signature(base).is_some_and(|sig| sig.generic))
            || (direct
                && self.local(name).is_none()
                && !self.headers.contains_key(name)
                && explicit_type_prelude(name))
            || (first.kind() == NodeKind::Member
                && non_value.is_some()
                && links.next().is_some_and(|next| next.id() == group.id()));
        if !arguments {
            return false;
        }
        self.states.set(group, TypeState::NoValue);
        if !self.has_failure(base) {
            for (i, item) in nodes(group).enumerate() {
                let position = TypePosition::argument(direct.then_some(name), i, item);
                self.check_type_position(item, position);
                if self.has_failure(item) {
                    self.carry_failure(group, item);
                }
            }
        }
        true
    }

    fn check_annotation(&mut self, annotation: Node<'a>) {
        self.check_type_position(annotation, TypePosition::Type);
    }

    fn check_type_position(&mut self, annotation: Node<'a>, position: TypePosition) {
        let mut failed = None;
        self.states.set(annotation, TypeState::NoValue);
        for (node, position) in type_positions(annotation, position) {
            if has_syntax_error(node, self.syntax_errors) {
                continue;
            }
            let name = node.text();
            if (position == TypePosition::Placement
                || (!position.is_dimension()
                    && self.local(name).is_none()
                    && !self.headers.contains_key(name)))
                && self.report_later_type(node, position == TypePosition::Placement)
            {
                failed = self.failure(node);
                continue;
            }
            let local = self.local(name);
            let invalid = if let Some(binding) = local {
                (!position.is_dimension()
                    && binding.kind != BindingKind::TypeParameter
                    && !(name == "Self" && binding.origin.is_none()))
                .then_some((
                    binding.origin,
                    if binding.kind == BindingKind::Constant {
                        "constant"
                    } else {
                        "variable"
                    },
                ))
            } else {
                self.types.value_name_in_type(name, position)
            };
            let diagnostic = if let Some((declared, kind)) = invalid {
                let mut error =
                    Diagnostic::error("M2036", format!("{name} is a {kind}, not a type"))
                        .at(Span::new(self.source, node.range()));
                if let Some(declared) = declared {
                    error = error
                        .with_related("Declared here", Span::new(self.source, declared.range()));
                }
                Some(error)
            } else if local.is_none() && !builtin(name) && !self.headers.contains_key(name) {
                Some(
                    Diagnostic::error("M2002", format!("Unknown name {name}"))
                        .at(Span::new(self.source, node.range())),
                )
            } else if local.is_some() || !self.types.failed_type_name(name) {
                continue;
            } else {
                None
            };
            let cause = diagnostic.map_or(Failure::Declaration, |error| self.report_error(error));
            self.mark_failed(node, cause);
            failed = Some(cause);
        }
        if let Some(cause) = failed {
            self.mark_failed(annotation, cause);
        }
    }

    fn report_later_type(&mut self, node: Node<'a>, placement: bool) -> bool {
        let Some(diagnostic) = crate::availability::later_type(self.source, node, placement) else {
            return false;
        };
        let cause = if has_syntax_error(node, self.syntax_errors) {
            Failure::Syntax
        } else {
            self.report_error(diagnostic)
        };
        self.mark_failed(node, cause);
        true
    }

    fn never(&self, node: Node<'_>) -> bool {
        matches!(self.type_state(node), TypeState::Never)
    }

    fn finish(
        &mut self,
        node: Node<'a>,
        bind_after: Option<Token<'a>>,
        expected: Option<&context::Expected>,
        postfix: Option<ValueType>,
        reachable: bool,
        comprehension: Option<collections::Comprehension<'a>>,
    ) {
        if matches!(
            node.kind(),
            NodeKind::Field | NodeKind::Constant | NodeKind::Parameter
        ) {
            self.abandon_damaged_initializer(node);
        }
        if (node.kind() == NodeKind::Assignment || bind_after.is_some())
            && has_syntax_error(node, self.syntax_errors)
        {
            if let Some(name) = bind_after
                && damaged_initializer(node, self.syntax_errors).is_some()
            {
                self.recover_binding(node.kind(), name);
            }
            return;
        }
        if node.kind() == NodeKind::Assignment {
            if self.constant_assignment(node) {
                return;
            }
            if bind_after.is_none() {
                self.fixed_assignment(node, reachable);
            }
        }
        if let Some(name) = bind_after {
            let mut children = nodes(node);
            let Some(kind) = self.binding_kind(name) else {
                return;
            };
            if node.kind() == NodeKind::Field {
                let annotation = children.next();
                let ty = annotation
                    .filter(|&annotation| !self.has_failure(annotation))
                    .and_then(|annotation| self.types.annotation(annotation));
                let failed_type = annotation.is_some() && ty.is_none();
                let initializer = children.next();
                #[cfg(feature = "testing")]
                if let Some(value) = initializer {
                    self.fault.record(name, value);
                }
                let known =
                    initializer.and_then(|value| self.initializer_value(name, value, ty.as_ref()?));
                let callable = initializer.and_then(|value| {
                    matches!(self.type_state(value), TypeState::Known(actual) if ty.is_some_and(|ty| self.types.same(actual, ty)))
                        .then(|| self.callable_origins.at(value)).flatten()
                });
                if kind == BindingKind::Constant && !tokens(node).any(|token| token.text() == "=") {
                    self.checked.diagnostics.push(
                        Diagnostic::error(
                            "M2006",
                            format!("Constant {} needs an initializer", name.text()),
                        )
                        .at(Span::new(self.source, name.range())),
                    );
                }
                let declared = self.declare(name, kind, ty);
                if initializer.is_some() {
                    self.access.initialized.insert(name.range().start);
                } else if declared {
                    self.graph_entry(flow::GraphEntry::Uninitialized {
                        block: self.block,
                        name: name.range(),
                    });
                }
                if let Some(binding) = self
                    .scopes
                    .last_mut()
                    .and_then(|scope| scope.get_mut(name.text()))
                    && binding
                        .origin
                        .is_some_and(|origin| origin.range() == name.range())
                {
                    if failed_type {
                        binding.state = TypeState::Failed(Failure::Declaration);
                    }
                    binding.known = known.filter(|_| kind == BindingKind::Constant);
                    binding.callable = callable;
                }
            } else if let Some(rhs) = children.nth(1) {
                #[cfg(feature = "testing")]
                self.fault.record(name, rhs);
                self.assign(name, kind, rhs);
            }
        }
        if self.requires_never_operand(node) {
            self.states.set(node, TypeState::Never);
            if value_expression(node) {
                self.states.expect(node);
            }
            return;
        }
        let ty = match node.kind() {
            NodeKind::Chain => postfix,
            NodeKind::Paren | NodeKind::Prefix => nodes(node).next().and_then(|value| {
                if node.kind() == NodeKind::Prefix
                    && let Some(module) = values::prefix_module(node)
                {
                    self.leave_to(node, module);
                    return None;
                }
                self.wrapped_literal(node, value);
                if node.kind() == NodeKind::Paren {
                    if let Some(origin) = self.origins.get(&value.id()).copied() {
                        self.origins.insert(node.id(), origin);
                    }
                    if let TypeState::Open(pending) = self.states.at(value) {
                        self.remember_pending(node, pending);
                    }
                    if let Some(input) = self.inference_input(value) {
                        self.inference.alias(node.range(), input);
                    }
                } else if !(values::list_rejecting_prefix(node)
                    && self.open_list_shape(value).is_some())
                    && self.defer_value(node, [value], move |body| {
                        body.unary_or_paren(node, value, reachable)
                    })
                {
                    return None;
                }
                let answer = self.unary_or_paren(node, value, reachable);
                self.place_answer(node, answer)
            }),
            NodeKind::Literal if node.text() == "None" => {
                self.leave_to(node, "M6");
                None
            }
            NodeKind::Literal => self.literal(node),
            NodeKind::Binary if values::logical(node).is_some() => {
                if !nodes(node).any(|operand| self.open_list_shape(operand).is_some())
                    && self.defer_value(node, nodes(node), move |body| body.check_logic(node))
                {
                    None
                } else {
                    let answer = self.check_logic(node);
                    self.place_answer(node, answer)
                }
            }
            NodeKind::Binary
                if tokens(node)
                    .next()
                    .is_some_and(|token| token.text() == "??") =>
            {
                if nodes(node)
                    .next()
                    .is_some_and(|value| self.open_list_shape(value).is_none())
                    && self.defer_value(node, nodes(node).take(1), move |body| {
                        body.check_fallback(node)
                    })
                {
                    None
                } else {
                    let answer = self.check_fallback(node);
                    self.place_answer(node, answer)
                }
            }
            NodeKind::Binary => {
                if let TypeState::Later(module) = self.first_later(nodes(node)) {
                    self.hold_peer_literals(nodes(node), module);
                    self.leave_to(node, module);
                    return;
                }
                let expected = expected
                    .filter(|expected| !matches!(expected.direct, context::Direct::Compound { .. }))
                    .map(|expected| expected.ty);
                self.check_arithmetic(node, expected, reachable)
            }
            NodeKind::Comparison
                if !matches!(
                    self.type_state(node),
                    TypeState::Later(_) | TypeState::Open(_)
                ) =>
            {
                Some(ValueType::BOOL)
            }
            NodeKind::Conditional
            | NodeKind::Match
            | NodeKind::List
            | NodeKind::Set
            | NodeKind::Tuple
            | NodeKind::Dict => self.finish_value(node, expected),
            NodeKind::Generator => {
                self.finish_generator(node, comprehension.expect("generator frame"), expected)
            }
            NodeKind::If | NodeKind::ElseIf | NodeKind::While => {
                if let Some(condition) = nodes(node).next() {
                    self.check_condition(condition);
                }
                None
            }
            NodeKind::Arm | NodeKind::Clause => {
                for condition in conditions::guards(node) {
                    self.check_condition(condition);
                }
                None
            }
            NodeKind::Break | NodeKind::Continue => {
                self.check_loop_jump(node);
                None
            }
            NodeKind::Function if declaration_name(node).is_none() => {
                let ty = context::function_values(node).0.and_then(|_| {
                    let signature =
                        Signature::read(node, self.types, self.syntax_errors, |name| {
                            self.local(name).is_some()
                        })?;
                    // M10 checks anonymous functions with a calling convention.
                    (!signature.has_flexible_inputs())
                        .then_some(signature.callable_type)
                        .flatten()
                });
                if ty.is_none() {
                    self.leave_to(node, "M10");
                }
                ty
            }
            NodeKind::Closure => {
                self.leave_to(node, "M10");
                None
            }
            NodeKind::Launch => {
                self.leave_to(node, "M19");
                None
            }
            NodeKind::Interpolated => Some(ValueType::STR),
            NodeKind::Parameter => {
                self.check_default(node);
                None
            }
            _ => None,
        };
        if let Some(ty) = ty {
            self.remember(node, ty);
            if node.kind() == NodeKind::List
                && let Some(generator) = nodes(node)
                    .next()
                    .filter(|part| part.kind() == NodeKind::Generator)
                && let Some(source) = collections::passthrough_source(generator)
                && let Some(input) = self.inference_input(source)
            {
                self.inference.alias(node.range(), input);
            }
        } else {
            self.inherit_undecided(node);
        }
        if let Some(expected) = expected {
            self.select_literal(node, expected);
            if expected.constrains_list() {
                self.apply_list_context(node, &expected.ty, expected.origin.clone());
            }
        }
        if value_expression(node) {
            self.states.expect(node);
        } else if matches!(self.states.at(node), TypeState::Missing) {
            self.states.set(node, TypeState::NoValue);
        }
    }

    fn requires_never_operand(&self, node: Node<'a>) -> bool {
        use NodeKind::*;
        match node.kind() {
            Conditional => {
                let mut parts = nodes(node);
                let first = parts.next().is_some_and(|arm| self.never(arm));
                let test = parts.next().is_some_and(|test| self.never(test));
                let last = parts.next().is_some_and(|arm| self.never(arm));
                test || (first && last)
            }
            Binary
                if values::logical(node).is_some() || tokens(node).any(|op| op.text() == "??") =>
            {
                nodes(node).next().is_some_and(|first| self.never(first))
            }
            Comparison => nodes(node).take(2).any(|value| self.never(value)),
            Pair if collections::dictionary_generator(node).is_some() => {
                collections::dictionary_generator(node).is_some_and(|value| self.never(value))
            }
            Paren | Prefix | Binary | Chain | List | Tuple | Set | Dict | Pair | Step
            | Arguments | Argument | Brackets => nodes(node).any(|value| self.never(value)),
            _ => false,
        }
    }

    fn recover_binding(&mut self, declaration: NodeKind, name: Token<'a>) {
        // A failed replacement does not change the existing binding's type.
        if declaration == NodeKind::Assignment
            && (self.local(name.text()).is_some()
                || self
                    .headers
                    .get(name.text())
                    .is_some_and(|header| header.constant))
        {
            return;
        }
        if let Some(kind) = self.binding_kind(name) {
            self.declare(name, kind, None);
            if let Some(binding) = self
                .scopes
                .last_mut()
                .and_then(|scope| scope.get_mut(name.text()))
                && binding
                    .origin
                    .is_some_and(|origin| origin.range() == name.range())
            {
                let state = TypeState::Failed(Failure::Syntax);
                binding.state = state.clone();
                self.save_binding_use(name, state);
            }
        }
    }

    fn finish_value(
        &mut self,
        node: Node<'a>,
        expected: Option<&context::Expected>,
    ) -> Option<ValueType> {
        if matches!(node.kind(), NodeKind::List | NodeKind::Set | NodeKind::Dict)
            && let TypeState::Open(input) = self.states.at(node)
        {
            return self.inference.known(input);
        }
        let values: Vec<_> = match node.kind() {
            NodeKind::Match => conditions::match_values(node).collect(),
            NodeKind::Dict => collections::dictionary_operands(node).collect(),
            _ => nodes(node).collect(),
        };
        if let (NodeKind::Conditional, [_, test, _]) = (node.kind(), values.as_slice())
            && self.open_list_shape(*test).is_some()
            && !self.require_bool(*test)
        {
            self.carry_failure(node, *test);
            return None;
        }
        if let Some(expected) = expected
            && let Some(result) = self.union_collection(node, &values, expected)
        {
            return result;
        }
        if expected.is_none() {
            let optional = match (node.kind(), values.as_slice()) {
                (NodeKind::List | NodeKind::Set | NodeKind::Match, _) => {
                    self.defer_optional_peers(node, values.iter().copied())
                }
                (NodeKind::Conditional, [a, test, b])
                    if matches!(self.type_state(*test), TypeState::Known(ValueType::BOOL)) =>
                {
                    self.defer_optional_peers(node, [*a, *b].into_iter())
                }
                (NodeKind::Dict, _)
                    if self.has_optional_peers(values.iter().copied().skip(1).step_by(2))
                        && self
                            .open_inputs(values.iter().copied().step_by(2))
                            .is_empty() =>
                {
                    // Check the keys before leaving the value agreement to M6.
                    return self.dictionary_literal(node, None);
                }
                _ => false,
            };
            if optional {
                return None;
            }
        }
        if matches!(
            node.kind(),
            NodeKind::Conditional | NodeKind::Match | NodeKind::List | NodeKind::Set
        ) && let TypeState::Later(module) = self.first_later(values.iter().copied())
        {
            self.hold_peer_literals(values.iter().copied(), module);
        }
        // A bracketed comprehension checks the generated items, not the generator as a peer.
        let comprehension = matches!(node.kind(), NodeKind::List | NodeKind::Set | NodeKind::Dict)
            && matches!(values.as_slice(), [generator] if generator.kind() == NodeKind::Generator);
        if !comprehension {
            if self.list_shape_conflict(node, expected, &values) {
                return None;
            }
            self.constrain_value_items(node, expected, &values);
        }
        let peers = match node.kind() {
            NodeKind::Conditional if values.len() == 3 => {
                if matches!(
                    self.type_state(values[1]),
                    TypeState::Known(ValueType::BOOL)
                ) {
                    vec![values[0], values[2]]
                } else {
                    Vec::new()
                }
            }
            NodeKind::Match => values.clone(),
            _ => Vec::new(),
        };
        if let Some(list) = self.join_open_lists(&peers) {
            self.remember_pending(node, list);
            return None;
        }
        if node.kind() == NodeKind::List
            && let [generator] = &*values
            && generator.kind() == NodeKind::Generator
            && matches!(self.type_state(*generator), TypeState::Open(_))
            && let Some(source) = collections::passthrough_source(*generator)
            && let TypeState::Open(input) = self.type_state(source)
            && let Some(reader) = self.inference.list_reader(input)
        {
            self.remember_pending(node, reader);
            return None;
        }
        // A generated item with a form of its own can be used like a literal item.
        // A bare deferred read is not a link back through a filtered comprehension.
        if node.kind() == NodeKind::List
            && let [generator] = &*values
            && generator.kind() == NodeKind::Generator
            && let TypeState::Open(output) = self.type_state(*generator)
            && let Some(crate::inference::Shape::Generator(TypeState::Open(item))) =
                self.inference.shape(output)
            && self.inference.has_form(*item)
            && let Some(value) = nodes(*generator).next()
        {
            let list = self.inference.list_literal(node);
            self.remember_pending(node, list);
            self.element_evidence(list, value);
            return None;
        }
        if self.open_list_literal(node, expected, &values) {
            return None;
        }
        let shape = self
            .open_collection_shape(node, &values)
            .or_else(|| self.join_value_parts(&peers))
            .or_else(|| {
                (node.kind() == NodeKind::Dict)
                    .then_some(crate::inference::Shape::DictionaryLiteral)
            });
        let late_expected = expected.cloned();
        let peer_clash = match node.kind() {
            NodeKind::Conditional => matches!(values.as_slice(), [first, test, last]
                if self.conditional_list_clash(*first, *test, *last, expected)),
            NodeKind::Match => self.arm_shape_clash(&values, expected),
            _ => false,
        };
        if !peer_clash
            && self.defer_value(node, values.iter().copied(), move |body| {
                body.run_value_check(node, |body| body.value_type(node, late_expected.as_ref()))
            })
        {
            if let Some(shape) = shape
                && let TypeState::Open(output) = self.states.at(node)
            {
                self.inference.remember_shape(output, shape);
            }
            for value in values {
                self.literals.hold(value);
            }
            None
        } else {
            self.value_type(node, expected)
        }
    }

    fn constrain_value_items(
        &mut self,
        node: Node<'a>,
        expected: Option<&context::Expected>,
        values: &[Node<'a>],
    ) {
        let expected = expected
            .filter(|expected| !matches!(expected.direct, context::Direct::Compound { .. }));
        if node.kind() == NodeKind::Dict {
            self.constrain_dictionary_values(values, expected);
            return;
        }
        let mut peers = values.iter().copied().filter(|value| {
            node.kind() != NodeKind::Conditional
                || values.get(1).is_none_or(|test| test.id() != value.id())
        });
        let inherited = match node.kind() {
            NodeKind::Conditional | NodeKind::Match => expected.map(|expected| expected.ty),
            NodeKind::List | NodeKind::Set => expected.and_then(|expected| {
                collections::bracket_element(self.types, node.kind(), &expected.ty)
            }),
            _ => return,
        };
        use context::ExpectedFrom::{Peer, Place};
        let context = match inherited {
            Some(ty) => Some((
                ty,
                expected.and_then(|expected| expected.origin.clone()),
                Place,
            )),
            None => peers.clone().find_map(|peer| match self.type_state(peer) {
                TypeState::Known(ty) => Some((ty, Some(peer.range()), Peer)),
                _ => None,
            }),
        };
        if let Some((ty, origin, from)) = context {
            for value in &mut peers {
                self.apply_value_evidence(value, &ty, origin.clone(), from);
            }
        }
    }

    fn value_type(
        &mut self,
        node: Node<'a>,
        expected: Option<&context::Expected>,
    ) -> Option<ValueType> {
        match node.kind() {
            NodeKind::Conditional => self.conditional_type(node, expected),
            NodeKind::Match => self.match_value_type(node, expected),
            NodeKind::List | NodeKind::Set | NodeKind::Tuple => {
                self.collection_literal(node, expected)
            }
            NodeKind::Dict => self.dictionary_literal(node, expected),
            _ => None,
        }
    }

    fn binding_kind(&mut self, name: Token<'a>) -> Option<BindingKind> {
        match value_name(name.text()) {
            ValueName::Constant => Some(BindingKind::Constant),
            ValueName::Variable => Some(BindingKind::Variable),
            ValueName::Discard => None,
            ValueName::Invalid => {
                self.valid_value_name(name);
                None
            }
        }
    }

    fn valid_value_name(&mut self, name: Token<'a>) -> bool {
        if value_name(name.text()) != ValueName::Invalid {
            return true;
        }
        let cause = self.report_error(
            Diagnostic::error("M2005", format!("Invalid binding name {}", name.text()))
                .at(Span::new(self.source, name.range())),
        );
        if let Some(scope) = self.scopes.last_mut() {
            scope.entry(name.text()).or_insert(Binding {
                origin: Some(name),
                type_origin: None,
                kind: BindingKind::Fixed,
                state: TypeState::Failed(cause),
                known: None,
                callable: None,
            });
        }
        false
    }

    fn assign(&mut self, name: Token<'a>, kind: BindingKind, rhs: Node<'a>) {
        let prior = self
            .local(name.text())
            .map(|binding| binding.state.resolve(&self.inference));
        if let Some(TypeState::Open(prior)) = prior
            && self.literals.untyped(rhs).is_some()
        {
            self.literals.hold(rhs);
            let pending = self.defer([prior], move |body| {
                let ty = body
                    .inference
                    .known(prior)
                    .ok_or(crate::states::Stop::Missing)?;
                body.literal_context(rhs, Some(&ty));
                body.type_with_contract(rhs, Some(&ty))
            });
            self.assign_value(
                name,
                kind,
                multiple::Value {
                    ty: None,
                    pending: Some(pending),
                    known: self.known_value(rhs),
                    callable: None,
                    converted: false,
                    failure: None,
                    never: false,
                    empty_list: false,
                    site: Some(rhs.range()),
                    later: None,
                },
            );
            return;
        }
        let expected = prior.and_then(|state| match state {
            TypeState::Known(ty) => Some(ty),
            _ => None,
        });
        let value = multiple::Part::Direct(rhs).value(self, expected.as_ref());
        if self.local(name.text()).is_none() && value.failure.is_none() {
            self.remember_binding_default(name, rhs);
        }
        self.assign_value(name, kind, value);
    }

    fn assign_value(&mut self, name: Token<'a>, kind: BindingKind, value: multiple::Value) {
        let spelling = name.text();
        if spelling == "_" {
            return;
        }
        let scope = self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(spelling));
        let current = scope.and_then(|scope| {
            match self.scopes[scope][spelling].state.resolve(&self.inference) {
                TypeState::Known(ty) => Some(ty),
                _ => None,
            }
        });
        let multiple::Value {
            ty,
            known,
            callable,
            pending,
            failure,
            never,
            converted,
            empty_list,
            site,
            later,
        } = value;
        let failed = failure.is_some();
        if let Some(scope) = scope {
            let binding = &self.scopes[scope][spelling];
            let previous = binding.state.clone();
            let binding_origin = binding.origin.map(|name| name.range().start);
            let declaration = binding.origin;
            let captured = scope < self.first_scope;
            let can_retype = !captured && binding.kind == BindingKind::Variable;
            let prior = match binding.state {
                TypeState::Open(input) => Some(input),
                _ => None,
            };
            let may_fill = matches!(binding.state, TypeState::Missing);
            let origin = if captured {
                binding.origin
            } else {
                binding.type_origin.or(binding.origin)
            };
            let retyping = can_retype && converted && !failed;
            if !retyping
                && let Some(input) = prior.or_else(|| self.inference.alias_at(origin?.range()))
            {
                self.inference.write_to(name.range(), input);
            }
            let mut write_later = None;
            if !failed && !retyping {
                let prior_open = prior.filter(|&pending| self.inference.known(pending).is_none());
                let value_open = pending
                    .filter(|&pending| ty.is_none() && self.inference.known(pending).is_none());
                if let Some(list) = prior_open.filter(|&pending| {
                    self.inference.is_open_list(pending)
                        || self.inference.collection_kind(pending).is_some()
                        || matches!(
                            self.inference.shape(pending),
                            Some(crate::inference::Shape::Slice(..))
                        )
                }) {
                    if let Some(actual) = ty.as_ref().filter(|_| !empty_list) {
                        if let Some(shape) = self.open_list_clash(list, actual) {
                            self.inference.report_type_error(list);
                            self.assignment_value_error(
                                spelling,
                                name.range(),
                                deferred::MessageType::at(shape, Some(list)),
                                deferred::MessageType::at(
                                    *actual,
                                    pending.filter(|_| self.types.has_open_part(*actual)),
                                ),
                                origin,
                            );
                            return;
                        }
                        self.apply_open_context(
                            list,
                            actual,
                            site.unwrap_or_else(|| name.range()),
                            context::ExpectedFrom::Place,
                        );
                        if let Some(expected) = self.inference.known(list) {
                            match self.place_rule(actual, &expected, false) {
                                rules::Rule::Local => {}
                                rules::Rule::Later(module) => write_later = Some(module),
                                rules::Rule::Refused => {
                                    self.assignment_error(
                                        spelling,
                                        name.range(),
                                        &expected,
                                        actual,
                                        origin,
                                    );
                                    return;
                                }
                            }
                        } else {
                            self.defer_binding_write(name, origin, None, Some(list), ty, None);
                        }
                    } else if let Some(other) = value_open
                        && !self.agree_value_parts(
                            TypeState::Open(list),
                            TypeState::Open(other),
                            name.range(),
                        )
                    {
                        self.defer_binding_write(name, origin, current, prior_open, ty, value_open);
                    }
                } else if prior_open.is_some() || value_open.is_some() {
                    let left = current
                        .map(TypeState::Known)
                        .or_else(|| prior_open.map(TypeState::Open));
                    let right = ty
                        .map(TypeState::Known)
                        .or_else(|| value_open.map(TypeState::Open));
                    if let Some((left, right)) = left.zip(right) {
                        self.agree_value_parts(
                            left,
                            right,
                            site.clone().unwrap_or_else(|| name.range()),
                        );
                    }
                    self.defer_binding_write(name, origin, current, prior_open, ty, value_open);
                }
            }
            if let Some(expected) = &current
                && let Some(actual) = &ty
                && !self.types.same(*actual, *expected)
                && !failed
                && !retyping
            {
                self.assignment_value_error(
                    spelling,
                    name.range(),
                    deferred::MessageType::at(*expected, None),
                    deferred::MessageType::at(
                        *actual,
                        pending.filter(|_| self.types.has_open_part(*actual)),
                    ),
                    origin,
                );
                return;
            }
            let pending_retype = if retyping
                && ty.is_none()
                && let Some(conversion) = pending
            {
                let prior = previous.resolve(&self.inference);
                let mut inputs = vec![conversion];
                if let TypeState::Open(input) = prior {
                    inputs.push(input);
                }
                Some(self.after_checks(inputs, move |body| {
                    let prior = prior.resolve(&body.inference);
                    let actual = body.inference.known(conversion);
                    let state = actual.map_or_else(|| prior.clone(), TypeState::Known);
                    let changed = actual.is_some_and(
                        |ty| !matches!(prior, TypeState::Known(old) if body.types.same(ty, old)),
                    );
                    let operation = if changed {
                        OperationKind::Retype
                    } else {
                        OperationKind::Assign
                    };
                    body.operation(
                        operation,
                        name.range(),
                        binding_origin,
                        OperationType::At(Site::Binding(name.range().start)),
                    );
                    state.answer()
                }))
            } else {
                None
            };
            if !failed
                && !never
                && let Some(declaration) = declaration
            {
                self.forget_default_source(declaration);
            }
            let callable = if captured { None } else { callable };
            if !failed && !never && self.scopes[scope][spelling].callable != callable {
                self.before_change(scope, spelling);
                self.scopes[scope]
                    .get_mut(spelling)
                    .expect("existing binding")
                    .callable = callable;
            }
            if can_retype && (retyping || (!failed && may_fill)) {
                let state = match ty {
                    Some(ty) => Some(TypeState::Known(ty)),
                    None => pending_retype.or(pending).map(TypeState::Open),
                };
                if let Some(state) = state {
                    self.before_change(scope, spelling);
                    let binding = self.scopes[scope]
                        .get_mut(spelling)
                        .expect("existing binding");
                    if retyping
                        && !matches!(&state, TypeState::Known(ty)
                            if current.is_some_and(|current| self.types.same(*ty, current)))
                    {
                        binding.type_origin = Some(name);
                    }
                    binding.state = state;
                }
            }
            let binding = &self.scopes[scope][spelling];
            let ty = match binding.state.resolve(&self.inference) {
                TypeState::Known(ty) => Some(ty),
                _ => None,
            };
            let origin = binding.origin.map(|origin| origin.range().start);
            if let Some(origin) = binding.origin {
                self.access
                    .assignment_targets
                    .insert(name.range().start, origin);
            }
            let state = write_later.map_or_else(|| binding.state.clone(), TypeState::Later);
            let site = self.save_binding_use(name, state);
            if pending_retype.is_none() {
                let operation = if retyping
                    && match (ty, current) {
                        (Some(ty), Some(current)) => !self.types.same(ty, current),
                        _ => ty != current,
                    } {
                    OperationKind::Retype
                } else {
                    OperationKind::Assign
                };
                self.operation(operation, name.range(), origin, OperationType::At(site));
            }
        } else if !self
            .headers
            .get(spelling)
            .is_some_and(|header| header.constant)
        {
            if !failed
                && !never
                && !converted
                && let Some(input) = site
                    .clone()
                    .and_then(|range| self.inference.alias_at(range))
            {
                self.inference.alias(name.range(), input);
            }
            self.declare(
                name,
                kind,
                if failed || never || pending.is_some() {
                    None
                } else {
                    ty
                },
            );
            if !failed && !never {
                self.access.initialized.insert(name.range().start);
            }
            if let Some(binding) = self
                .scopes
                .last_mut()
                .and_then(|scope| scope.get_mut(spelling))
            {
                if let Some(cause) = failure {
                    binding.state = TypeState::Failed(cause);
                } else if never {
                    binding.state = TypeState::Never;
                } else if let Some(pending) = pending {
                    binding.state = TypeState::Open(pending);
                }
                binding.known = (kind == BindingKind::Constant).then_some(known).flatten();
                binding.callable = (!failed && !never).then_some(callable).flatten();
            }
            if let Some(state) = self
                .declared_here(name)
                .map(|binding| binding.state.clone())
            {
                self.save_binding_use(name, state);
            }
            if let Some(pending) = pending {
                self.inference.name_list(pending, name);
            } else if !failed && let Some(module) = later {
                self.defer_binding(name, module);
            }
        }
    }

    fn defer_binding_write(
        &mut self,
        name: Token<'a>,
        origin: Option<Token<'a>>,
        expected: Option<ValueType>,
        prior: Option<Pending>,
        supplied: Option<ValueType>,
        rhs: Option<Pending>,
    ) {
        if (expected.is_none() && prior.is_none())
            || (supplied.is_none() && rhs.is_none())
            || prior
                .zip(rhs)
                .is_some_and(|(a, b)| self.inference.same_type(a, b))
        {
            return;
        }
        self.defer_effect(prior.into_iter().chain(rhs), move |body| {
            let Some(expected) = expected.or_else(|| body.inference.known(prior?)) else {
                return;
            };
            let Some(actual) = supplied.or_else(|| body.inference.known(rhs?)) else {
                return;
            };
            match body.place_rule(&actual, &expected, false) {
                rules::Rule::Local => {}
                rules::Rule::Later(module) => {
                    body.save_binding_use(name, TypeState::Later(module));
                }
                rules::Rule::Refused => {
                    body.assignment_error(name.text(), name.range(), &expected, &actual, origin);
                }
            }
        });
    }

    fn element_evidence(&mut self, receiver: Pending, value: Node<'a>) {
        if let TypeState::Later(module) = self.type_state(value) {
            self.inference.list_may_need(receiver, module);
            return;
        }
        let failure = self.failure(value);
        let input = match self.type_state(value) {
            TypeState::Open(pending) => Some(pending),
            _ => None,
        };
        let empty = value.kind() == NodeKind::List
            && nodes(value).next().is_none()
            && !matches!(self.type_state(value), TypeState::Known(_));
        if failure.is_none()
            && (empty || input.is_some())
            && self.inference.nest(receiver, input, value)
        {
            if empty && let Some(element) = self.inference.element(receiver) {
                self.remember_pending(value, element);
            }
            return;
        }
        if let Some(input) = input {
            self.inference.depend(receiver, input, value);
        } else {
            let ty = match self.type_state(value) {
                TypeState::Known(ty) => Some(ty),
                _ => None,
            };
            self.constrain_element(receiver, value, ty, failure);
        }
    }

    fn constrain_element(
        &mut self,
        receiver: Pending,
        value: Node<'a>,
        ty: Option<ValueType>,
        failure: Option<Failure>,
    ) {
        if failure.is_none()
            && let Some(ty) = &ty
        {
            if let Some(shape) = self.inference.stored_element(receiver) {
                // This argument supplies the contract of the list's existing item.
                self.apply_open_context(shape, ty, value.range(), context::ExpectedFrom::Place);
            }
            if (self.types.is_option(ty) || self.types.is_union(ty))
                && let Some(element) = self.inference.element(receiver)
            {
                self.apply_open_context(element, ty, value.range(), context::ExpectedFrom::Place);
                if let Some(expected) = self.inference.known(element)
                    && matches!(self.place_rule(ty, &expected, false), rules::Rule::Later(_))
                {
                    return;
                }
            }
        }
        self.inference
            .constrain(receiver, value, ty, failure, self.source, self.checked);
    }

    fn hint_list_input(&mut self, value: Node<'_>, module: &'static str) {
        if let TypeState::Open(input) = self.states.at(value) {
            self.inference.list_may_need(input, module);
        }
    }
}

fn argument_value(argument: Node<'_>) -> Option<Node<'_>> {
    if argument.kind() == NodeKind::Argument {
        nodes(argument).next()
    } else {
        Some(argument)
    }
}

fn annotated_value(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    if node.kind() == NodeKind::Constant && !tokens(node).any(|token| token.text() == ":") {
        return None;
    }
    let mut parts = nodes(node).filter(|part| part.kind() != NodeKind::Attribute);
    Some((parts.next()?, parts.next()?))
}

fn annotation_child(parent: Node<'_>, node: Node<'_>) -> bool {
    use NodeKind::*;
    let first = || nodes(parent).find(|part| !matches!(part.kind(), Attribute | Generics | Suite));
    let is_node = |part: Node<'_>| part.id() == node.id();
    match parent.kind() {
        Function => context::function_values(parent).0.is_some_and(is_node),
        Field | Parameter => first().is_some_and(is_node),
        Generic => tokens(parent).any(|token| token.text() == ":") && first().is_some_and(is_node),
        Constant | Binding => {
            tokens(parent).any(|token| token.text() == ":") && first().is_some_and(is_node)
        }
        _ => crate::types::header_type(parent.kind(), node.kind()),
    }
}

fn value_expression(node: Node<'_>) -> bool {
    use NodeKind::*;
    matches!(
        node.kind(),
        Literal
            | Interpolated
            | Paren
            | Tuple
            | List
            | Set
            | Dict
            | Generator
            | Chain
            | Prefix
            | Binary
            | Comparison
            | Conditional
            | Closure
            | Loop
            | Launch
    ) || (node.kind() == Function && declaration_name(node).is_none())
        || (node.kind() == Match && conditions::match_values(node).next().is_some())
}

fn chain_base(chain: Node<'_>, name: Node<'_>) -> bool {
    chain.kind() == NodeKind::Chain
        && nodes(chain)
            .next()
            .is_some_and(|base| base.id() == name.id())
}

fn call_base(chain: Node<'_>, name: Node<'_>) -> bool {
    chain_base(chain, name)
        && nodes(chain)
            .nth(1)
            .is_some_and(|link| link.kind() == NodeKind::Arguments)
}

pub(super) fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == NodeKind::Paren {
        let Some(inner) = nodes(node).next() else {
            break;
        };
        node = inner;
    }
    node
}

fn allows_non_value(chain: Node<'_>, name: Node<'_>, kind: NonValueName) -> bool {
    if !chain_base(chain, name) {
        return false;
    }
    let mut links = nodes(chain).skip(1);
    match links.next().map(|link| link.kind()) {
        Some(NodeKind::Member) => true,
        Some(NodeKind::Arguments) => kind == NonValueName::Type,
        Some(NodeKind::Brackets) => {
            kind == NonValueName::Type
                && links.next().is_some_and(|link| {
                    matches!(link.kind(), NodeKind::Arguments | NodeKind::Member)
                })
        }
        _ => false,
    }
}

fn explicit_type_prelude(name: &str) -> bool {
    matches!(name, "parse" | "bitcast" | "project" | "sizeof" | "alignof")
}

pub(super) fn builtin_module(name: &str) -> bool {
    matches!(name, "checked" | "wrapping" | "saturating" | "memory")
}

pub(super) fn builtin_type_name(name: &str) -> bool {
    crate::types::scalar_type(name)
        || matches!(
            name,
            "bool"
                | "str"
                | "bytes"
                | "unit"
                | "option"
                | "result"
                | "shared"
                | "weak"
                | "ptr"
                | "cell"
                | "atomic"
                | "mutex"
                | "rwlock"
                | "array"
                | "tuple"
                | "list"
                | "buffer"
                | "slice"
                | "dict"
                | "set"
                | "vec"
                | "matrix"
                | "tensor"
                | "StatsError"
                | "ArithmeticError"
                | "BorrowError"
                | "ConstraintError"
                | "ConversionError"
                | "DeviceError"
                | "Numeric"
                | "Ordered"
                | "Device"
                | "Send"
                | "Sync"
                | "Pure"
                | "Deterministic"
        )
}

fn damaged_initializer(node: Node<'_>, syntax_errors: &[u32]) -> Option<u32> {
    let start = tokens(node).find(|token| token.text() == "=")?.range().end;
    syntax_error_in(start..node.range().end, syntax_errors).then_some(start)
}

fn evaluation_children<'a>(
    node: Node<'a>,
    values_start: Option<u32>,
    comprehension_key: Option<Node<'a>>,
) -> impl Iterator<Item = Node<'a>> {
    let test = (node.kind() == NodeKind::Conditional)
        .then(|| nodes(node).nth(1))
        .flatten();
    let mut children = nodes(node).filter(move |child| {
        test.is_none_or(|test| test.id() != child.id())
            && values_start.is_none_or(|start| child.range().start >= start)
    });
    // Comprehension clauses introduce names before the leading result runs.
    if collections::dictionary_generator(node).is_some() {
        children.next();
    }
    let result = (node.kind() == NodeKind::Generator)
        .then(|| children.next())
        .flatten();
    test.into_iter()
        .chain(children)
        .chain(comprehension_key)
        .chain(result)
}

fn local_binding(node: Node<'_>) -> (Option<usize>, Option<Token<'_>>) {
    if node.kind() == NodeKind::Field {
        return (None, words(node).next());
    }
    if node.kind() == NodeKind::Assignment {
        let mut parts = node.children();
        if let (Some(Element::Node(target)), Some(Element::Token(equal))) =
            (parts.next(), parts.next())
            && target.kind() == NodeKind::Name
            && equal.text() == "="
        {
            return (Some(target.id()), words(target).next());
        }
    }
    (None, None)
}

fn receiver_module(kind: NodeKind) -> Option<&'static str> {
    match kind {
        NodeKind::Component | NodeKind::Record => Some("M6"),
        NodeKind::Trait => Some("M10"),
        _ => None,
    }
}

fn with_binder(node: Node<'_>) -> Option<Token<'_>> {
    if node.kind() != NodeKind::Scope {
        return None;
    }
    let mut words = words(node).skip_while(|word| word.text() == "async");
    (words.next()?.text() == "with" && words.next()?.text() == "as")
        .then(|| words.next())
        .flatten()
}

fn builtin_use(name: Node<'_>, parent: Option<Node<'_>>) -> bool {
    if name.text() != "std" {
        return builtin(name.text());
    }
    // The statistical call is a prelude form, not the package name `std`.
    parent.is_some_and(|chain| {
        let mut parts = nodes(chain);
        chain.kind() == NodeKind::Chain
            && parts.next().is_some_and(|base| base.id() == name.id())
            && parts
                .next()
                .is_some_and(|part| part.kind() == NodeKind::Arguments)
    })
}

fn child(node: Node<'_>, kind: NodeKind) -> Option<Node<'_>> {
    nodes(node).find(|node| node.kind() == kind)
}

pub(super) fn nodes(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    node.children().filter_map(|element| match element {
        Element::Node(node) => Some(node),
        Element::Token(_) => None,
    })
}

pub(super) fn tokens(node: Node<'_>) -> impl Iterator<Item = Token<'_>> {
    node.children().filter_map(|element| match element {
        Element::Token(token) => Some(token),
        Element::Node(_) => None,
    })
}

pub(super) fn words(node: Node<'_>) -> impl Iterator<Item = Token<'_>> {
    tokens(node).filter(|token| token.kind() == TokenKind::Word)
}

pub(super) fn builtin(name: &str) -> bool {
    matches!(
        scalar_name(name),
        "i8" | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "f8e4m3fn"
            | "f8e5m2"
            | "f16"
            | "bf16"
            | "f32"
            | "f64"
            | "str"
            | "char"
            | "bytes"
            | "bool"
            | "unit"
            | "option"
            | "result"
            | "shared"
            | "weak"
            | "ptr"
            | "cell"
            | "atomic"
            | "mutex"
            | "rwlock"
            | "array"
            | "tuple"
            | "list"
            | "buffer"
            | "slice"
            | "dict"
            | "set"
            | "vec"
            | "matrix"
            | "tensor"
            | "Some"
            | "None"
            | "Ok"
            | "Err"
            | "print"
            | "assert"
            | "debug_assert"
            | "panic"
            | "sum"
            | "mean"
            | "median"
            | "min"
            | "max"
            | "variance"
            | "std"
            | "try_sum"
            | "try_mean"
            | "try_median"
            | "try_min"
            | "try_max"
            | "try_variance"
            | "try_std"
            | "StatsError"
            | "len"
            | "byte_len"
            | "numel"
            | "map"
            | "get"
            | "parse"
            | "chars"
            | "bytes_of"
            | "graphemes"
            | "linspace"
            | "broadcast_to"
            | "fma"
            | "ceil_div"
            | "trunc_div"
            | "rem"
            | "is_close"
            | "eq_elements"
            | "drop"
            | "box"
            | "pin"
            | "split_at_mut"
            | "try_borrow_regions"
            | "replace_fields"
            | "project"
            | "typeof"
            | "sizeof"
            | "alignof"
            | "bitcast"
            | "Numeric"
            | "Ordered"
            | "Device"
            | "Send"
            | "Sync"
            | "Pure"
            | "Deterministic"
            | "ArithmeticError"
            | "BorrowError"
            | "ConstraintError"
            | "ConversionError"
            | "DeviceError"
            | "checked"
            | "wrapping"
            | "saturating"
            | "memory"
            | "global_id"
            | "barrier"
            | "workgroup_array"
    )
}
