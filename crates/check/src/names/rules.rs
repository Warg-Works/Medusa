//! Decide which type rules this checker owns and which need a later module.

use super::{Body, child, members::string_literal, nodes, signatures::Signature};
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
    generic_nominal: bool,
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
                    if types.with_name(ty, |name| types.is_nominal(name)) == Some(true)
                        || types.generic_nominal_head(ty).is_some()
                    {
                        operators
                            .entry(types.canonical(*ty))
                            .or_default()
                            .insert((op, signature.parameters.len()));
                    }
                }
            }
        }
        Self(operators)
    }

    pub(super) fn declares(&self, ty: &ValueType, op: &str, arity: usize) -> bool {
        self.0.get(ty).is_some_and(|ops| ops.contains(&(op, arity)))
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn place_rule(
        &self,
        actual: &ValueType,
        expected: &ValueType,
        literal: bool,
    ) -> Rule {
        if self.types.same(*actual, *expected) {
            return Rule::Local;
        }
        let mut pairs = vec![(*actual, *expected, None)];
        let mut seen = HashSet::new();
        while let Some((actual, expected, wrapper)) = pairs.pop() {
            if self.types.same(actual, expected) {
                return wrapper.map_or(Rule::Local, Rule::Later);
            }
            if !seen.insert((self.types.canonical(actual), self.types.canonical(expected))) {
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
            let from = self.types.rule_parts(&actual);
            let to = self.types.rule_parts(&expected);
            if let (RuleParts::Option(from), RuleParts::Option(to)) = (&from, &to) {
                pairs.push((*from, *to, Some("M6")));
                continue;
            }
            if let RuleParts::Option(inner) = &to {
                if actual == ValueType::NONE {
                    return Rule::Later("M6");
                }
                pairs.push((actual, *inner, Some("M6")));
            }
            if let RuleParts::Option(inner) = &from {
                pairs.push((*inner, expected, Some("M6")));
            }
            let from_base = self.types.refinement_base(&actual);
            let to_base = self.types.refinement_base(&expected);
            if let Some(base) = from_base {
                pairs.push((base, expected, Some("M6")));
            }
            if let Some(base) = to_base {
                pairs.push((actual, base, Some("M6")));
            }
            let wrapped =
                |parts: &RuleParts| matches!(parts, RuleParts::Option(_) | RuleParts::Union(_));
            match (&from, &to) {
                (RuleParts::Union(_), RuleParts::Union(_)) => return Rule::Later("M6"),
                (RuleParts::Union(from), _) => pairs.extend(
                    from.iter()
                        .copied()
                        .map(|member| (member, expected, Some("M6"))),
                ),
                (_, RuleParts::Union(to)) => pairs.extend(
                    to.iter()
                        .copied()
                        .map(|member| (actual, member, Some("M6"))),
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
            let record = self
                .types
                .generic_nominal_head(&actual)
                .map_or(actual, |name| self.types.named(&name));
            if self.records.inherits(&record, &expected) {
                return Rule::Later(wrapper.unwrap_or("M6"));
            }
            if let RuleParts::Dyn(interface) = to
                && self.types.is_component(&actual)
            {
                if self.types.implements(&actual, &interface) {
                    return Rule::Later(wrapper.unwrap_or("M10"));
                }
                continue;
            }
            if self.different_applications(&actual, &expected) {
                return Rule::Later(wrapper.unwrap_or("M7"));
            }
            if let Some(module) = self
                .type_view(&actual)
                .later
                .or_else(|| self.type_view(&expected).later)
            {
                return Rule::Later(wrapper.unwrap_or(module));
            }
            if tensor(self.types, &actual) && tensor(self.types, &expected) {
                return Rule::Later(wrapper.unwrap_or("M12"));
            }
        }
        Rule::Refused
    }

    fn generic_type(&self, ty: &ValueType) -> bool {
        let Some(name) = self.types.root_name(ty, false) else {
            return false;
        };
        self.local(&name)
            .is_some_and(|binding| matches!(binding.state, TypeState::Later("M7")))
    }

    pub(super) fn different_applications(&self, a: &ValueType, b: &ValueType) -> bool {
        !self.types.same(*a, *b)
            && self.types.generic_nominal_head(a).is_some_and(|name| {
                self.types.generic_nominal_head(b).as_deref() == Some(name.as_ref())
            })
    }

    pub(super) fn type_view(&self, ty: &ValueType) -> TypeView {
        let mut ty = *ty;
        let mut wrapper = None;
        let mut seen = HashSet::new();
        let later = loop {
            match self.types.rule_parts(&ty) {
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
                if !seen.insert(ty) {
                    break Some("M6");
                }
                ty = base;
            } else {
                let root = self.types.root_name(&ty, true);
                let name = root.as_deref().unwrap_or("");
                break match name {
                    _ if self.types.applied_generic_alias(&ty) => Some("M7"),
                    _ if self.types.generic_nominal_head(&ty).is_some() => None,
                    _ if self.types.is_declared_application(&ty) => Some("M7"),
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
            generic_nominal: self.types.generic_nominal_head(&ty).is_some(),
            wrapper,
            later,
        }
    }

    /// Local eligibility is shared by plain types and the bases of wrapped types.
    pub(super) fn type_rule(
        &self,
        ty: &ValueType,
        tensors: bool,
        accepts: impl FnOnce(&ValueType) -> bool,
    ) -> Rule {
        let ty = self.type_view(ty);
        self.require_type(ty, tensors, accepts)
    }

    /// An operation on the receiver itself can need its generic members or layout.
    pub(super) fn receiver_rule(
        &self,
        ty: &ValueType,
        accepts: impl FnOnce(&ValueType) -> bool,
    ) -> Rule {
        let mut ty = self.type_view(ty);
        if ty.generic_nominal {
            ty.later = Some("M7");
        }
        self.require_type(ty, true, accepts)
    }

    fn require_type(
        &self,
        ty: TypeView,
        tensors: bool,
        accepts: impl FnOnce(&ValueType) -> bool,
    ) -> Rule {
        if let Some(module) = ty
            .later
            .or_else(|| (tensors && tensor(self.types, &ty.base)).then_some("M12"))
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
        a: &ValueType,
        b: Option<&ValueType>,
        accepts: impl FnOnce(&ValueType, Option<&ValueType>) -> bool,
    ) -> Rule {
        let a = self.type_view(a);
        let b = b.map(|ty| self.type_view(ty));
        let operands = std::iter::once(&a).chain(b.as_ref());
        let tensors = !matches!(op, "not" | "and" | "or");
        let overloadable = tensors && !matches!(op, "is" | "in" | "not in");
        // The index rule classifies the receiver; the index is checked separately.
        let arity = if op == "[]" {
            2
        } else {
            1 + usize::from(b.is_some())
        };
        for ty in operands {
            if let Some(module) = ty
                .later
                .or_else(|| (tensors && tensor(self.types, &ty.base)).then_some("M12"))
                .or_else(|| {
                    (overloadable
                        && self
                            .operators
                            .declares(&self.types.canonical(ty.base), op, arity))
                    .then_some("M10")
                })
                .or_else(|| (op == "[]" && ty.generic_nominal).then_some("M7"))
            {
                return Rule::Later(ty.wrapper.unwrap_or(module));
            }
        }
        if accepts(&a.base, b.as_ref().map(|ty| &ty.base)) {
            a.wrapper
                .or_else(|| b.and_then(|ty| ty.wrapper))
                .map_or(Rule::Local, Rule::Later)
        } else {
            Rule::Refused
        }
    }
}

pub(super) fn literal_base(types: &TypeNames<'_>, ty: &ValueType) -> ValueType {
    let mut ty = *ty;
    let mut seen = HashSet::new();
    loop {
        match types.rule_parts(&ty) {
            RuleParts::Union(_) => return ty,
            RuleParts::Option(inner) => ty = inner,
            _ => match types.refinement_base(&ty) {
                Some(base) if seen.insert(ty) => ty = base,
                _ => return ty,
            },
        }
    }
}

impl TypeNames<'_> {
    pub(super) fn is_option(&self, ty: &ValueType) -> bool {
        matches!(self.rule_parts(ty), RuleParts::Option(_))
    }

    pub(super) fn is_union(&self, ty: &ValueType) -> bool {
        matches!(self.rule_parts(ty), RuleParts::Union(_))
    }

    /// The innermost contracts that may type a literal before the enclosing placement.
    pub(super) fn literal_targets(&self, ty: &ValueType) -> Vec<ValueType> {
        let mut stack = vec![*ty];
        let mut leaves = Vec::new();
        let mut seen = HashSet::new();
        while let Some(ty) = stack.pop() {
            if !seen.insert(self.canonical(ty)) {
                continue;
            }
            match self.rule_parts(&ty) {
                RuleParts::Option(inner) => stack.push(inner),
                RuleParts::Union(members) => stack.extend(members.into_iter().rev()),
                _ => match self.refinement_base(&ty) {
                    Some(base) => stack.push(base),
                    None => leaves.push(ty),
                },
            }
        }
        leaves
    }
}

fn tensor(types: &TypeNames<'_>, ty: &ValueType) -> bool {
    matches!(
        types.application_head(ty).as_deref(),
        Some("tensor" | "vec" | "matrix")
    )
}
