//! Match call arguments to a declaration without changing evaluation order.

use super::{
    Body, nodes,
    signatures::{Passing, Signature},
    words,
};
use crate::has_syntax_error;
use report::{Diagnostic, Span};
use std::{collections::HashMap, ops::Range};
use syntax::{Node, NodeKind, Token};

impl<'a, 'b> Body<'a, 'b> {
    pub(super) fn direct_call(
        &self,
        chain: Node<'a>,
        arguments: Node<'_>,
    ) -> Option<(Node<'a>, &'b Signature<'a>)> {
        let mut parts = nodes(chain);
        let callee = parts.next()?;
        (parts.next()?.id() == arguments.id())
            .then(|| self.named_signature(callee))
            .flatten()
            .map(|signature| (callee, signature))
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

    pub(super) fn bind_arguments(
        &mut self,
        callee: Node<'a>,
        arguments: Node<'a>,
        signature: &Signature<'a>,
    ) -> Vec<(Node<'a>, usize)> {
        if has_syntax_error(arguments, self.syntax_errors) {
            return Vec::new();
        }
        let parameters = &signature.parameters;
        let by_name: HashMap<_, _> = parameters
            .iter()
            .enumerate()
            .map(|(i, parameter)| (parameter.name.text(), i))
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
                match index.map(|index| &parameters[index]) {
                    Some(parameter)
                        if matches!(parameter.passing, Passing::Either | Passing::NamedOnly) =>
                    {
                        index
                    }
                    parameter => {
                        let message = match parameter.map(|parameter| parameter.passing) {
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
                            parameter.map(|parameter| parameter.name),
                            None,
                        );
                        None
                    }
                }
            } else {
                match parameters.get(positional) {
                    Some(parameter) if parameter.passing == Passing::NamedOnly => {
                        self.argument_error(
                            value.range(),
                            format!(
                                "Parameter {} must be supplied by name",
                                parameter.name.text()
                            ),
                            Some(parameter.name),
                            None,
                        );
                        None
                    }
                    Some(parameter) => {
                        let index = positional;
                        if parameter.passing != Passing::Variadic {
                            positional += 1;
                        }
                        Some(index)
                    }
                    None => {
                        self.argument_error(
                            value.range(),
                            format!("Too many positional arguments for {}", callee.text()),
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
                && parameters[index].passing != Passing::Variadic
            {
                self.argument_error(
                    place,
                    format!(
                        "Argument {} is supplied more than once",
                        parameters[index].name.text()
                    ),
                    None,
                    Some(earlier.clone()),
                );
                malformed = true;
            } else {
                first_supply[index].get_or_insert(place);
                matches.push((value, index));
            }
        }
        if !malformed {
            for (parameter, supplied) in parameters.iter().zip(first_supply) {
                if supplied.is_none()
                    && parameter.default.is_none()
                    && parameter.passing != Passing::Variadic
                {
                    self.argument_error(
                        callee.range(),
                        format!("Missing required argument {}", parameter.name.text()),
                        Some(parameter.name),
                        None,
                    );
                }
            }
        }
        matches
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
