//! Contracts for the prelude calls checked by the front end.

use super::{
    Body, arithmetic::numeric, calls::ArgumentExpected, collections::generated_item,
    members::sequence_element, nodes, rules::Rule, signatures::Passing, words,
};
use crate::types::{TypeNames, ValueType, integer_layout as integer_type};
use syntax::{Node, NodeKind};

/// The kind of an input the prelude accepts without a source annotation.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Any,
    OrderingOperand,
    Text,
    Bool,
    Integer,
    Numeric,
    Sized,
    Collection,
    Generator,
}

impl Kind {
    pub(super) fn takes_tensor(self) -> bool {
        matches!(
            self,
            Self::Integer | Self::Numeric | Self::Sized | Self::Collection
        )
    }

    pub(super) fn accepts(self, types: &TypeNames<'_>, ty: &ValueType) -> bool {
        match self {
            Self::Any | Self::OrderingOperand => true,
            Self::Text => *ty == ValueType::STR,
            Self::Bool => *ty == ValueType::BOOL,
            Self::Integer => integer_type(ty).is_some(),
            Self::Numeric => numeric(ty),
            Self::Sized => *ty == ValueType::STR || Self::Collection.accepts(types, ty),
            Self::Generator => generated_item(types, ty).is_some(),
            Self::Collection => {
                *ty == ValueType::BYTES
                    || types.application_head(ty).is_some_and(|kind| {
                        matches!(
                            kind.as_ref(),
                            "list"
                                | "slice"
                                | "array"
                                | "buffer"
                                | "tuple"
                                | "dict"
                                | "set"
                                | "vec"
                                | "matrix"
                                | "tensor"
                        )
                    })
            }
        }
    }

    pub(super) fn spelling(self) -> &'static str {
        match self {
            Self::Any | Self::OrderingOperand => "any type",
            Self::Text => "str",
            Self::Bool => "bool",
            Self::Integer => "an integer",
            Self::Numeric => "a number",
            Self::Sized => "text or a collection",
            Self::Collection => "a collection",
            Self::Generator => "a generator",
        }
    }
}

/// A prelude parameter has a name and passing rule, but no source location.
#[derive(Clone, Copy)]
pub(super) struct BuiltinParameter {
    pub(super) name: &'static str,
    pub(super) passing: Passing,
    pub(super) optional: bool,
    pub(super) kind: Kind,
}

const fn required(name: &'static str, kind: Kind) -> BuiltinParameter {
    BuiltinParameter {
        name,
        passing: Passing::Either,
        optional: false,
        kind,
    }
}

const fn positional(name: &'static str, kind: Kind) -> BuiltinParameter {
    BuiltinParameter {
        passing: Passing::PositionalOnly,
        ..required(name, kind)
    }
}

const fn default(name: &'static str, kind: Kind) -> BuiltinParameter {
    BuiltinParameter {
        passing: Passing::NamedOnly,
        optional: true,
        ..required(name, kind)
    }
}

pub(super) const APPEND: &[BuiltinParameter] = &[required("x", Kind::Any)];
const PAIR: &[BuiltinParameter] = &[
    positional("a", Kind::Integer),
    positional("b", Kind::Integer),
];
const TWO_VALUES: &[BuiltinParameter] = &[
    positional("a", Kind::OrderingOperand),
    positional("b", Kind::OrderingOperand),
];
const STATISTIC: &[BuiltinParameter] = &[
    positional("values", Kind::Collection),
    default("axis", Kind::Any),
    default("keepdims", Kind::Bool),
    default("nan_policy", Kind::Any),
    default("accum", Kind::Any),
];

fn prelude(name: &str) -> Option<&'static [BuiltinParameter]> {
    use Kind::*;
    Some(match name {
        "len" => const { &[required("x", Sized)] },
        "byte_len" | "chars" | "graphemes" | "bytes_of" => const { &[required("text", Text)] },
        "panic" => const { &[required("message", Text)] },
        "assert" | "debug_assert" => const { &[required("condition", Bool)] },
        "trunc_div" | "rem" | "ceil_div" => PAIR,
        "is_close" => {
            const {
                &[
                    required("a", Numeric),
                    required("b", Numeric),
                    default("rel", Numeric),
                    default("abs", Numeric),
                ]
            }
        }
        "drop" => const { &[required("x", Any)] },
        "print" => {
            const {
                &[
                    BuiltinParameter {
                        passing: Passing::Variadic,
                        ..required("values", Any)
                    },
                    default("sep", Text),
                    default("end", Text),
                ]
            }
        }
        "sum" => STATISTIC,
        _ => return None,
    })
}

pub(super) fn policy(namespace: &str, name: &str) -> Option<&'static [BuiltinParameter]> {
    Some(match name {
        "add" | "sub" | "mul" | "pow" => PAIR,
        "neg" => const { &[positional("x", Kind::Integer)] },
        "div" | "floor_div" | "mod" | "shl" | "shr" if namespace == "checked" => PAIR,
        _ => return None,
    })
}

pub(super) fn append_argument(args: Node<'_>) -> Option<Node<'_>> {
    let mut supplied = nodes(args);
    let argument = supplied.next()?;
    if supplied.next().is_some()
        || (argument.kind() == NodeKind::Argument
            && !words(argument)
                .next()
                .is_some_and(|name| name.text() == APPEND[0].name))
    {
        return None;
    }
    super::argument_value(argument)
}

impl<'a> Body<'a, '_> {
    pub(super) fn needs_open_prelude_check(&self, chain: Node<'a>) -> bool {
        let Some((_, arguments, parameters)) = self.prelude_contract(chain) else {
            return false;
        };
        let mut positional = parameters
            .iter()
            .filter(|parameter| parameter.passing != Passing::NamedOnly);
        for argument in nodes(arguments) {
            let parameter = if argument.kind() == NodeKind::Argument {
                words(argument).next().and_then(|label| {
                    parameters
                        .iter()
                        .find(|parameter| parameter.name == label.text())
                })
            } else {
                positional.next()
            };
            if parameter.is_none()
                || (argument.kind() == NodeKind::Argument
                    && parameter
                        .is_some_and(|parameter| parameter.passing == Passing::PositionalOnly))
                || parameter.is_some_and(|parameter| {
                    super::argument_value(argument)
                        .and_then(|value| self.open_list_shape(value))
                        .is_some_and(|(_, shape)| !parameter.kind.accepts(self.types, &shape))
                })
            {
                return true;
            }
        }
        false
    }

    fn prelude_contract(
        &self,
        chain: Node<'a>,
    ) -> Option<(syntax::Token<'a>, Node<'a>, &'static [BuiltinParameter])> {
        let mut parts = nodes(chain);
        let callee = parts.next().filter(|node| node.kind() == NodeKind::Name)?;
        let name = words(callee).next()?;
        let first = parts.next()?;
        if first.kind() == NodeKind::Arguments {
            let generator = matches!(name.text(), "sum" | "min" | "max")
                && nodes(first)
                    .next()
                    .and_then(super::argument_value)
                    .and_then(|arg| self.known_or_list_shape(arg))
                    .is_some_and(|ty| generated_item(self.types, &ty).is_some());
            let parameters = if generator {
                const { &[positional("values", Kind::Generator)] }
            } else if matches!(name.text(), "min" | "max") {
                if nodes(first)
                    .filter(|arg| arg.kind() != NodeKind::Argument)
                    .nth(1)
                    .is_some()
                {
                    TWO_VALUES
                } else {
                    STATISTIC
                }
            } else {
                prelude(name.text())?
            };
            Some((name, first, parameters))
        } else if first.kind() == NodeKind::Member
            && matches!(name.text(), "checked" | "wrapping" | "saturating")
        {
            let member = words(first).next()?;
            let args = parts
                .next()
                .filter(|node| node.kind() == NodeKind::Arguments)?;
            Some((member, args, policy(name.text(), member.text())?))
        } else {
            None
        }
    }

    pub(super) fn prelude_arguments(&mut self, chain: Node<'a>) -> bool {
        self.prelude_contract(chain)
            .is_none_or(|(name, args, parameters)| {
                self.check_builtin_arguments(name, args, parameters)
            })
    }

    pub(super) fn extremum(&mut self, chain: Node<'a>, args: Node<'a>) -> Option<ValueType> {
        let mut positional = nodes(args).filter(|arg| arg.kind() != NodeKind::Argument);
        let a = positional.next()?;
        let Some(b) = positional.next() else {
            let ty = self.known_or_list_shape(a)?;
            if self.types.has_head(&ty, "set") {
                self.leave_to(chain, "M8");
                return None;
            }
            let element = sequence_element(self.types, &ty)
                .or_else(|| generated_item(self.types, &ty))
                .or_else(|| (ty == ValueType::BYTES).then_some(ValueType::U8));
            if self.open_list_shape(a).is_some() && element == Some(self.types.open_part()) {
                return None;
            }
            match element
                .as_ref()
                .map(|item| self.ordering_rule("<", item, item))
            {
                Some(Rule::Local) => return element,
                Some(Rule::Later(module)) => self.leave_to(chain, module),
                _ => {
                    self.report_list_operands([a]);
                    let cause = self.argument_type_error(
                        a,
                        Some("values"),
                        ArgumentExpected::Description("a collection of ordered values"),
                        &ty,
                        None,
                    );
                    self.mark_failed(chain, cause);
                }
            }
            return None;
        };
        let peer = self
            .peer_type([a, b])
            .or_else(|| self.known_or_list_shape(a))?;
        let first = self
            .open_list_shape(a)
            .map(|(_, ty)| ty)
            .or_else(|| self.type_with_peer(a, &peer, false))?;
        let actual = self
            .open_list_shape(b)
            .map(|(_, ty)| ty)
            .or_else(|| self.type_with_peer(b, &peer, false))?;
        match self.ordering_rule("<", &first, &actual) {
            Rule::Local if self.types.same(first, actual) => return Some(first),
            Rule::Local => {
                let cause = self.argument_type_error(
                    b,
                    Some("b"),
                    ArgumentExpected::Type(&first),
                    &actual,
                    None,
                );
                self.mark_failed(chain, cause);
            }
            Rule::Later(module) => {
                self.leave_to(chain, module);
                self.hold_peer_literals([a, b], module);
            }
            Rule::Refused => {
                let (argument, name, ty) =
                    if self.ordering_rule("<", &first, &first) == Rule::Refused {
                        (a, "a", &first)
                    } else {
                        (b, "b", &actual)
                    };
                self.report_list_operands([a, b]);
                let cause = self.argument_type_error(
                    argument,
                    Some(name),
                    ArgumentExpected::Description("an ordered value of the same type"),
                    ty,
                    None,
                );
                self.mark_failed(chain, cause);
            }
        }
        None
    }
}
