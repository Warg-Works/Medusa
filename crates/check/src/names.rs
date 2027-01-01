//! Collect file declarations before checking name uses in their signatures and bodies.

use crate::{has_syntax_error, intact_parameters};
use report::{Diagnostic, Source, Span};
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::sync::Arc;
use syntax::{Element, Node, NodeKind, Token, TokenKind};

/// The declarations for one visible file name, indexed by overload signature.
struct Header<'a> {
    first: Token<'a>,
    overloads: Option<HashMap<Vec<&'a str>, Token<'a>>>,
}

type Headers<'a> = HashMap<&'a str, Header<'a>>;

pub(super) fn check(
    source: &Arc<Source>,
    root: Node<'_>,
    diagnostics: &mut Vec<Diagnostic>,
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
                Some(signature(declaration, parameters))
            } else {
                None
            };
            if let Some(earlier) = register(&mut headers, name, signature) {
                diagnostics.push(
                    Diagnostic::error("M2003", format!("Duplicate declaration of {}", name.text()))
                        .at(Span::new(source, name.range()))
                        .with_related("First declared here", Span::new(source, earlier.range())),
                );
            }
        }
    }
    for declaration in declarations {
        if declaration.kind() != NodeKind::Import {
            check_uses(source, declaration, &headers, diagnostics, syntax_errors);
        }
    }
}

fn register<'a>(
    headers: &mut Headers<'a>,
    name: Token<'a>,
    signature: Option<Vec<&'a str>>,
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

fn declaration_name(node: Node<'_>) -> Option<Token<'_>> {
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

fn signature<'a>(function: Node<'a>, parameters: Node<'a>) -> Vec<&'a str> {
    let mut key = child(function, NodeKind::Generics).map_or_else(Vec::new, |node| {
        let mut tokens = Vec::new();
        append_tokens(node, &mut tokens);
        tokens
    });
    key.push("(");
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
                Element::Node(node) => append_tokens(node, &mut key),
                Element::Token(token) if token.kind() == TokenKind::Newline => {}
                Element::Token(token) => match token.text() {
                    "=" => break,
                    ":" => {
                        if positional_only.is_some_and(|end| parameter.range().start < end)
                            || key.get(start) == Some(&"*")
                        {
                            key.pop();
                        }
                        key.push(":");
                    }
                    "/" => {}
                    text => key.push(text),
                },
            }
        }
        if key.len() > start {
            key.push(",");
        }
    }
    key
}

fn append_tokens<'a>(node: Node<'a>, output: &mut Vec<&'a str>) {
    let start = output.len();
    let mut levels = vec![node.children()];
    while let Some(children) = levels.last_mut() {
        match children.next() {
            Some(Element::Token(token)) if token.kind() != TokenKind::Newline => {
                output.push(token.text());
            }
            Some(Element::Token(_)) => {}
            Some(Element::Node(node)) => levels.push(node.children()),
            None => {
                levels.pop();
            }
        }
    }
    for index in start..output.len() {
        if (index == start || output[index - 1] != ".") && output.get(index + 1) != Some(&".") {
            output[index] = scalar_name(output[index]);
        }
    }
}

/// Work remaining within a node, including a binding installed after its initializer.
struct Frame<'a, I> {
    children: I,
    skip: Option<u32>,
    bind_after: Option<&'a str>,
    scope: bool,
}

fn check_uses(
    source: &Arc<Source>,
    declaration: Node<'_>,
    headers: &Headers<'_>,
    diagnostics: &mut Vec<Diagnostic>,
    syntax_errors: &[u32],
) {
    use NodeKind::*;
    let mut scopes = Vec::new();
    let mut levels = Vec::new();
    let mut next = Some(declaration);
    loop {
        if let Some(node) = next.take() {
            match node.kind() {
                Name => {
                    let name = node.text();
                    if !scopes
                        .iter()
                        .rev()
                        .any(|scope: &HashSet<_>| scope.contains(name))
                        && !headers.contains_key(name)
                        && !builtin(name)
                        && !has_syntax_error(node, syntax_errors)
                    {
                        diagnostics.push(
                            Diagnostic::error("M2002", format!("Unknown name {name}"))
                                .at(Span::new(source, node.range())),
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
                        scopes.push(scope_bindings(node));
                    }
                    let (skip, bind_after) = local_binding(node);
                    levels.push(Frame {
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
                if frame.scope {
                    scopes.pop();
                }
                if let Some(name) = frame.bind_after
                    && let Some(scope) = scopes.last_mut()
                {
                    scope.insert(name);
                }
            }
        }
    }
}

fn scope_bindings(node: Node<'_>) -> HashSet<&str> {
    use NodeKind::*;
    let mut bindings = HashSet::new();
    if let Some(generics) = child(node, Generics) {
        bindings.extend(nodes(generics).filter_map(|item| words(item).next().map(Token::text)));
    }
    if matches!(node.kind(), Function | Closure) {
        if let Some(parameters) = child(node, Parameters) {
            bindings.extend(
                nodes(parameters)
                    .filter(|item| item.kind() == Parameter)
                    .filter_map(|parameter| words(parameter).last().map(Token::text)),
            );
        } else if node.kind() == Closure
            && let Some(binder) = words(node).last()
        {
            bindings.insert(binder.text());
        }
    } else if node.kind() == Predicate {
        bindings.insert("value");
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

fn nodes(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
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

fn words(node: Node<'_>) -> impl Iterator<Item = Token<'_>> {
    tokens(node).filter(|token| token.kind() == TokenKind::Word)
}

fn scalar_name(name: &str) -> &str {
    match name {
        "int" | "isize" => "i64",
        "usize" => "u64",
        "float" => "f64",
        _ => name,
    }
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
