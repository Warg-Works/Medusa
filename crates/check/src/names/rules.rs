//! Decide which type rules this checker owns and which need a later module.

use super::{Body, calls::top_level, child, members::string_literal, nodes, signatures::Signature};
use crate::states::TypeState;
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
    pub(super) fn place_rule(&self, actual: &str, expected: &str, literal: bool) -> Rule {
        let mut pairs = vec![(actual, expected, None)];
        let mut seen = HashSet::new();
        while let Some((actual, expected, wrapper)) = pairs.pop() {
            if actual == expected {
                return wrapper.map_or(Rule::Local, Rule::Later);
            }
            if !seen.insert((actual, expected)) {
                continue;
            }
            let to_generic = self.generic_type(expected);
            if to_generic || self.generic_type(actual) {
                if literal && to_generic {
                    return Rule::Later(wrapper.unwrap_or("M7"));
                }
                continue;
            }
            let to_option = option_inner(expected);
            let from_option = option_inner(actual);
            if let (Some(from), Some(to)) = (from_option, to_option) {
                pairs.push((from, to, Some("M6")));
                continue;
            }
            if let Some(inner) = to_option {
                if actual == "None" {
                    return Rule::Later("M6");
                }
                pairs.push((actual, inner, Some("M6")));
            }
            if let Some(inner) = from_option {
                pairs.push((inner, expected, Some("M6")));
            }
            let from_base = self.types.refinement_base(actual);
            let to_base = self.types.refinement_base(expected);
            if let Some(base) = from_base {
                pairs.push((base, expected, Some("M6")));
            }
            if let Some(base) = to_base {
                pairs.push((actual, base, Some("M6")));
            }
            let from = union_members(actual);
            let to = union_members(expected);
            let union = from.is_some() || to.is_some();
            match (from, to) {
                (Some(from), None) => {
                    pairs.extend(from.map(|member| (member, expected, Some("M6"))))
                }
                (None, Some(to)) => pairs.extend(to.map(|member| (actual, member, Some("M6")))),
                _ => {}
            }
            if union
                || from_option.is_some()
                || to_option.is_some()
                || from_base.is_some()
                || to_base.is_some()
            {
                continue;
            }
            if let Some(interface) = expected.strip_prefix("dyn ")
                && self.types.is_component(actual)
            {
                if self.types.implements(actual, interface) {
                    return Rule::Later(wrapper.unwrap_or("M10"));
                }
                continue;
            }
            if let Some(module) = self
                .type_view(actual)
                .later
                .or_else(|| self.type_view(expected).later)
            {
                return Rule::Later(wrapper.unwrap_or(module));
            }
            if tensor(actual) && tensor(expected) {
                return Rule::Later(wrapper.unwrap_or("M12"));
            }
        }
        Rule::Refused
    }

    fn generic_type(&self, ty: &str) -> bool {
        let name = ty.split('.').next().unwrap_or(ty);
        self.local(name)
            .is_some_and(|binding| matches!(binding.state, TypeState::Later("M7")))
    }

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
                    _ => match self.local(name).map(|binding| &binding.state) {
                        Some(TypeState::Later(module)) => Some(*module),
                        _ => self.headers.get(name).and_then(|header| header.later),
                    },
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

pub(super) fn literal_base<'t>(types: &'t TypeNames<'_>, mut ty: &'t str) -> &'t str {
    let mut seen = HashSet::new();
    loop {
        if union_members(ty).is_some() {
            return ty;
        }
        if let Some(inner) = option_inner(ty) {
            ty = inner;
        } else if let Some(base) = types.refinement_base(ty).filter(|_| seen.insert(ty)) {
            ty = base;
        } else {
            return ty;
        }
    }
}

fn union_members(ty: &str) -> Option<impl Iterator<Item = &str>> {
    let mut members = top_level(ty, '|');
    Some(
        [members.next()?, members.next()?]
            .into_iter()
            .chain(members)
            .map(str::trim),
    )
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
