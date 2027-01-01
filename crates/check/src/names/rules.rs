//! Decide which type rules this checker owns and which need a later module.

use super::{Body, calls::top_level, child, members::string_literal, nodes, signatures::Signature};
use crate::states::TypeState;
use crate::types::{RuleParts, TypeNames, ValueType};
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
pub(super) struct TypeView {
    base: ValueType,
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
        if actual == expected {
            return Rule::Local;
        }
        let mut pairs = vec![(ValueType::from(actual), ValueType::from(expected), None)];
        let mut seen = HashSet::new();
        while let Some((actual, expected, wrapper)) = pairs.pop() {
            if actual == expected {
                return wrapper.map_or(Rule::Local, Rule::Later);
            }
            if !seen.insert((actual.clone(), expected.clone())) {
                continue;
            }
            if self.types.applied_generic_alias(&actual)
                || self.types.applied_generic_alias(&expected)
            {
                return Rule::Later("M7");
            }
            let to_generic = self.generic_type(&expected);
            if to_generic || self.generic_type(&actual) {
                if literal && to_generic {
                    return Rule::Later(wrapper.unwrap_or("M7"));
                }
                continue;
            }
            let from = self.types.parts_for_rule(&actual);
            let to = self.types.parts_for_rule(&expected);
            if let (RuleParts::Option(from), RuleParts::Option(to)) = (&from, &to) {
                pairs.push((from.clone(), to.clone(), Some("M6")));
                continue;
            }
            if let RuleParts::Option(inner) = &to {
                if actual.as_ref() == "None" {
                    return Rule::Later("M6");
                }
                pairs.push((actual.clone(), inner.clone(), Some("M6")));
            }
            if let RuleParts::Option(inner) = &from {
                pairs.push((inner.clone(), expected.clone(), Some("M6")));
            }
            let from_base = self.types.refinement_base(&actual);
            let to_base = self.types.refinement_base(&expected);
            if let Some(base) = from_base {
                pairs.push((base.into(), expected.clone(), Some("M6")));
            }
            if let Some(base) = to_base {
                pairs.push((actual.clone(), base.into(), Some("M6")));
            }
            let wrapped =
                |parts: &RuleParts| matches!(parts, RuleParts::Option(_) | RuleParts::Union(_));
            match (&from, &to) {
                (RuleParts::Union(_), RuleParts::Union(_)) => return Rule::Later("M6"),
                (RuleParts::Union(from), _) => pairs.extend(
                    from.iter()
                        .cloned()
                        .map(|member| (member, expected.clone(), Some("M6"))),
                ),
                (_, RuleParts::Union(to)) => pairs.extend(
                    to.iter()
                        .cloned()
                        .map(|member| (actual.clone(), member, Some("M6"))),
                ),
                _ => {}
            }
            if wrapped(&from) || wrapped(&to) || from_base.is_some() || to_base.is_some() {
                continue;
            }
            if self.flexible_signature(&actual).is_some()
                && super::calls::callable_result(self.types, &expected).is_some()
            {
                return Rule::Later(wrapper.unwrap_or("M10"));
            }
            if self.records.inherits(&actual, &expected) {
                return Rule::Later("M6");
            }
            if let RuleParts::Dyn(interface) = to
                && self.types.is_component(&actual)
            {
                if self.types.implements(&actual, &interface) {
                    return Rule::Later(wrapper.unwrap_or("M10"));
                }
                continue;
            }
            if let Some(module) = self
                .type_view(&actual)
                .later
                .or_else(|| self.type_view(&expected).later)
            {
                return Rule::Later(wrapper.unwrap_or(module));
            }
            if tensor(&actual) && tensor(&expected) {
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

    pub(super) fn type_view(&self, ty: &str) -> TypeView {
        let mut ty = ValueType::from(ty);
        let mut wrapper = None;
        let mut seen = HashSet::new();
        let later = loop {
            match self.types.parts_for_rule(&ty) {
                RuleParts::Union(_) => break Some("M6"),
                RuleParts::Option(inner) => {
                    ty = inner;
                    wrapper = Some("M6");
                    continue;
                }
                RuleParts::Dyn(_) => break Some("M10"),
                RuleParts::Plain => {}
            }
            if let Some(base) = self.types.refinement_base(&ty) {
                if !seen.insert(ty.clone()) {
                    break Some("M6");
                }
                ty = base.into();
            } else {
                let name = ty.split(['[', '.']).next().unwrap_or(&ty);
                break match name {
                    _ if self.types.applied_generic_alias(&ty) => Some("M7"),
                    "ptr" => Some("M7"),
                    "shared" | "weak" | "cell" => Some("M11"),
                    "atomic" | "mutex" | "rwlock" => Some("M14"),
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
            .or_else(|| (tensors && tensor(&ty.base)).then_some("M12"))
        {
            Rule::Later(ty.wrapper.unwrap_or(module))
        } else if accepts(&ty.base) {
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
                .or_else(|| (tensors && tensor(&ty.base)).then_some("M12"))
                .or_else(|| {
                    (overloadable && self.operators.declares(&ty.base, op, arity)).then_some("M10")
                })
            {
                return Rule::Later(ty.wrapper.unwrap_or(module));
            }
        }
        if accepts(&a.base, b.as_ref().map(|ty| ty.base.as_ref())) {
            a.wrapper
                .or_else(|| b.and_then(|ty| ty.wrapper))
                .map_or(Rule::Local, Rule::Later)
        } else {
            Rule::Refused
        }
    }
}

pub(super) fn literal_base(types: &TypeNames<'_>, ty: &str) -> ValueType {
    let mut ty = ValueType::from(ty);
    let mut seen = HashSet::new();
    loop {
        match types.parts_for_rule(&ty) {
            RuleParts::Union(_) => return ty,
            RuleParts::Option(inner) => ty = inner,
            _ => match types.refinement_base(&ty) {
                Some(base) if seen.insert(ty.clone()) => ty = base.into(),
                _ => return ty,
            },
        }
    }
}

impl TypeNames<'_> {
    fn parts_for_rule(&self, ty: &str) -> RuleParts {
        self.rule_parts(ty).unwrap_or_else(|| {
            // Inferred types still use their existing representation during the migration.
            if let Some(members) = union_members(ty) {
                RuleParts::Union(members.map(ValueType::from).collect())
            } else if let Some(inner) = option_inner(ty) {
                RuleParts::Option(inner.into())
            } else if let Some(interface) = ty.strip_prefix("dyn ") {
                RuleParts::Dyn(interface.into())
            } else {
                RuleParts::Plain
            }
        })
    }

    pub(super) fn is_option(&self, ty: &str) -> bool {
        matches!(self.parts_for_rule(ty), RuleParts::Option(_))
    }

    pub(super) fn is_union(&self, ty: &str) -> bool {
        matches!(self.parts_for_rule(ty), RuleParts::Union(_))
    }

    /// The innermost contracts that may type a literal before the enclosing placement.
    pub(super) fn literal_targets(&self, ty: &str) -> Vec<ValueType> {
        let mut stack = vec![ValueType::from(ty)];
        let mut leaves = Vec::new();
        let mut seen = HashSet::new();
        while let Some(ty) = stack.pop() {
            if !seen.insert(ty.clone()) {
                continue;
            }
            match self.parts_for_rule(&ty) {
                RuleParts::Option(inner) => stack.push(inner),
                RuleParts::Union(members) => stack.extend(members.into_iter().rev()),
                _ => match self.refinement_base(&ty) {
                    Some(base) => stack.push(base.into()),
                    None => leaves.push(ty),
                },
            }
        }
        leaves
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

fn option_inner(ty: &str) -> Option<&str> {
    if union_members(ty).is_some() || super::calls::callable_parts(ty).is_some() {
        return None;
    }
    if let Some(inner) = ty.strip_suffix('?') {
        return Some(
            inner
                .strip_prefix('(')
                .and_then(|inner| inner.strip_suffix(')'))
                .unwrap_or(inner),
        );
    }
    ty.strip_prefix("option[")?.strip_suffix(']')
}

fn tensor(ty: &str) -> bool {
    matches!(
        ty.split_once('[').map(|(name, _)| name),
        Some("tensor" | "vec" | "matrix")
    )
}
