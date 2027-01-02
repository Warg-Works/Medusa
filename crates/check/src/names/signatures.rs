//! Collect function contracts and check parameter defaults at their declaration.

use super::{
    BindingKind, Body, annotated_value, child,
    context::{ExpectedFrom, damaged_result, function_values},
    file_function, nodes, tokens, words,
};
use crate::states::{CheckResult, TypeState};
use crate::{
    declarations::compile_time,
    has_syntax_error, intact_parameters,
    types::{TypeNames, TypePosition, ValueType, type_positions},
};
use report::{Diagnostic, Span};
use std::{collections::HashSet, ops::Range};
use syntax::{Node, NodeKind, Token};

/// How a named declaration can receive a supplied argument.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Passing {
    PositionalOnly,
    Either,
    Variadic,
    NamedOnly,
}

/// A parameter and the source of its annotation and optional default.
pub(super) struct Parameter<'a> {
    pub(super) name: Token<'a>,
    pub(super) annotation: Node<'a>,
    pub(super) access: Option<Token<'a>>,
    pub(super) ty: Option<ValueType>,
    pub(super) generic: bool,
    failed_type: bool,
    pub(super) passing: Passing,
    pub(super) default: Option<Node<'a>>,
}

/// A callable contract independent of the outcome of checking its body.
pub(super) struct Signature<'a> {
    pub(super) parameters: Vec<Parameter<'a>>,
    pub(super) result: Option<ValueType>,
    pub(super) callable_type: Option<ValueType>,
    pub(super) generic: bool,
    pub(super) failed_type: bool,
}

impl<'a> Signature<'a> {
    pub(super) fn read(
        function: Node<'a>,
        types: &TypeNames<'_>,
        errors: &[u32],
        in_scope: impl Fn(&str) -> bool,
    ) -> Option<Self> {
        let parameters = child(function, NodeKind::Parameters)?;
        if !intact_parameters(parameters, errors) {
            return None;
        }
        let slash = nodes(parameters)
            .find(|&node| tokens(node).any(|token| token.text() == "/"))
            .map(|node| node.range().start);
        let mut named_only = false;
        let mut entries = Vec::new();
        let generics: HashSet<_> = child(function, NodeKind::Generics)
            .into_iter()
            .flat_map(nodes)
            .filter_map(|item| words(item).next().map(Token::text))
            .collect();
        let local = |name: &str| generics.contains(name) || in_scope(name);
        for node in nodes(parameters) {
            let star = tokens(node).any(|token| token.text() == "*");
            let passing = if star {
                Passing::Variadic
            } else if named_only {
                Passing::NamedOnly
            } else if slash.is_some_and(|slash| node.range().start < slash) {
                Passing::PositionalOnly
            } else {
                Passing::Either
            };
            named_only |= star;
            if let Some(mut entry) = Parameter::read(node, types) {
                entry.passing = passing;
                entry.generic = types.mentions(entry.annotation, &generics);
                entries.push(entry);
            }
        }
        let parameter_names: HashSet<_> = entries.iter().map(|entry| entry.name.text()).collect();
        let known = |annotation| {
            if type_positions(annotation, TypePosition::Type).any(|(node, position)| {
                parameter_names.contains(node.text()) && position != TypePosition::Dimension
            }) {
                return false;
            }
            types.known_annotation(annotation, |name| {
                local(name) || parameter_names.contains(name)
            })
        };
        for entry in &mut entries {
            if entry.ty.is_none() || !known(entry.annotation) {
                entry.ty = None;
                entry.failed_type = true;
            }
        }
        let (result, _) = function_values(function);
        let bad_result = result.is_some_and(|node| !known(node));
        let result = if damaged_result(function, result, errors) || bad_result {
            None
        } else {
            result.map_or_else(|| Some(ValueType::UNIT), |node| types.annotation(node))
        };
        let failed_type = result.is_none()
            || entries.iter().any(|entry| {
                entry.failed_type
                    || super::value_name(entry.name.text()) == super::ValueName::Invalid
            });
        let callable_type = if generics.is_empty() {
            result
                .as_ref()
                .and_then(|result| callable_type(types, &entries, result))
        } else {
            None
        };
        Some(Self {
            parameters: entries,
            result,
            callable_type,
            generic: !generics.is_empty(),
            failed_type,
        })
    }
}

impl<'a> Parameter<'a> {
    fn read(node: Node<'a>, types: &TypeNames<'_>) -> Option<Self> {
        let mut names = words(node);
        let first = names.next()?;
        let following = names.next();
        let name = following.unwrap_or(first);
        let mut values = nodes(node).filter(|node| node.kind() != NodeKind::Attribute);
        let annotation = values.next()?;
        Some(Self {
            name,
            annotation,
            access: following.map(|_| first),
            ty: types.annotation(annotation),
            generic: false,
            failed_type: false,
            passing: Passing::Either,
            default: values.next(),
        })
    }
}

impl Signature<'_> {
    pub(super) fn has_flexible_inputs(&self) -> bool {
        flexible_inputs(&self.parameters)
    }
}

fn flexible_inputs(parameters: &[Parameter<'_>]) -> bool {
    parameters.iter().any(|parameter| {
        parameter.default.is_some()
            || matches!(parameter.passing, Passing::Variadic | Passing::NamedOnly)
    })
}

// Keep the declaration's calling convention when a positional type cannot express it.
fn callable_type(
    types: &TypeNames<'_>,
    parameters: &[Parameter<'_>],
    result: &ValueType,
) -> Option<ValueType> {
    let flexible = flexible_inputs(parameters);
    let mut inputs = Vec::with_capacity(parameters.len());
    let mut named = false;
    for (index, parameter) in parameters.iter().enumerate() {
        let ty = parameter.ty?;
        let mut before = String::new();
        if flexible {
            if parameter.passing == Passing::NamedOnly && !named {
                before.push_str("*, ");
                named = true;
            } else if parameter.passing == Passing::Variadic {
                before.push('*');
                named = true;
            }
            before.push_str(parameter.name.text());
            before.push_str(": ");
        }
        if let Some(access) = parameter.access {
            before.push_str(access.text());
            before.push(' ');
        }
        let default = flexible && parameter.default.is_some();
        let slash = flexible
            && parameter.passing == Passing::PositionalOnly
            && parameters
                .get(index + 1)
                .is_none_or(|next| next.passing != Passing::PositionalOnly);
        let after = match (default, slash) {
            (true, true) => " = ..., /",
            (true, false) => " = ...",
            (false, true) => ", /",
            (false, false) => "",
        };
        inputs.push(types.callable_input(ty, before, after));
    }
    Some(types.positional_callable(inputs, *result))
}

impl<'a> Body<'a, '_> {
    pub(super) fn declare_parameters(&mut self, function: Node<'a>, signature: &Signature<'a>) {
        let mut optional = None;
        for parameter in &signature.parameters {
            let name = parameter.name;
            if matches!(parameter.passing, Passing::PositionalOnly | Passing::Either) {
                if parameter.default.is_some() {
                    optional.get_or_insert(name);
                } else if let Some(earlier) = optional {
                    self.checked.diagnostics.push(
                        Diagnostic::error(
                            "M2022",
                            format!(
                                "Required positional parameter {} follows an optional parameter",
                                name.text()
                            ),
                        )
                        .at(Span::new(self.source, name.range()))
                        .with_related(
                            "Optional parameter declared here",
                            Span::new(self.source, earlier.range()),
                        ),
                    );
                }
            }
            let ty = match parameter.passing {
                Passing::Variadic => parameter.ty.map(|ty| self.types.apply("slice", [ty])),
                _ => parameter.ty,
            };
            if self.declare(name, BindingKind::Fixed, ty) {
                self.record_parameter(
                    function,
                    name,
                    parameter.access,
                    ty,
                    Some(parameter.annotation),
                    parameter.passing == Passing::Variadic,
                );
            }
            if parameter.failed_type
                && let Some(binding) = self.declared_here(name)
            {
                binding.state = TypeState::Failed(crate::states::Failure::Declaration);
            }
        }
    }

    pub(super) fn check_default(&mut self, node: Node<'a>) {
        let Some((annotation, value)) = annotated_value(node) else {
            return;
        };
        let Some(name) = words(node).last() else {
            return;
        };
        if self.has_failure(annotation)
            || self.has_failure(value)
            || has_syntax_error(node, self.syntax_errors)
        {
            return;
        }
        let pure = compile_time(
            value,
            |name| {
                self.local(name).is_none()
                    && !file_function(self.headers, name)
                    && self.types.cast_target(name).is_some()
            },
            true,
            |node| {
                self.local(node.text()).is_none()
                    && self
                        .headers
                        .get(node.text())
                        .is_some_and(|header| header.constant)
            },
        );
        if !pure {
            let cause = self.default_error(
                name,
                annotation,
                value,
                format!(
                    "Default for {} must be a pure compile-time expression",
                    name.text()
                ),
            );
            self.mark_failed(value, cause);
            return;
        }
        if let Some(expected) = self.types.annotation(annotation)
            && let Some(actual) = self.type_for_contract(value, &expected)
            && !self.types.same(actual, expected)
        {
            self.default_error(
                name,
                annotation,
                value,
                format!(
                    "Default for {} has type {}, expected {}",
                    name.text(),
                    self.types.display(&actual),
                    annotation.text()
                ),
            );
        }
    }

    pub(super) fn apply_list_context(
        &mut self,
        node: Node<'_>,
        expected: &ValueType,
        origin: Option<Range<u32>>,
    ) {
        self.apply_value_evidence(node, expected, origin, ExpectedFrom::Place);
    }

    pub(super) fn apply_value_evidence(
        &mut self,
        node: Node<'_>,
        expected: &ValueType,
        origin: Option<Range<u32>>,
        from: ExpectedFrom,
    ) {
        if let TypeState::Open(pending) = self.type_state(node) {
            let site = match from {
                // The argument is the evidence, not the parameter's declaration.
                ExpectedFrom::Place => node.range(),
                ExpectedFrom::Peer => origin.unwrap_or_else(|| node.range()),
            };
            self.apply_open_context(pending, expected, site, from);
        }
    }

    fn collection_peer(&self, ty: &ValueType) -> bool {
        self.types.list_element(ty).is_some()
            || self.types.has_head(ty, "set")
            || self.types.dictionary_parts(ty).is_some()
    }

    /// A wider place can supply an item type only if it has a single collection form.
    fn exact_item_contract(&self, ty: ValueType) -> Option<ValueType> {
        use crate::types::RuleParts;
        match self.types.rule_parts(&ty) {
            RuleParts::Plain if self.types.refinement_base(&ty).is_none() => Some(ty),
            RuleParts::Option(item) if self.collection_peer(&item) => Some(item),
            _ => None,
        }
    }

    pub(super) fn apply_open_context(
        &mut self,
        input: crate::inference::Pending,
        expected: &ValueType,
        place: Range<u32>,
        from: ExpectedFrom,
    ) {
        use crate::inference::Shape;
        let mut work = vec![(input, *expected)];
        let mut seen = HashSet::new();
        while let Some((input, ty)) = work.pop() {
            if self.inference.known(input).is_some()
                || !seen.insert((input, self.types.canonical(ty)))
            {
                continue;
            }
            if let Some(Shape::DictionaryKey(owner)) = self.inference.shape(input) {
                if from == ExpectedFrom::Place
                    && let Some(ty) = self.exact_item_contract(ty)
                {
                    self.inference
                        .give_dictionary_key(*owner, ty, place.clone());
                }
                continue;
            }
            if (from == ExpectedFrom::Place || self.collection_peer(&ty))
                && let Some(owner) = self
                    .inference
                    .contextual_element_owner(input)
                    .or_else(|| self.inference.element_owner(input))
            {
                if let Some(ty) = self.exact_item_contract(ty) {
                    self.inference.supply_element(owner, ty, place.clone());
                }
                continue;
            }
            let ty = if from == ExpectedFrom::Place {
                self.wrapped_collection_contract(input, &ty).unwrap_or(ty)
            } else {
                ty
            };
            if self.inference.collection_kind(input).is_some() {
                self.inference
                    .give_collection_context(input, ty, place.clone());
                continue;
            }
            if let Some(element) = self.types.list_element(&ty) {
                if let Some(item) = self.inference.stored_element(input) {
                    work.push((item, element));
                } else if self.inference.shape(input).is_none() {
                    self.inference.supply_element(input, element, place.clone());
                }
            }
            if let Some(shape) = self.inference.shape(input) {
                match shape {
                    Shape::Tuple(parts) => {
                        let types = self.types.tuple_parts(&ty);
                        if let Some(types) = types.filter(|types| types.len() == parts.len()) {
                            work.extend(parts.iter().zip(types).filter_map(
                                |(part, ty)| match part {
                                    TypeState::Open(part) => Some((*part, ty)),
                                    _ => None,
                                },
                            ));
                        }
                    }
                    Shape::Dict(_, TypeState::Open(value), true) => {
                        if let Some((_, ty)) = self.types.dictionary_parts(&ty) {
                            work.push((*value, ty));
                        }
                    }
                    Shape::Items(head, items, true) => {
                        if let Some(ty) = self.types.applied_part(&ty, head, 0) {
                            work.extend(items.iter().filter_map(|item| match item {
                                TypeState::Open(item) => Some((*item, ty)),
                                _ => None,
                            }));
                        }
                    }
                    Shape::Value(TypeState::Open(value)) => work.push((*value, ty)),
                    Shape::Slice(TypeState::Open(item), _) => {
                        if let Some(ty) = self.types.applied_part(&ty, "slice", 0) {
                            work.push((*item, ty));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The distinct collection forms can take a single matching part of a wider type.
    fn wrapped_collection_contract(
        &self,
        input: crate::inference::Pending,
        ty: &ValueType,
    ) -> Option<ValueType> {
        use crate::inference::{OpenItems, Shape};
        if !self.types.is_option(ty) && !self.types.is_union(ty) {
            return None;
        }
        let shape = self.inference.partial_type(input);
        let mut contracts = self.types.literal_targets(ty).into_iter().filter(|target| {
            let fits_head = match self.inference.collection_kind(input) {
                Some(OpenItems::Set) => self.types.has_head(target, "set"),
                Some(OpenItems::Dictionary(..)) => self.types.dictionary_parts(target).is_some(),
                Some(OpenItems::Generator) => false,
                None if matches!(self.inference.shape(input), Some(Shape::Slice(..))) => {
                    self.types.has_head(target, "slice")
                }
                None if self.inference.is_open_list(input) => {
                    self.types.list_element(target).is_some()
                }
                None => shape.is_some(),
            };
            fits_head && shape.is_none_or(|shape| self.types.parts_can_match(shape, *target))
        });
        let first = contracts.next()?;
        contracts.next().is_none().then_some(first)
    }

    pub(super) fn open_list_clash(
        &self,
        input: crate::inference::Pending,
        ty: &ValueType,
    ) -> Option<ValueType> {
        let shape = self.inference.partial_type(input)?;
        (!self.types.parts_can_match(shape, *ty)
            && self.place_rule(&shape, ty, false) == super::rules::Rule::Refused
            && !self
                .types
                .literal_targets(ty)
                .iter()
                .any(|target| self.types.parts_can_match(shape, *target)))
        .then_some(shape)
    }

    /// A contract can decide a whole open list, but never the result of indexing it.
    pub(super) fn contract_input(
        &mut self,
        node: Node<'_>,
        expected: &ValueType,
        origin: Option<Range<u32>>,
    ) -> Option<crate::inference::Pending> {
        self.apply_list_context(node, expected, origin);
        let TypeState::Open(pending) = self.type_state(node) else {
            return None;
        };
        Some(pending).filter(|&pending| self.open_list_clash(pending, expected).is_none())
    }

    pub(super) fn type_for_contract(
        &mut self,
        node: Node<'a>,
        expected: &ValueType,
    ) -> Option<ValueType> {
        self.type_with_contract(node, Some(expected)).ok()
    }

    pub(super) fn type_with_contract(
        &mut self,
        node: Node<'a>,
        expected: Option<&ValueType>,
    ) -> CheckResult {
        self.type_with_expected(node, expected, ExpectedFrom::Place)
    }

    pub(super) fn type_with_expected(
        &mut self,
        node: Node<'a>,
        expected: Option<&ValueType>,
        from: ExpectedFrom,
    ) -> CheckResult {
        if self.has_failure(node) {
            return self.type_state(node).answer();
        }
        let Some(expected) = expected else {
            return self.type_state(node).answer();
        };
        if let Some(ty) = self.character_literal(node)
            && {
                let targets = self.types.literal_targets(expected);
                targets.contains(&ValueType::CHAR) && !targets.contains(&ValueType::STR)
            }
        {
            self.remember(node, ty);
        }
        self.apply_value_evidence(node, expected, None, from);
        if let TypeState::Known(ty) = self.type_state(node) {
            return Ok(self.fit_type(
                node,
                ty,
                expected,
                self.literals.number(node).is_some() || node.kind() == NodeKind::Literal,
            ));
        }
        if self.bare_none(node) {
            return Ok(self.fit_type(node, ValueType::NONE, expected, true));
        }
        if let TypeState::Open(pending) = self.type_state(node)
            && let Some(shape) = self.open_list_clash(pending, expected)
        {
            // The incompatible list shape is known, even though its element is not.
            self.inference.report_type_error(pending);
            return Ok(shape);
        }
        self.type_state(node).answer()
    }

    pub(super) fn bare_none(&self, mut node: Node<'_>) -> bool {
        while node.kind() == NodeKind::Paren {
            let Some(inner) = nodes(node).next() else {
                return false;
            };
            node = inner;
        }
        matches!(node.kind(), NodeKind::Name | NodeKind::Literal)
            && node.text() == "None"
            && !self.origins.contains_key(&node.id())
    }

    pub(super) fn fit_type(
        &mut self,
        node: Node<'a>,
        actual: ValueType,
        expected: &ValueType,
        literal: bool,
    ) -> ValueType {
        if !self.types.same(actual, *expected)
            && let super::rules::Rule::Later(module) = self.place_rule(&actual, expected, literal)
        {
            self.leave_to(node, module);
            self.literals.hold(node);
            return *expected;
        }
        actual
    }

    fn default_error(
        &mut self,
        name: Token<'_>,
        annotation: Node<'_>,
        value: Node<'_>,
        message: String,
    ) -> crate::states::Failure {
        self.report_error(
            Diagnostic::error("M2023", message)
                .at(Span::new(self.source, value.range()))
                .with_related(
                    format!("Parameter {}: {}", name.text(), annotation.text()),
                    Span::new(self.source, name.range()),
                ),
        )
    }
}
