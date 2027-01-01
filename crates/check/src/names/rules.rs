//! Decide which type rules this checker owns and which need a later module.

use super::{Body, calls::top_level, child, members::string_literal, nodes, signatures::Signature};
use crate::types::{TypeNames, ValueType};
use std::collections::{HashMap, HashSet};
use syntax::{Node, NodeKind};

/// The outcome of applying a rule to one or more types.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Rule {
    Local,
    Refused,
    Later(&'static str),
}

/// An option or refinement uses its underlying type to decide eligibility.
pub(super) struct TypeView<'t> {
    pub(super) base: &'t str,
    pub(super) wrapper: Option<&'static str>,
    pub(super) later: Option<&'static str>,
}

/// Operator declarations on local nominal types, without overload selection.
pub(super) struct Operators<'a>(HashMap<ValueType, HashSet<(&'a str, usize)>>);

impl<'a> Operators<'a> {
    pub(super) fn collect(
        declarations: &[Node<'a>],
        signatures: &HashMap<usize, Signature<'a>>,
        types: &TypeNames<'_>,
    ) -> Self {
        let mut operators = HashMap::<_, HashSet<_>>::new();
        for &declaration in declarations {
            let Some(signature) = signatures
                .get(&declaration.id())
                .filter(|sig| !sig.failed_type)
            else {
                continue;
            };
            for attribute in nodes(declaration).filter(|node| node.kind() == NodeKind::Attribute) {
                if child(attribute, NodeKind::Path).is_none_or(|path| path.text() != "operator") {
                    continue;
                }
                let Some(args) = child(attribute, NodeKind::Arguments) else {
                    continue;
                };
                let mut args = nodes(args);
                let Some(op) = args
                    .next()
                    .and_then(string_literal)
                    .filter(|_| args.next().is_none())
                else {
                    continue;
                };
                let op = op.strip_prefix('r').unwrap_or(op);
                let Some(op) = op
                    .strip_prefix('"')
                    .and_then(|op| op.strip_suffix('"'))
                    .or_else(|| op.strip_prefix('\'').and_then(|op| op.strip_suffix('\'')))
                else {
                    continue;
                };
                for ty in signature
                    .parameters
                    .iter()
                    .filter_map(|parameter| parameter.ty.as_ref())
                {
                    if types.is_nominal(ty) {
                        operators
                            .entry(ty.clone())
                            .or_default()
                            .insert((op, signature.parameters.len()));
                    }
                }
            }
        }
        Self(operators)
    }

    pub(super) fn declares(&self, ty: &str, op: &str, arity: usize) -> bool {
        self.0.get(ty).is_some_and(|ops| ops.contains(&(op, arity)))
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn type_view<'t>(&'t self, mut ty: &'t str) -> TypeView<'t> {
        let mut wrapper = None;
        let mut seen = HashSet::new();
        let later = loop {
            if top_level(ty, '|').nth(1).is_some() {
                break Some("M6");
            }
            if let Some(inner) = option_inner(ty) {
                ty = inner;
            } else if let Some(base) = self.types.refinement_base(ty) {
                if !seen.insert(ty) {
                    break Some("M6");
                }
                ty = base;
            } else {
                let name = ty.split(['[', '.']).next().unwrap_or(ty);
                break match name {
                    "ptr" => Some("M7"),
                    "shared" | "weak" | "cell" => Some("M11"),
                    "atomic" | "mutex" | "rwlock" => Some("M14"),
                    _ if ty.starts_with("dyn ") => Some("M10"),
                    _ => self
                        .local(name)
                        .and_then(|binding| binding.later)
                        .or_else(|| self.headers.get(name).and_then(|header| header.later)),
                };
            }
            wrapper = Some("M6");
        };
        TypeView {
            base: ty,
            wrapper,
            later,
        }
    }

    /// Local eligibility is shared by plain types and the bases of wrapped types.
    pub(super) fn type_rule(
        &self,
        ty: &str,
        tensors: bool,
        accepts: impl FnOnce(&str) -> bool,
    ) -> Rule {
        let ty = self.type_view(ty);
        if let Some(module) = ty
            .later
            .or_else(|| (tensors && tensor(ty.base)).then_some("M12"))
        {
            Rule::Later(ty.wrapper.unwrap_or(module))
        } else if accepts(ty.base) {
            ty.wrapper.map_or(Rule::Local, Rule::Later)
        } else {
            Rule::Refused
        }
    }

    pub(super) fn operator_rule(
        &self,
        op: &str,
        a: &str,
        b: Option<&str>,
        accepts: impl FnOnce(&str, Option<&str>) -> bool,
    ) -> Rule {
        let a = self.type_view(a);
        let b = b.map(|ty| self.type_view(ty));
        let operands = std::iter::once(&a).chain(b.as_ref());
        let tensors = !matches!(op, "not" | "and" | "or");
        let overloadable = tensors && !matches!(op, "is" | "in" | "not in");
        let arity = 1 + usize::from(b.is_some());
        for ty in operands {
            if let Some(module) = ty
                .later
                .or_else(|| (tensors && tensor(ty.base)).then_some("M12"))
                .or_else(|| {
                    (overloadable && self.operators.declares(ty.base, op, arity)).then_some("M10")
                })
            {
                return Rule::Later(ty.wrapper.unwrap_or(module));
            }
        }
        if accepts(a.base, b.as_ref().map(|ty| ty.base)) {
            a.wrapper
                .or_else(|| b.and_then(|ty| ty.wrapper))
                .map_or(Rule::Local, Rule::Later)
        } else {
            Rule::Refused
        }
    }
}

pub(super) fn option_inner(ty: &str) -> Option<&str> {
    ty.strip_suffix('?')
        .or_else(|| ty.strip_prefix("option[")?.strip_suffix(']'))
}

fn tensor(ty: &str) -> bool {
    matches!(
        ty.split_once('[').map(|(name, _)| name),
        Some("tensor" | "vec" | "matrix")
    )
}
