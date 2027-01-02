//! Define the signatures and access contracts of built-in text, list and slice methods.

use super::{Body, calls::ArgumentExpected, context::Expected, rules::Rule};
use crate::{
    inference::Pending,
    states::TypeState,
    types::{TypeNames, ValueType},
};
use report::{Diagnostic, Span};
use syntax::{Node, Token};

/// Access declared by a built-in method for its receiver or one of its arguments.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Read,
    Write,
    Owned,
}

/// The concrete type, or its relation to the receiver's item type.
#[derive(Clone, Copy)]
enum Ty {
    Text,
    TextList,
    Int,
    Bool,
    Unit,
    Item,
    Items,
    OptionalItem,
    OptionalInt,
    ByteSliceResult,
    ReserveResult,
    Comparator,
}

impl Ty {
    fn resolve(self, types: &TypeNames<'_>, item: Option<ValueType>) -> Option<ValueType> {
        Some(match self {
            Self::Text => ValueType::STR,
            Self::TextList => types.list(ValueType::STR),
            Self::Int => ValueType::I64,
            Self::Bool => ValueType::BOOL,
            Self::Unit => ValueType::UNIT,
            Self::Item => item?,
            Self::Items => types.list(item?),
            Self::OptionalItem => types.optional(item?),
            Self::OptionalInt => types.optional(ValueType::I64),
            Self::ByteSliceResult => {
                types.apply("result", [ValueType::STR, types.named("ConversionError")])
            }
            Self::ReserveResult => {
                types.apply("result", [ValueType::UNIT, types.named("AllocError")])
            }
            Self::Comparator => return None,
        })
    }
}

/// A required parameter that can be supplied by position or by name.
#[derive(Clone, Copy)]
pub(super) struct Parameter {
    pub(super) name: &'static str,
    ty: Ty,
    pub(super) access: Access,
}

/// A receiver's method contract, shared by typing and by the access checker.
#[derive(Clone, Copy)]
pub(super) struct Method {
    pub(super) receiver: Access,
    pub(super) parameters: &'static [Parameter],
    result: Ty,
    sort: bool,
    later: Option<&'static str>,
}

/// A method's supplied values in source evaluation order, after ordinary argument binding.
#[derive(Clone)]
pub(super) struct Call<'a> {
    pub(super) method: Method,
    pub(super) arguments: Vec<(Parameter, Node<'a>)>,
}

const fn read(name: &'static str, ty: Ty) -> Parameter {
    Parameter {
        name,
        ty,
        access: Access::Read,
    }
}

const fn owned(name: &'static str, ty: Ty) -> Parameter {
    Parameter {
        name,
        ty,
        access: Access::Owned,
    }
}

const fn method(receiver: Access, parameters: &'static [Parameter], result: Ty) -> Method {
    Method {
        receiver,
        parameters,
        result,
        sort: false,
        later: None,
    }
}

pub(super) fn lookup(types: &TypeNames<'_>, ty: ValueType, name: &str) -> Option<Method> {
    let family = if types.same(ty, ValueType::STR) {
        "str"
    } else if types.has_head(&ty, "list") {
        "list"
    } else if types.has_head(&ty, "slice") {
        "slice"
    } else {
        return None;
    };
    family_method(family, name)
}

pub(super) fn list_method(name: &str) -> Option<Method> {
    family_method("list", name)
}

fn family_method(family: &str, name: &str) -> Option<Method> {
    use Access::{Read, Write};
    use Ty::*;
    Some(match (family, name) {
        ("str", "starts_with" | "ends_with" | "contains") => {
            method(Read, const { &[read("part", Text)] }, Bool)
        }
        ("str", "find") => method(Read, const { &[read("part", Text)] }, OptionalInt),
        ("str", "byte_slice") => method(
            Read,
            const { &[read("start", Int), read("stop", Int)] },
            ByteSliceResult,
        ),
        ("str", "split") => method(Read, const { &[read("separator", Text)] }, TextList),
        ("str", "lines") => method(Read, &[], TextList),
        ("str", "strip" | "lower" | "upper" | "copy") => method(Read, &[], Text),
        ("str", "replace") => method(
            Read,
            const { &[read("old", Text), read("new", Text)] },
            Text,
        ),
        ("str", "join") => method(Read, const { &[read("parts", TextList)] }, Text),
        ("list", "append") => method(Write, const { &[owned("x", Item)] }, Unit),
        ("list", "insert") => method(
            Write,
            const { &[read("index", Int), owned("x", Item)] },
            Unit,
        ),
        ("list", "pop") => method(Write, &[], OptionalItem),
        ("list", "remove") => method(Write, const { &[read("index", Int)] }, Item),
        ("list", "replace") => method(
            Write,
            const { &[read("index", Int), owned("x", Item)] },
            Item,
        ),
        ("list", "swap") => method(Write, const { &[read("i", Int), read("j", Int)] }, Unit),
        ("list", "extend") => method(Write, const { &[owned("other", Items)] }, Unit),
        ("list", "clear" | "reverse") => method(Write, &[], Unit),
        ("list", "sort") => Method {
            sort: true,
            ..method(Write, &[], Unit)
        },
        ("list", "sort_by") => Method {
            later: Some("M10"),
            ..method(Write, const { &[read("less", Comparator)] }, Unit)
        },
        ("list", "reserve") => method(Write, const { &[read("count", Int)] }, Unit),
        ("list", "try_reserve") => method(Write, const { &[read("count", Int)] }, ReserveResult),
        ("list" | "slice", "copy") => method(Read, &[], Items),
        (_, "is_empty") => method(Read, &[], Bool),
        ("slice", "stride") => method(Read, &[], Int),
        _ => return None,
    })
}

pub(super) fn element(types: &TypeNames<'_>, receiver: ValueType) -> Option<ValueType> {
    types.list_element(&receiver).or_else(|| {
        types
            .applied_part(&receiver, "slice", 0)
            .map(|item| types.without_write(item))
    })
}

impl Parameter {
    pub(super) fn writes_item(self) -> bool {
        matches!(self.ty, Ty::Item) && self.access == Access::Owned
    }

    pub(super) fn context(self, types: &TypeNames<'_>, receiver: ValueType) -> Option<Expected> {
        let item = element(types, receiver).filter(|ty| !types.has_open_part(*ty));
        let mut expected = Expected::literal(self.ty.resolve(types, item)?);
        if matches!(self.ty, Ty::Item) {
            expected.direct = super::context::Direct::Append;
        }
        Some(expected)
    }
}

impl Method {
    pub(super) fn reads_item(self) -> bool {
        matches!(self.result, Ty::Item)
    }
}

impl<'a> Call<'a> {
    /// A valid insertion into an open list gives its item type in evaluation order.
    pub(super) fn supply_evidence(&self, body: &mut Body<'a, '_>, receiver: Pending) {
        if let Some(module) = self.method.later {
            body.inference.list_may_need(receiver, module);
            return;
        }
        for &(parameter, value) in &self.arguments {
            if parameter.access != Access::Owned {
                continue;
            }
            match parameter.ty {
                Ty::Item => body.element_evidence(receiver, value),
                Ty::Items => match body.type_state(value) {
                    TypeState::Known(ty) => {
                        if let Some(item) = body.types.list_element(&ty) {
                            body.constrain_element(receiver, value, Some(item), None);
                        }
                    }
                    TypeState::Open(input) => {
                        body.inference.unify_lists(receiver, input);
                    }
                    TypeState::Later(module) => body.inference.list_may_need(receiver, module),
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// Compare the inputs that already have enough type information to be checked.
    pub(super) fn check_inputs(
        &self,
        body: &mut Body<'a, '_>,
        chain: Node<'a>,
        args: Node<'a>,
        receiver: ValueType,
    ) -> bool {
        let item = element(body.types, receiver).filter(|ty| !body.types.has_open_part(*ty));
        for &(parameter, value) in &self.arguments {
            let Some(expected) = parameter.ty.resolve(body.types, item) else {
                continue;
            };
            if matches!(parameter.ty, Ty::Item) {
                body.settle_read_item(value, &expected);
            }
            body.apply_list_context(value, &expected, None);
            if body.has_failure(value) {
                body.carry_failure(args, value);
            } else if matches!(parameter.ty, Ty::Item) {
                if !body.list_item_argument(chain, value, &expected) {
                    body.carry_failure(args, chain);
                }
            } else if let Some(actual) = body.type_for_contract(value, &expected)
                && !body.types.same(actual, expected)
            {
                let spelling = match parameter.ty {
                    Ty::Int => ArgumentExpected::Source("int"),
                    Ty::Text => ArgumentExpected::Source("str"),
                    Ty::TextList => ArgumentExpected::Source("list[str]"),
                    _ => ArgumentExpected::Type(&expected),
                };
                let cause =
                    body.argument_type_error(value, Some(parameter.name), spelling, &actual, None);
                body.mark_failed(args, cause);
            }
        }
        !body.has_failure(args)
    }

    pub(super) fn result(
        &self,
        body: &mut Body<'a, '_>,
        chain: Node<'a>,
        member: Token<'a>,
        args: Node<'a>,
        receiver: ValueType,
    ) -> Option<ValueType> {
        if let Some(module) = self.method.later {
            body.leave_to(chain, module);
            return None;
        }
        if !self.check_inputs(body, chain, args, receiver) {
            body.carry_failure(chain, args);
            return None;
        }
        let item = element(body.types, receiver);
        if self.method.sort {
            let item = item?;
            // An unresolved element is checked only after it has a type.
            match body.ordering_rule("<", &item, &item) {
                Rule::Local => {}
                Rule::Later(module) => {
                    body.leave_to(chain, module);
                    return None;
                }
                Rule::Refused => {
                    let error = Diagnostic::error(
                        "M2025",
                        format!(
                            "sort needs ordered elements, found {}",
                            body.types.display(&item)
                        ),
                    )
                    .at(Span::new(body.source, member.range()));
                    let cause = body.report_error(error);
                    body.mark_failed(chain, cause);
                    return None;
                }
            }
        }
        self.method.result.resolve(body.types, item)
    }
}
