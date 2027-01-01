//! Recognize scalar conversions and distinguish known failure from a runtime check.

use super::{
    Body, file_function,
    members::{one_scalar, string_literal},
    nodes, words,
};
use crate::states::{CheckResult, Stop};
use crate::{
    conversion::{Mode, literal_cast, needs_mode, value_cast},
    numbers::float_max,
    scalar::{Integer, Known},
    types::{TypeNames, ValueType, builtin_name, integer_layout as integer_type},
};
use report::{Diagnostic, Span};
use syntax::{Node, NodeKind};

/// A direct conversion call, without an extra postfix operation.
pub(crate) struct CastSite<'a> {
    pub(crate) callee: Node<'a>,
    pub(crate) arguments: Node<'a>,
    pub(super) exact: bool,
}

/// The permitted conversion after nominal identity and base types are checked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Identity,
    Number,
    CodePoint,
    TextScalar,
}

pub(crate) fn cast_site(node: Node<'_>) -> Option<CastSite<'_>> {
    let site = cast_prefix(node)?;
    (nodes(node).last()?.id() == site.arguments.id()).then_some(site)
}

fn cast_prefix(node: Node<'_>) -> Option<CastSite<'_>> {
    let mut parts = nodes(node);
    let callee = parts.next().filter(|node| node.kind() == NodeKind::Name)?;
    let next = parts.next()?;
    let exact = next.kind() == NodeKind::Member
        && words(next)
            .next()
            .is_some_and(|word| word.text() == "try_from");
    let arguments = if exact { parts.next()? } else { next };
    (arguments.kind() == NodeKind::Arguments).then_some(CastSite {
        callee,
        arguments,
        exact,
    })
}

impl<'a> Body<'a, '_> {
    pub(super) fn open_conversion_refused(&self, site: &CastSite<'a>, to: ValueType) -> bool {
        let Some(source) = nodes(site.arguments)
            .next()
            .and_then(|value| self.open_list_shape(value))
        else {
            return false;
        };
        let base = self.types.distinct_base(&to).unwrap_or(to);
        !self.types.parts_can_match(source.1, base) && !self.types.parts_can_match(source.1, to)
    }

    pub(super) fn visible_cast(&self, node: Node<'a>) -> Option<(CastSite<'a>, ValueType)> {
        if node.kind() != NodeKind::Chain {
            return None;
        }
        let site = cast_prefix(node)?;
        let name = site.callee.text();
        if self.local(name).is_some() || file_function(self.headers, name) {
            return None;
        }
        let ty = self.types.cast_target(name)?;
        Some((site, ty))
    }

    pub(super) fn check_conversion(
        &mut self,
        result: Option<Node<'a>>,
        site: CastSite<'a>,
        to: ValueType,
        reachable: bool,
    ) -> CheckResult {
        let target = if self.types.is_alias(site.callee.text()) {
            site.callee.text().into()
        } else {
            self.types.display(&to)
        };
        let mut supplied = nodes(site.arguments);
        let argument = match supplied.next() {
            Some(argument) if argument.kind() != NodeKind::Argument => argument,
            _ => {
                return self
                    .cast_error(site.callee, format!("Conversion to {target} needs a value"));
            }
        };
        self.literals.for_conversion(argument);
        let mut from = if let Some((_, shape)) = self.open_list_shape(argument)
            && self.open_conversion_refused(&site, to)
        {
            self.report_list_operands([argument]);
            shape
        } else {
            self.type_state(argument).answer()?
        };
        let mode = if let Some(option) = supplied.next() {
            let mode = words(option)
                .next()
                .filter(|label| label.text() == "mode")
                .and_then(|_| nodes(option).next())
                .filter(|name| name.kind() == NodeKind::Name)
                .and_then(|name| Mode::named(name.text()));
            let Some(mode) = mode.filter(|_| {
                !site.exact && option.kind() == NodeKind::Argument && supplied.next().is_none()
            }) else {
                return self
                    .cast_error(site.callee, format!("Invalid conversion mode for {target}"));
            };
            mode
        } else {
            Mode::Plain
        };
        let base = self.types.distinct_base(&to).unwrap_or(to);
        let to_integer = integer_type(&base).is_some();
        let base_name = builtin_name(&base);
        let to_float = float_max(base_name).is_some();
        let text = string_literal(argument);
        if from == ValueType::STR && to_integer && text.and_then(one_scalar).is_some() {
            from = ValueType::CHAR;
            self.remember(argument, from);
        }
        let distinct_source = self.types.is_distinct(&from);
        let eligibility = self.type_rule(&from, true, |source| {
            conversion_rule(self.types, source, &to, &base).is_some()
        });
        if let super::rules::Rule::Later(module) = eligibility {
            return Err(Stop::Later(module));
        }
        let rule = conversion_rule(self.types, &from, &to, &base);
        let Some(rule) = rule else {
            let via_base = distinct_source && self.types.is_distinct(&to);
            let place = site.callee.range();
            let cause = self.failure_message(
                place.clone(),
                [self.message_type(argument, from)],
                move |body, [from]| {
                    let mut error = Diagnostic::error(
                        "M2013",
                        format!(
                            "Cannot convert {} directly to {target}",
                            body.types.display(&from)
                        ),
                    );
                    if via_base {
                        error = error.with_help("Convert through the base type first.");
                    }
                    body.checked
                        .diagnostics
                        .push(error.at(Span::new(body.source, place)));
                },
            );
            return Err(Stop::Failed(cause));
        };
        if self.types.refinement_base(&to).is_some() {
            return Err(Stop::Later("M6"));
        }
        if site.exact {
            return Ok(self
                .types
                .apply("result", [to, self.types.named("ConversionError")]));
        }
        if (mode == Mode::Wrap && (!to_integer || integer_type(&from).is_none()))
            || (matches!(mode, Mode::Floor | Mode::Ceil | Mode::Truncate) && !to_integer)
            || (mode != Mode::Plain && !matches!(rule, Rule::Number | Rule::Identity))
            || (mode != Mode::Plain && !to_integer && !to_float)
        {
            return self.cast_error(
                site.callee,
                format!(
                    "Conversion mode cannot convert {} to {target}",
                    self.types.display(&from)
                ),
            );
        }
        let literal = self.literals.number(argument);
        let value = self.known_value(argument);
        if rule == Rule::Number
            && mode == Mode::Plain
            && needs_mode(literal, value, builtin_name(&from), base_name)
        {
            return self.cast_error(
                site.callee,
                format!(
                    "Conversion from {} to {target} requires a rounding mode",
                    self.types.display(&from)
                ),
            );
        }
        let checked = match rule {
            Rule::Identity => {
                if let Some(node) = result {
                    self.remember_value(node, value);
                }
                return Ok(to);
            }
            Rule::Number if let Some(literal) = literal => {
                Some(literal_cast(literal, mode, base_name))
            }
            Rule::Number => value.map(|value| value_cast(value, mode, base_name)),
            Rule::CodePoint if let Some(literal) = literal => Some(
                literal
                    .integer_magnitude()
                    .and_then(|n| code_point(Integer::new(n, literal.negative))),
            ),
            Rule::CodePoint => value.map(|value| match value {
                Known::Integer(n) => code_point(n),
                _ => None,
            }),
            Rule::TextScalar => text.map(|text| one_scalar(text).map(known_scalar)),
        };
        if let Some(converted) = checked {
            if reachable && converted.is_none() {
                return self.cast_error(
                    site.callee,
                    format!(
                        "Value is not representable in {target} under this conversion from {}",
                        self.types.display(&from)
                    ),
                );
            }
            if let Some(node) = result {
                self.remember_value(node, converted);
            }
        } else if reachable && !self.types.same(from, base) {
            self.guard_operation(site.callee.range(), to);
        }
        Ok(to)
    }

    fn cast_error(&mut self, callee: Node<'_>, message: String) -> CheckResult {
        let cause = self.report_error(
            Diagnostic::error("M2013", message).at(Span::new(self.source, callee.range())),
        );
        Err(Stop::Failed(cause))
    }
}

fn conversion_rule(
    types: &TypeNames<'_>,
    from: &ValueType,
    to: &ValueType,
    base: &ValueType,
) -> Option<Rule> {
    let integer = integer_type(base).is_some();
    if (types.is_distinct(to) && (types.same(*from, *to) || types.same(*from, *base)))
        || types
            .distinct_base(from)
            .is_some_and(|base| types.same(base, *to))
        || (*from == ValueType::CHAR && *base == ValueType::CHAR)
    {
        Some(Rule::Identity)
    } else if types.is_distinct(from) {
        None
    } else if (numeric(base) && numeric(from)) || (integer && *from == ValueType::CHAR) {
        Some(Rule::Number)
    } else if *base == ValueType::CHAR && integer_type(from).is_some() {
        Some(Rule::CodePoint)
    } else if *base == ValueType::CHAR && *from == ValueType::STR {
        Some(Rule::TextScalar)
    } else {
        None
    }
}

fn numeric(ty: &ValueType) -> bool {
    integer_type(ty).is_some() || float_max(builtin_name(ty)).is_some()
}

fn code_point(value: Integer) -> Option<Known> {
    if value.negative {
        return None;
    }
    u32::try_from(value.magnitude)
        .ok()
        .and_then(char::from_u32)
        .map(known_scalar)
}

pub(super) fn known_scalar(value: char) -> Known {
    Known::Integer(Integer::new(u128::from(u32::from(value)), false))
}
