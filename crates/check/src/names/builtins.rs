//! Contracts for the prelude calls checked by the front end.

use super::{Body, arithmetic::numeric, nodes, signatures::Passing, words};
use crate::numbers::integer_type;
use syntax::{Node, NodeKind};

/// The kind of an input the prelude accepts without a source annotation.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Any,
    Text,
    Bool,
    Integer,
    Numeric,
    Sized,
    Collection,
}

impl Kind {
    pub(super) fn accepts(self, ty: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Text => ty == "str",
            Self::Bool => ty == "bool",
            Self::Integer => integer_type(ty).is_some(),
            Self::Numeric => numeric(ty),
            Self::Sized => ty == "str" || Self::Collection.accepts(ty),
            Self::Collection => {
                ty == "bytes"
                    || ty.split_once('[').is_some_and(|(kind, _)| {
                        matches!(
                            kind,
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
            Self::Any => "any type",
            Self::Text => "str",
            Self::Bool => "bool",
            Self::Integer => "an integer",
            Self::Numeric => "a number",
            Self::Sized => "text or a collection",
            Self::Collection => "a collection",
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
        "sum" => {
            const {
                &[
                    positional("values", Collection),
                    default("axis", Any),
                    default("keepdims", Bool),
                    default("nan_policy", Any),
                    default("accum", Any),
                ]
            }
        }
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
    pub(super) fn prelude_arguments(&mut self, chain: Node<'a>) -> bool {
        let check = || {
            let mut parts = nodes(chain);
            let callee = parts.next().filter(|node| node.kind() == NodeKind::Name)?;
            let name = words(callee).next()?;
            if self.local(name.text()).is_some() || self.headers.contains_key(name.text()) {
                return None;
            }
            let first = parts.next()?;
            if first.kind() == NodeKind::Arguments {
                Some((name, first, prelude(name.text())?))
            } else if first.kind() == NodeKind::Member && self.visible_policy(name.text()) {
                let member = words(first).next()?;
                let args = parts
                    .next()
                    .filter(|node| node.kind() == NodeKind::Arguments)?;
                Some((member, args, policy(name.text(), member.text())?))
            } else {
                None
            }
        };
        check().is_none_or(|(name, args, parameters)| {
            self.check_builtin_arguments(name, args, parameters)
        })
    }
}
