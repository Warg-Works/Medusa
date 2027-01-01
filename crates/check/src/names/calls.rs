//! Match call arguments to a declaration without changing evaluation order.

use super::{
    Body,
    builtins::BuiltinParameter,
    context::Expected,
    nodes,
    signatures::{Parameter, Passing, Signature},
    words,
};
use crate::states::TypeState;
use crate::{
    has_syntax_error,
    types::{TypeNames, ValueType},
};
use report::{Diagnostic, Span};
use std::{collections::HashMap, ops::Range};
use syntax::{Node, NodeKind, Token};

/// Source-ordered value expressions and their matched formal parameters.
pub(super) struct BoundCall<'a, 'b> {
    matches: Vec<Matched<'a, 'b>>,
    next: usize,
}

/// The supplied expression and the input that governs it.
struct Matched<'a, 'b> {
    site: Node<'a>,
    value: Node<'a>,
    input: Input<'a, 'b>,
}

/// Named declarations keep parameter spans; callable types have positional inputs.
enum Input<'a, 'b> {
    Named(Formal<'a, 'b>),
    Positional(ValueType, Option<Token<'a>>),
}

/// A formal name can come from the file or from an unlocated prelude signature.
#[derive(Clone, Copy)]
enum Formal<'a, 'b> {
    Source(&'b Parameter<'a>),
    Builtin(BuiltinParameter),
}

impl<'a> Formal<'a, '_> {
    fn name(&self) -> &str {
        match self {
            Self::Source(parameter) => parameter.name.text(),
            Self::Builtin(parameter) => parameter.name,
        }
    }

    fn origin(self) -> Option<Token<'a>> {
        match self {
            Self::Source(parameter) => Some(parameter.name),
            Self::Builtin(_) => None,
        }
    }

    fn passing(self) -> Passing {
        match self {
            Self::Source(parameter) => parameter.passing,
            Self::Builtin(parameter) => parameter.passing,
        }
    }

    fn optional(self) -> bool {
        match self {
            Self::Source(parameter) => parameter.default.is_some(),
            Self::Builtin(parameter) => parameter.optional,
        }
    }
}

impl Input<'_, '_> {
    fn ty(&self) -> Option<&ValueType> {
        match self {
            Self::Named(Formal::Source(parameter)) if !parameter.generic => parameter.ty.as_ref(),
            Self::Named(_) => None,
            Self::Positional(ty, _) => Some(ty),
        }
    }

    fn origin(&self) -> Option<Token<'_>> {
        match self {
            Self::Named(parameter) => parameter.origin(),
            Self::Positional(_, origin) => *origin,
        }
    }
}

impl BoundCall<'_, '_> {
    pub(super) fn context(&mut self, argument: Node<'_>) -> Option<Expected> {
        let matched = self.matches.get(self.next)?;
        if matched.site.id() != argument.id() {
            return None;
        }
        self.next += 1;
        let mut expected = Expected::literal(matched.input.ty()?.clone());
        expected.origin = matched.input.origin().map(Token::range);
        Some(expected)
    }
}

impl<'a, 'b> Body<'a, 'b> {
    pub(super) fn direct_call(
        &mut self,
        chain: Node<'a>,
        arguments: Node<'a>,
    ) -> Option<BoundCall<'a, 'b>> {
        let mut parts = nodes(chain);
        let callee = parts.next()?;
        if parts.next()?.id() != arguments.id() {
            return None;
        }
        if has_syntax_error(arguments, self.syntax_errors) {
            return None;
        }
        let signature = self.named_signature(callee).or_else(|| {
            let TypeState::Known(ty) = self.type_state(callee) else {
                return None;
            };
            self.flexible_signature(&ty)
        });
        let matches = if let Some(signature) = signature {
            if signature.failed_type {
                return None;
            }
            let parameters: Vec<_> = signature.parameters.iter().map(Formal::Source).collect();
            self.bind_arguments(callee.text(), callee.range(), arguments, &parameters)
        } else {
            self.positional_arguments(callee, arguments)?
        };
        Some(BoundCall { matches, next: 0 })
    }

    pub(super) fn named_signature(&self, callee: Node<'_>) -> Option<&'b Signature<'a>> {
        if callee.kind() != NodeKind::Name || self.local(callee.text()).is_some() {
            return None;
        }
        let overloads = self.headers.get(callee.text())?.overloads.as_ref()?;
        if overloads.len() != 1 {
            return None;
        }
        self.signatures.get(&overloads.values().next()?.1)
    }

    pub(super) fn flexible_signature(&self, ty: &str) -> Option<&'b Signature<'a>> {
        self.signatures.get(self.flexible_calls.get(ty)?)
    }

    fn bind_arguments(
        &mut self,
        name: &str,
        callee: Range<u32>,
        arguments: Node<'a>,
        parameters: &[Formal<'a, 'b>],
    ) -> Vec<Matched<'a, 'b>> {
        let by_name: HashMap<_, _> = parameters
            .iter()
            .enumerate()
            .map(|(i, parameter)| (parameter.name(), i))
            .collect();
        let mut first_supply: Vec<Option<Range<u32>>> = vec![None; parameters.len()];
        let mut matches = Vec::new();
        let mut positional = 0;
        let mut malformed = false;
        for argument in nodes(arguments) {
            let (label, value) = if argument.kind() == NodeKind::Argument {
                let (Some(label), Some(value)) = (words(argument).next(), nodes(argument).next())
                else {
                    continue;
                };
                (Some(label), value)
            } else {
                (None, argument)
            };
            let matched = if let Some(label) = label {
                let index = by_name.get(label.text()).copied();
                match index.map(|index| parameters[index]) {
                    Some(parameter)
                        if matches!(parameter.passing(), Passing::Either | Passing::NamedOnly) =>
                    {
                        index
                    }
                    parameter => {
                        let message = match parameter.map(Formal::passing) {
                            Some(Passing::PositionalOnly) => {
                                format!("Parameter {} is positional-only", label.text())
                            }
                            Some(Passing::Variadic) => format!(
                                "Variadic parameter {} collects positional arguments",
                                label.text()
                            ),
                            _ => format!("Unknown argument {}", label.text()),
                        };
                        self.argument_error(
                            label.range(),
                            message,
                            parameter.and_then(Formal::origin),
                            None,
                        );
                        None
                    }
                }
            } else {
                match parameters.get(positional) {
                    Some(parameter) if parameter.passing() == Passing::NamedOnly => {
                        self.argument_error(
                            value.range(),
                            format!("Parameter {} must be supplied by name", parameter.name()),
                            parameter.origin(),
                            None,
                        );
                        None
                    }
                    Some(parameter) => {
                        let index = positional;
                        if parameter.passing() != Passing::Variadic {
                            positional += 1;
                        }
                        Some(index)
                    }
                    None => {
                        self.argument_error(
                            value.range(),
                            format!("Too many positional arguments for {name}"),
                            None,
                            None,
                        );
                        None
                    }
                }
            };
            let Some(index) = matched else {
                malformed = true;
                continue;
            };
            let place = label.map_or_else(|| value.range(), Token::range);
            if let Some(earlier) = first_supply[index].as_ref()
                && parameters[index].passing() != Passing::Variadic
            {
                self.argument_error(
                    place,
                    format!(
                        "Argument {} is supplied more than once",
                        parameters[index].name()
                    ),
                    None,
                    Some(earlier.clone()),
                );
                malformed = true;
            } else {
                first_supply[index].get_or_insert(place);
                matches.push(Matched {
                    site: argument,
                    value,
                    input: Input::Named(parameters[index]),
                });
            }
        }
        if !malformed {
            for (parameter, supplied) in parameters.iter().zip(first_supply) {
                if supplied.is_none()
                    && !parameter.optional()
                    && parameter.passing() != Passing::Variadic
                {
                    self.argument_error(
                        callee.clone(),
                        format!("Missing required argument {}", parameter.name()),
                        parameter.origin(),
                        None,
                    );
                }
            }
        }
        matches
    }

    pub(super) fn check_arguments(&mut self, call: BoundCall<'a, 'b>) {
        self.check_matched(call.matches, None);
    }

    pub(super) fn check_late_arguments(&mut self, call: BoundCall<'a, 'b>) {
        for matched in &call.matches {
            if let Some(ty) = matched.input.ty() {
                self.literal_context(matched.value, Some(ty));
            }
        }
        self.check_arguments(call);
    }

    pub(super) fn check_builtin_arguments(
        &mut self,
        name: Token<'a>,
        arguments: Node<'a>,
        parameters: &[BuiltinParameter],
    ) -> bool {
        if has_syntax_error(arguments, self.syntax_errors) || self.has_failure(arguments) {
            return false;
        }
        let errors = self.checked.diagnostics.len();
        let parameters: Vec<_> = parameters.iter().copied().map(Formal::Builtin).collect();
        let matches = self.bind_arguments(name.text(), name.range(), arguments, &parameters);
        self.check_matched(matches, Some(arguments));
        let valid = self.checked.diagnostics.len() == errors;
        if !valid {
            self.mark_failed(arguments);
        }
        valid
    }

    fn check_matched(&mut self, matches: Vec<Matched<'a, 'b>>, arguments: Option<Node<'a>>) {
        for matched in matches {
            let pending = if let Some(ty) = matched.input.ty() {
                self.contract_input(matched.value, ty, matched.input.origin().map(Token::range))
            } else {
                match self.type_state(matched.value) {
                    TypeState::Open(pending) => Some(pending),
                    _ => None,
                }
            };
            if let Some(pending) = pending {
                self.defer([pending], move |body| {
                    body.check_input(matched, arguments);
                    None
                });
            } else {
                self.check_input(matched, arguments);
            }
        }
    }

    fn check_input(
        &mut self,
        Matched { value, input, .. }: Matched<'a, 'b>,
        arguments: Option<Node<'a>>,
    ) {
        if self.has_failure(value) {
            return;
        }
        let actual = match &input {
            Input::Named(Formal::Builtin(parameter)) => {
                if let TypeState::Later(module) = self.type_state(value) {
                    if let Some(arguments) = arguments {
                        self.leave_to(arguments, module);
                    }
                    return;
                }
                let TypeState::Known(ty) = self.type_state(value) else {
                    return;
                };
                // The pair is judged together by the same rule as `<`.
                if matches!(parameter.kind, super::builtins::Kind::OrderingOperand) {
                    return;
                }
                match self.type_rule(&ty, parameter.kind.takes_tensor(), |base| {
                    parameter.kind.accepts(base)
                }) {
                    super::rules::Rule::Local => None,
                    super::rules::Rule::Refused => Some(ty),
                    super::rules::Rule::Later(module) => {
                        if let Some(arguments) = arguments {
                            self.leave_to(arguments, module);
                        }
                        None
                    }
                }
            }
            _ => {
                let Some(expected) = input.ty() else { return };
                self.type_for_contract(value, expected)
                    .filter(|ty| ty != expected)
            }
        };
        if let Some(actual) = actual {
            let (name, spelling, related) = match &input {
                Input::Named(Formal::Builtin(parameter)) => {
                    (Some(parameter.name), parameter.kind.spelling(), None)
                }
                Input::Named(Formal::Source(parameter)) => (
                    Some(parameter.name.text()),
                    parameter.annotation.text(),
                    Some(parameter.name),
                ),
                Input::Positional(ty, origin) => (None, ty.as_ref(), *origin),
            };
            self.argument_type_error(value, name, spelling, &actual, related);
        }
    }

    pub(super) fn argument_type_error(
        &mut self,
        value: Node<'_>,
        name: Option<&str>,
        expected: &str,
        actual: &str,
        related: Option<Token<'_>>,
    ) {
        let argument =
            name.map_or_else(|| "Argument".to_owned(), |name| format!("Argument {name}"));
        let mut error = Diagnostic::error(
            "M2025",
            format!("{argument} has type {actual}, expected {expected}"),
        )
        .at(Span::new(self.source, value.range()));
        if let Some(related) = related {
            let label = name.map_or_else(
                || format!("Callable declared here; expected {expected}"),
                |name| format!("Parameter {name}: {expected}"),
            );
            error = error.with_related(label, Span::new(self.source, related.range()));
        }
        let error = self.explain_default(error, value, actual, expected);
        self.checked.diagnostics.push(error);
        self.mark_failed(value);
    }

    fn positional_arguments(
        &mut self,
        callee: Node<'a>,
        arguments: Node<'a>,
    ) -> Option<Vec<Matched<'a, 'b>>> {
        let TypeState::Known(callee_type) = self.type_state(callee) else {
            return None;
        };
        self.bind_positional(
            callee.range(),
            arguments,
            &callee_type,
            self.origins.get(&callee.id()).copied(),
        )
    }

    pub(super) fn postfix_arguments(
        &mut self,
        arguments: Node<'a>,
        receiver: &str,
        origin: Option<Token<'a>>,
    ) -> Option<BoundCall<'a, 'b>> {
        if has_syntax_error(arguments, self.syntax_errors) {
            return None;
        }
        let matches = if let Some(signature) = self.flexible_signature(receiver) {
            let parameters: Vec<_> = signature.parameters.iter().map(Formal::Source).collect();
            let name = origin.map_or("this callable", Token::text);
            self.bind_arguments(name, arguments.range(), arguments, &parameters)
        } else {
            self.bind_positional(arguments.range(), arguments, receiver, origin)?
        };
        Some(BoundCall { matches, next: 0 })
    }

    fn bind_positional(
        &mut self,
        place: Range<u32>,
        arguments: Node<'a>,
        receiver: &str,
        origin: Option<Token<'a>>,
    ) -> Option<Vec<Matched<'a, 'b>>> {
        let inputs: Vec<_> = self
            .types
            .callable_inputs(receiver)
            .or_else(|| {
                // Flexible declarations still retain their calling convention in text.
                let (inputs, _) = callable_parts(receiver)?;
                Some(top_level(inputs, ',').map(|ty| ty.trim().into()).collect())
            })?
            .into_iter()
            .map(positional_input)
            .collect();
        if inputs.iter().any(|input| input.starts_with('*')) {
            return None;
        }
        let mut remaining = inputs.into_iter();
        let mut matches = Vec::new();
        let mut malformed = false;
        for node in nodes(arguments) {
            if let Some(label) = words(node)
                .next()
                .filter(|_| node.kind() == NodeKind::Argument)
            {
                self.argument_error(
                    label.range(),
                    format!("Callable type has no argument named {}", label.text()),
                    origin,
                    None,
                );
                malformed = true;
            } else if let Some(input) = remaining.next() {
                matches.push(Matched {
                    site: node,
                    value: node,
                    input: Input::Positional(input, origin),
                });
            } else {
                self.argument_error(
                    node.range(),
                    "Too many arguments for this callable type".into(),
                    origin,
                    None,
                );
                malformed = true;
            }
        }
        if !malformed && remaining.next().is_some() {
            self.argument_error(
                place,
                "Missing required arguments for this callable type".into(),
                origin,
                None,
            );
        }
        Some(matches)
    }

    fn argument_error(
        &mut self,
        primary: Range<u32>,
        message: String,
        declaration: Option<Token<'_>>,
        earlier: Option<Range<u32>>,
    ) {
        let mut error = Diagnostic::error("M2024", message).at(Span::new(self.source, primary));
        if let Some(declaration) = declaration {
            error =
                error.with_related("Declared here", Span::new(self.source, declaration.range()));
        }
        if let Some(earlier) = earlier {
            error = error.with_related("First supplied here", Span::new(self.source, earlier));
        }
        self.checked.diagnostics.push(error);
    }
}

fn positional_input(input: ValueType) -> ValueType {
    if let Some((access, rest)) = input.split_once(' ')
        && matches!(access, "copy" | "read" | "write" | "owned")
        && !rest.starts_with("fn(")
    {
        return rest.into();
    }
    input
}

pub(super) fn callable_result(types: &TypeNames<'_>, ty: &str) -> Option<ValueType> {
    types
        .callable_result(ty)
        .or_else(|| callable_parts(ty).map(|(_, result)| result.into()))
}

/// Separate the inputs and result without cutting through a nested type.
pub(super) fn callable_parts(ty: &str) -> Option<(&str, &str)> {
    let (prefix, signature) = ty.split_once("fn(")?;
    if !matches!(
        prefix,
        "" | "read " | "write " | "owned " | "copy " | "ref "
    ) && !prefix
        .strip_prefix("extern \"")
        .is_some_and(|abi| abi.ends_with("\" "))
    {
        return None;
    }
    let inputs = top_level(signature, ')').next().unwrap_or_default();
    let result = signature
        .get(inputs.len()..)?
        .strip_prefix(')')?
        .trim_start()
        .strip_prefix("->")?
        .trim_start();
    Some((inputs, result))
}

// Retain the original spelling of each part, including any space before a delimiter.
pub(super) fn top_level(mut text: &str, delimiter: char) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let mut depth = 0usize;
        let mut quote = None;
        let mut escaped = false;
        for (offset, ch) in text.char_indices() {
            if let Some(mark) = quote {
                if !escaped && ch == mark {
                    quote = None;
                }
                escaped = !escaped && ch == '\\';
            } else if ch == delimiter && depth == 0 {
                let part = &text[..offset];
                text = &text[offset + ch.len_utf8()..];
                return Some(part);
            } else {
                match ch {
                    '"' | '\'' => quote = Some(ch),
                    '[' | '(' | '{' => depth += 1,
                    ']' | ')' | '}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
        Some(std::mem::take(&mut text))
    })
}
