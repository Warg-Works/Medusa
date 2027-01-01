//! Validate value names and the storage and dependencies of module constant initializers.

use crate::has_syntax_error;
use crate::names::{cast_site, declaration_name, nodes, tokens};
use report::{Diagnostic, Source, Span};
use std::collections::HashMap;
use std::sync::Arc;
use syntax::{Node, NodeKind, Token};

/// Value declaration roles, after removing leading underscores from the spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ValueName {
    Variable,
    Constant,
    Discard,
    Invalid,
}

pub(super) fn value_name(name: &str) -> ValueName {
    if name == "_" {
        return ValueName::Discard;
    }
    let rest = name.trim_start_matches('_').as_bytes();
    match rest.first() {
        Some(first)
            if first.is_ascii_lowercase()
                && rest
                    .iter()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_') =>
        {
            ValueName::Variable
        }
        Some(_)
            if rest.iter().any(u8::is_ascii_uppercase)
                && rest
                    .iter()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_') =>
        {
            ValueName::Constant
        }
        _ => ValueName::Invalid,
    }
}

/// Dependencies of a module constant, in order of use.
struct Constant<'a> {
    node: Node<'a>,
    name: Token<'a>,
    edges: Vec<(usize, Node<'a>)>,
}

pub(super) fn check_constants<'a>(
    declarations: &[Node<'a>],
    is_conversion: impl Fn(&str) -> bool,
    source: &Arc<Source>,
    diagnostics: &mut Vec<Diagnostic>,
    syntax_errors: &[u32],
) -> Vec<Node<'a>> {
    let mut constants = Vec::new();
    let mut indices = HashMap::new();
    for &node in declarations {
        if node.kind() != NodeKind::Constant || has_syntax_error(node, syntax_errors) {
            continue;
        }
        let Some(name) = declaration_name(node) else {
            continue;
        };
        if value_name(name.text()) != ValueName::Constant {
            diagnostics.push(
                Diagnostic::error(
                    "M2005",
                    format!("Module value {} needs a constant name", name.text()),
                )
                .at(Span::new(source, name.range())),
            );
        } else if let std::collections::hash_map::Entry::Vacant(entry) = indices.entry(name.text())
            && let Some(initializer) = nodes(node).last()
        {
            entry.insert(constants.len());
            constants.push((node, name, initializer));
        }
    }
    let constants: Vec<_> = constants.into_iter().map(|(node, name, initializer)| {
            let edges = match dependencies(initializer, &is_conversion, &indices) {
            Some(edges) => edges,
            None => {
                diagnostics.push(
                    Diagnostic::error("M2006", format!("Initializer for {} must be a compile-time value without mutable storage", name.text()))
                        .at(Span::new(source, initializer.range())),
                );
                Vec::new()
            }
        };
        Constant { node, name, edges }
    }).collect();
    constant_order(&constants, source, diagnostics)
}

fn dependencies<'a>(
    initializer: Node<'a>,
    is_conversion: &impl Fn(&str) -> bool,
    indices: &HashMap<&str, usize>,
) -> Option<Vec<(usize, Node<'a>)>> {
    let mut edges = Vec::new();
    compile_time(initializer, is_conversion, false, |node| {
        if let Some(&dependency) = indices.get(node.text()) {
            edges.push((dependency, node));
        }
        true
    })
    .then_some(edges)
}

/// Check the expression forms admitted in a constant or freshly built default.
pub(super) fn compile_time<'a>(
    initializer: Node<'a>,
    is_conversion: impl Fn(&str) -> bool,
    allow_collections: bool,
    mut name_is_constant: impl FnMut(Node<'a>) -> bool,
) -> bool {
    use NodeKind::*;
    // Most expressions are shallow, but left-associated chains need an explicit stack.
    let mut pending = vec![initializer];
    while let Some(node) = pending.pop() {
        let start = pending.len();
        match node.kind() {
            Literal => {}
            Name if name_is_constant(node) => {}
            Paren | Tuple | Binary | Comparison | Conditional | Range | Step => {
                pending.extend(nodes(node));
            }
            Prefix if tokens(node).any(|token| matches!(token.text(), "+" | "-" | "~" | "not")) => {
                pending.extend(nodes(node));
            }
            Chain => {
                let Some(cast) = cast_site(node).filter(|cast| is_conversion(cast.callee.text()))
                else {
                    return false;
                };
                pending
                    .extend(nodes(cast.arguments).filter(|argument| argument.kind() != Argument));
            }
            List | Set | Dict | Pair if allow_collections => {
                pending.extend(nodes(node));
            }
            Argument => pending.extend(nodes(node)),
            _ => return false,
        }
        pending[start..].reverse();
    }
    true
}

fn constant_order<'a>(
    constants: &[Constant<'a>],
    source: &Arc<Source>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Node<'a>> {
    // Depths index the active path. On exit, all noncyclic dependencies are ready.
    let mut order = Vec::with_capacity(constants.len());
    let mut visited = vec![false; constants.len()];
    let mut depths = vec![None; constants.len()];
    let mut reported = vec![false; constants.len()];
    for start in 0..constants.len() {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        depths[start] = Some(0);
        let mut path = vec![(start, 0)];
        while let Some((id, next_edge)) = path.last_mut() {
            if let Some(&(to, site)) = constants[*id].edges.get(*next_edge) {
                *next_edge += 1;
                if let Some(depth) = depths[to] {
                    if !reported[to] {
                        let mut diagnostic = Diagnostic::error(
                            "M2006",
                            format!(
                                "Initializer for {} depends on itself",
                                constants[to].name.text()
                            ),
                        )
                        .at(Span::new(source, site.range()));
                        for &(id, _) in &path[depth..] {
                            reported[id] = true;
                            let token = constants[id].name;
                            diagnostic = diagnostic.with_related(
                                format!("Constant {}", token.text()),
                                Span::new(source, token.range()),
                            );
                        }
                        diagnostics.push(diagnostic);
                    }
                } else if !visited[to] {
                    visited[to] = true;
                    depths[to] = Some(path.len());
                    path.push((to, 0));
                }
            } else {
                depths[*id] = None;
                order.push(constants[*id].node);
                path.pop();
            }
        }
    }
    order
}
