//! Collect file declarations before checking name uses in their signatures and bodies.

use crate::types::{TypeNames, ValueType, scalar_name};
use crate::{Checked, has_syntax_error, intact_parameters};
use report::{Diagnostic, Source, Span};
use std::collections::{HashMap, hash_map::Entry};
use std::sync::Arc;
use syntax::{Element, Node, NodeKind, Token, TokenKind};

/// The declarations for one visible file name, indexed by overload signature.
struct Header<'a> {
    first: Token<'a>,
    overloads: Option<HashMap<Vec<ValueType>, Token<'a>>>,
}

type Headers<'a> = HashMap<&'a str, Header<'a>>;

pub(super) fn check(
    source: &Arc<Source>,
    root: Node<'_>,
    checked: &mut Checked,
    syntax_errors: &[u32],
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
    for &declaration in &declarations {
        let names = if declaration.kind() == NodeKind::Import {
            import_names(declaration)
        } else {
            declaration_name(declaration).into_iter().collect()
        };
        for name in names {
            let signature = if declaration.kind() == NodeKind::Function {
                let Some(parameters) = child(declaration, NodeKind::Parameters) else {
                    continue;
                };
                if !intact_parameters(parameters, syntax_errors) {
                    continue;
                }
                Some(signature(declaration, parameters, &types))
            } else {
                None
            };
            if let Some(earlier) = register(&mut headers, name, signature) {
                checked.diagnostics.push(
                    Diagnostic::error("M2003", format!("Duplicate declaration of {}", name.text()))
                        .at(Span::new(source, name.range()))
                        .with_related("First declared here", Span::new(source, earlier.range())),
                );
            }
        }
    }
    for declaration in declarations {
        if declaration.kind() != NodeKind::Import {
            Body {
                source,
                headers: &headers,
                types: &types,
                checked,
                syntax_errors,
                scopes: Vec::new(),
                expressions: HashMap::new(),
            }
            .check_uses(declaration);
        }
    }
}

fn register<'a>(
    headers: &mut Headers<'a>,
    name: Token<'a>,
    signature: Option<Vec<ValueType>>,
) -> Option<Token<'a>> {
    match headers.entry(name.text()) {
        Entry::Vacant(slot) => {
            slot.insert(Header {
                first: name,
                overloads: signature.map(|key| HashMap::from([(key, name)])),
            });
            None
        }
        Entry::Occupied(mut slot) => {
            let header = slot.get_mut();
            match (&mut header.overloads, signature) {
                (Some(overloads), Some(key)) => match overloads.entry(key) {
                    Entry::Occupied(existing) => Some(*existing.get()),
                    Entry::Vacant(empty) => {
                        empty.insert(name);
                        None
                    }
                },
                _ => Some(header.first),
            }
        }
    }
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

fn import_names(node: Node<'_>) -> Vec<Token<'_>> {
    // The single-file checker knows import bindings, not the contents of other files.
    let mut keywords = words(node);
    match keywords.next().map(Token::text) {
        Some("from") => keywords.skip(1).collect(),
        Some("import") => {
            if keywords.next().is_some_and(|token| token.text() == "as") {
                keywords.take(1).collect()
            } else {
                child(node, NodeKind::Path)
                    .and_then(|path| words(path).next())
                    .into_iter()
                    .collect()
            }
        }
        _ => Vec::new(),
    }
}

fn signature(function: Node<'_>, parameters: Node<'_>, types: &TypeNames<'_>) -> Vec<ValueType> {
    let mut key = Vec::new();
    let generics = child(function, NodeKind::Generics);
    if let Some(generics) = generics {
        key.push(generics.text().into());
    }
    key.push("(".into());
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
                        scalar_name(node.text()).into()
                    } else {
                        types.annotation(node).unwrap_or_else(|| node.text().into())
                    });
                }
                Element::Token(token) if token.kind() == TokenKind::Newline => {}
                Element::Token(token) => match token.text() {
                    "=" => break,
                    ":" => {
                        if positional_only.is_some_and(|end| parameter.range().start < end)
                            || key.get(start).is_some_and(|s| s.as_ref() == "*")
                        {
                            key.pop();
                        }
                        key.push(":".into());
                    }
                    "/" => {}
                    text => key.push(text.into()),
                },
            }
        }
        if key.len() > start {
            key.push(",".into());
        }
    }
    key
}

/// Work remaining within a node, including a binding installed after its initializer.
struct Frame<'a, I> {
    node: Node<'a>,
    children: I,
    skip: Option<u32>,
    bind_after: Option<&'a str>,
    scope: bool,
}

type Scope<'a> = HashMap<&'a str, Option<ValueType>>;

/// The visible local bindings and intermediate expression types of one declaration.
struct Body<'a, 'b> {
    source: &'b Arc<Source>,
    headers: &'b Headers<'a>,
    types: &'b TypeNames<'a>,
    checked: &'b mut Checked,
    syntax_errors: &'b [u32],
    scopes: Vec<Scope<'a>>,
    expressions: HashMap<usize, ValueType>,
}

impl<'a> Body<'a, '_> {
    fn check_uses(&mut self, declaration: Node<'a>) {
        use NodeKind::*;
        let mut levels = Vec::new();
        let mut next = Some(declaration);
        loop {
            if let Some(node) = next.take() {
                match node.kind() {
                    Name => {
                        let name = node.text();
                        if let Some(binding) = self.local(name) {
                            if let Some(ty) = binding.clone() {
                                self.remember(node, ty);
                            }
                        } else if !self.headers.contains_key(name)
                            && !builtin(name)
                            && !has_syntax_error(node, self.syntax_errors)
                        {
                            self.checked.diagnostics.push(
                                Diagnostic::error("M2002", format!("Unknown name {name}"))
                                    .at(Span::new(self.source, node.range())),
                            );
                        }
                    }
                    Error | Attribute | Import | Generics => {}
                    // Patterns and comprehensions introduce bindings of their own.
                    For | Arm | Generator => {}
                    kind => {
                        let scope = matches!(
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
                        );
                        if scope {
                            self.scopes.push(scope_bindings(node, self.types));
                        }
                        let (skip, bind_after) = local_binding(node);
                        levels.push(Frame {
                            node,
                            children: nodes(node),
                            skip,
                            bind_after,
                            scope,
                        });
                    }
                }
            }
            let Some(frame) = levels.last_mut() else {
                break;
            };
            match frame.children.next() {
                Some(node) if frame.skip != Some(node.range().start) => next = Some(node),
                Some(_) => {}
                None => {
                    let frame = levels.pop().expect("the current frame exists");
                    self.finish(frame.node, frame.bind_after);
                    if frame.scope {
                        self.scopes.pop();
                    }
                }
            }
        }
    }

    fn local(&self, name: &str) -> Option<&Option<ValueType>> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    fn remember(&mut self, node: Node<'_>, ty: ValueType) {
        if matches!(node.kind(), NodeKind::Name | NodeKind::Literal) {
            self.checked.occurrences.record(node.range(), ty.clone());
        }
        self.expressions.insert(node.id(), ty);
    }

    fn finish(&mut self, node: Node<'a>, bind_after: Option<&'a str>) {
        if let Some(name) = bind_after {
            let mut children = nodes(node);
            let ty = if node.kind() == NodeKind::Field {
                children
                    .next()
                    .and_then(|annotation| self.types.annotation(annotation))
            } else {
                children
                    .nth(1)
                    .and_then(|rhs| self.expressions.get(&rhs.id()))
                    .cloned()
            };
            if let Some(scope) = self.scopes.last_mut() {
                scope.insert(name, ty);
            }
        }
        let ty = match node.kind() {
            NodeKind::Chain => self.check_conversion(node),
            NodeKind::Paren | NodeKind::Prefix => nodes(node)
                .next()
                .and_then(|value| self.expressions.get(&value.id()))
                .cloned(),
            NodeKind::Literal => literal_type(node),
            _ => None,
        };
        if let Some(ty) = ty {
            self.remember(node, ty);
        }
    }

    fn check_conversion(&mut self, node: Node<'_>) -> Option<ValueType> {
        let mut children = nodes(node);
        let callee = children.next()?;
        let arguments = children.next()?;
        if callee.kind() != NodeKind::Name
            || arguments.kind() != NodeKind::Arguments
            || children.next().is_some()
            || self.local(callee.text()).is_some()
        {
            return None;
        }
        let mut supplied = nodes(arguments);
        let argument = supplied.next()?;
        if supplied.next().is_some() {
            return None;
        }
        let to = self.types.cast_target(callee.text())?;
        let from = self.expressions.get(&argument.id())?;
        if self.types.crosses_distinct_types(from, &to) {
            self.checked.diagnostics.push(
                Diagnostic::error("M2013", format!("Cannot convert {from} directly to {to}"))
                    .at(Span::new(self.source, callee.range()))
                    .with_help("Convert through the base type first."),
            );
            None
        } else {
            Some(to)
        }
    }
}

fn literal_type(node: Node<'_>) -> Option<ValueType> {
    let token = tokens(node).next()?;
    Some(
        match token.kind() {
            TokenKind::Number => {
                let text = token.text();
                if text.starts_with("0x")
                    || text.starts_with("0b")
                    || text.starts_with("0o")
                    || !text.contains(['.', 'e', 'E'])
                {
                    "i64"
                } else {
                    "f64"
                }
            }
            TokenKind::String => "str",
            TokenKind::Word if matches!(token.text(), "True" | "False") => "bool",
            _ => return None,
        }
        .into(),
    )
}

fn scope_bindings<'a>(node: Node<'a>, types: &TypeNames<'a>) -> Scope<'a> {
    use NodeKind::*;
    let mut bindings = HashMap::new();
    if let Some(generics) = child(node, Generics) {
        bindings.extend(
            nodes(generics).filter_map(|item| words(item).next().map(|word| (word.text(), None))),
        );
    }
    if matches!(node.kind(), Function | Closure) {
        if let Some(parameters) = child(node, Parameters) {
            bindings.extend(
                nodes(parameters)
                    .filter(|item| item.kind() == Parameter)
                    .filter_map(|parameter| {
                        let name = words(parameter).last()?;
                        let annotation = nodes(parameter).find(|node| node.kind() != Attribute);
                        Some((name.text(), annotation.and_then(|ty| types.annotation(ty))))
                    }),
            );
        } else if node.kind() == Closure
            && let Some(binder) = words(node).last()
        {
            bindings.insert(binder.text(), None);
        }
    } else if node.kind() == Predicate {
        bindings.insert("value", None);
    }
    bindings
}

fn local_binding(node: Node<'_>) -> (Option<u32>, Option<&str>) {
    if node.kind() == NodeKind::Field {
        return (None, words(node).next().map(Token::text));
    }
    if node.kind() == NodeKind::Assignment {
        let mut parts = node.children();
        if let (Some(Element::Node(target)), Some(Element::Token(equal))) =
            (parts.next(), parts.next())
            && target.kind() == NodeKind::Name
            && equal.text() == "="
        {
            return (Some(target.range().start), Some(target.text()));
        }
    }
    (None, None)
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

fn tokens(node: Node<'_>) -> impl Iterator<Item = Token<'_>> {
    node.children().filter_map(|element| match element {
        Element::Token(token) => Some(token),
        Element::Node(_) => None,
    })
}

pub(super) fn words(node: Node<'_>) -> impl Iterator<Item = Token<'_>> {
    tokens(node).filter(|token| token.kind() == TokenKind::Word)
}

fn builtin(name: &str) -> bool {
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
