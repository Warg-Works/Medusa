//! Resolve record fields, collection postfix operations and elementary prelude calls.

use super::{
    Body, Headers, arithmetic::numeric, calls::callable_parts, child, declaration_name, nodes,
    tokens, words,
};
use super::{
    builtins::{APPEND, append_argument, policy},
    context::{Direct, Expected},
    list_element,
};
use crate::types::{TypeNames, ValueType};
use report::{Diagnostic, Span};
use std::collections::{HashMap, hash_map::Entry};
use syntax::{Node, NodeKind, Token, TokenKind};

/// Declared record members, indexed separately from values in local scope.
pub(super) struct Records<'a>(HashMap<&'a str, HashMap<&'a str, Member<'a>>>);

/// The type and declaration location of a record member.
struct Member<'a> {
    ty: Option<ValueType>,
    name: Token<'a>,
}

impl<'a> Records<'a> {
    pub(super) fn has_type(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub(super) fn collect(
        declarations: &[Node<'a>],
        headers: &Headers<'a>,
        types: &TypeNames<'a>,
    ) -> Self {
        let mut records = HashMap::new();
        for &record in declarations {
            if record.kind() != NodeKind::Record {
                continue;
            }
            let Some(name) = declaration_name(record) else {
                continue;
            };
            if headers
                .get(name.text())
                .is_none_or(|header| header.first.range() != name.range())
            {
                continue;
            }
            let mut fields = HashMap::new();
            let mut levels = Vec::new();
            if let Some(suite) = child(record, NodeKind::Suite) {
                levels.push(nodes(suite));
            }
            while let Some(children) = levels.last_mut() {
                match children.next() {
                    Some(member) if member.kind() == NodeKind::Group => {
                        if let Some(suite) = child(member, NodeKind::Suite) {
                            levels.push(nodes(suite));
                        }
                    }
                    Some(member) if member.kind() == NodeKind::Field => {
                        if let Some(name) = words(member).last()
                            && let Entry::Vacant(entry) = fields.entry(name.text())
                        {
                            entry.insert(Member {
                                ty: nodes(member)
                                    .find(|node| node.kind() != NodeKind::Attribute)
                                    .and_then(|annotation| types.annotation(annotation)),
                                name,
                            });
                        }
                    }
                    Some(member) if member.kind() == NodeKind::Function => {
                        if let Some(name) = declaration_name(member) {
                            fields
                                .entry(name.text())
                                .or_insert(Member { ty: None, name });
                        }
                    }
                    Some(_) => {}
                    None => {
                        levels.pop();
                    }
                }
            }
            records.insert(name.text(), fields);
        }
        Self(records)
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn append_context(&self, chain: Node<'_>, arguments: Node<'_>) -> Option<Expected> {
        append_argument(arguments)?;
        let mut parts = nodes(chain).peekable();
        let base = parts.next()?;
        let mut ty = self.expression_type(base)?;
        let mut origin = self
            .local(base.text())
            .and_then(|binding| binding.origin)
            .map(|token| token.range());
        if let Some(&pending) = self.pending.get(&base.id()) {
            origin = self.inference.evidence_place(pending).or(origin);
        }
        while let Some(part) = parts.next() {
            ty = match part.kind() {
                NodeKind::Brackets => self.index_result(&ty, part).ok()??,
                NodeKind::Member => {
                    let name = words(part).next()?;
                    if parts.peek().is_some_and(|node| node.id() == arguments.id()) {
                        return if name.text() == "append" {
                            Some(Expected {
                                ty: list_element(&ty)?.into(),
                                direct: Direct::Append,
                                origin,
                            })
                        } else {
                            None
                        };
                    }
                    self.place_field_type(&ty, name.text())?
                }
                _ => return None,
            };
        }
        None
    }

    pub(super) fn place_field_type(&self, receiver: &str, field: &str) -> Option<ValueType> {
        self.records.0.get(receiver)?.get(field)?.ty.clone()
    }

    pub(super) fn check_postfix(&mut self, node: Node<'a>) -> Option<ValueType> {
        let mut parts = nodes(node).peekable();
        let base = parts.next()?;
        if self.failed.contains(&base.id()) {
            return None;
        }
        if base.kind() == NodeKind::Name && self.visible_policy(base.text()) {
            let member = parts
                .next()
                .filter(|part| part.kind() == NodeKind::Member)?;
            let member = words(member).next()?;
            if policy(base.text(), member.text()).is_none() {
                self.member_error("Arithmetic policy", base.text(), member);
            }
            return None;
        }
        let mut end = base.range().end;
        let mut ty = self.expression_type(base);
        if parts
            .peek()
            .is_some_and(|part| part.kind() == NodeKind::Arguments)
        {
            let args = parts.next()?;
            ty = self.call(base, args, ty);
            end = args.range().end;
        }
        while let Some(part) = parts.next() {
            let receiver = ty?;
            let place = base.range().start..end;
            end = part.range().end;
            ty = match part.kind() {
                NodeKind::Brackets => self.check_index(&receiver, place, part),
                NodeKind::Arguments => callable_result(&receiver).map(ValueType::from),
                NodeKind::Member => {
                    let member = words(part).next()?;
                    let args = parts.next_if(|part| part.kind() == NodeKind::Arguments);
                    end = args.map_or(end, |args| args.range().end);
                    self.member_result(node, &receiver, member, args, parts.peek().is_none())
                }
                _ => None,
            };
        }
        // A postfix operator such as propagation is not a member or call.
        if tokens(node).any(|token| matches!(token.text(), "?" | "??")) {
            None
        } else {
            ty
        }
    }

    fn call(
        &mut self,
        callee: Node<'a>,
        arguments: Node<'a>,
        callee_type: Option<ValueType>,
    ) -> Option<ValueType> {
        if self.failed.contains(&callee.id()) {
            return None;
        }
        if callee.kind() != NodeKind::Name {
            return self.call_value(callee, arguments, callee_type.as_deref()?, None, false);
        }
        let name = callee.text();
        if let Some(binding) = self.local(name) {
            let ty = callee_type?;
            return self.call_value(callee, arguments, &ty, binding.origin, true);
        }
        if self.failed.contains(&arguments.id()) {
            return None;
        }
        if self.records.0.contains_key(name) {
            return Some(name.into());
        }
        if let Some(signature) = self.named_signature(callee) {
            return signature.result.clone();
        }
        if self.headers.contains_key(name) {
            if let Some(ty) = callee_type {
                return self.call_value(
                    callee,
                    arguments,
                    &ty,
                    self.origins.get(&callee.id()).copied(),
                    false,
                );
            }
            return None;
        }
        if matches!(name, "bool" | "str") {
            return self.call_value(callee, arguments, name, None, false);
        }
        if matches!(name, "min" | "max") {
            return self.extremum(arguments);
        }
        let mut supplied = nodes(arguments);
        let input = supplied
            .next()
            .and_then(|value| self.expression_type(value));
        builtin_result(name, input.as_deref(), supplied.next().is_none()).map(ValueType::from)
    }

    fn call_value(
        &mut self,
        callee: Node<'_>,
        arguments: Node<'_>,
        ty: &str,
        origin: Option<Token<'_>>,
        local: bool,
    ) -> Option<ValueType> {
        if let Some(result) = callable_result(ty) {
            return (!self.failed.contains(&arguments.id())).then(|| result.into());
        }
        let name = callee.text();
        let mut diagnostic = Diagnostic::error(
            "M2021",
            format!("Cannot call {name} because its type is {ty}"),
        )
        .at(Span::new(self.source, callee.range()));
        if let Some(origin) = origin {
            let label = if local {
                "Local binding"
            } else {
                "Declared here"
            };
            diagnostic = diagnostic.with_related(label, Span::new(self.source, origin.range()));
        }
        if local && super::builtin(name) {
            diagnostic = diagnostic
                .with_cause(format!("The local binding hides the prelude name {name}."))
                .with_help(format!(
                    "Rename the local binding to call the prelude {name}."
                ));
        }
        self.checked.diagnostics.push(diagnostic);
        None
    }

    fn member_result(
        &mut self,
        chain: Node<'a>,
        receiver: &str,
        member: Token<'a>,
        args: Option<Node<'a>>,
        last: bool,
    ) -> Option<ValueType> {
        let name = member.text();
        if let Some(fields) = self.records.0.get(receiver) {
            if let Some(field) = fields.get(name) {
                if last && args.is_none() {
                    self.origins.insert(chain.id(), field.name);
                }
                return field.ty.clone().and_then(|ty| {
                    if args.is_some() {
                        callable_result(&ty).map(ValueType::from)
                    } else {
                        Some(ty)
                    }
                });
            }
            self.member_error("Type", receiver, member);
            return None;
        }
        if numeric(receiver)
            || matches!(receiver, "char" | "bool" | "unit")
            || callable_parts(receiver).is_some()
            || self.types.is_distinct(receiver)
        {
            self.member_error("Type", receiver, member);
            return None;
        }
        if let Some(names) = library_members(receiver) {
            if !names.split_ascii_whitespace().any(|known| known == name) {
                self.member_error("Type", receiver, member);
                return None;
            }
            if let Some(args) = args {
                if self.failed.contains(&args.id()) {
                    return None;
                }
                return match name {
                    "copy" => self.check_builtin_arguments(member, args, &[]).then(|| {
                        sequence_element(receiver).map_or_else(
                            || receiver.into(),
                            |element| format!("list[{element}]").into(),
                        )
                    }),
                    "is_empty" => Some("bool".into()),
                    "append" => self.list_append(chain, member, args, list_element(receiver)?),
                    _ => None,
                };
            }
        }
        None
    }

    fn list_append(
        &mut self,
        chain: Node<'a>,
        member: Token<'a>,
        args: Node<'a>,
        expected: &str,
    ) -> Option<ValueType> {
        if !self.check_builtin_arguments(member, args, APPEND) {
            return None;
        }
        let value = append_argument(args)?;
        if let Some(actual) = self.type_for_contract(value, expected)
            && actual.as_ref() != expected
        {
            let mut error = Diagnostic::error(
                "M2008",
                format!("Element has type {actual}, expected {expected}"),
            )
            .at(Span::new(self.source, value.range()));
            if let Some(origin) = nodes(chain)
                .next()
                .and_then(|base| self.origins.get(&base.id()))
            {
                error = error
                    .with_related("List declared here", Span::new(self.source, origin.range()));
            }
            self.checked.diagnostics.push(error);
            return None;
        }
        if let Some((base, origin)) = self.constant_append(chain) {
            self.constant_write(base, origin, false, None);
            return None;
        }
        Some("unit".into())
    }

    fn member_error(&mut self, kind: &str, receiver: &str, member: Token<'_>) {
        self.checked.diagnostics.push(
            Diagnostic::error(
                "M2009",
                format!("{kind} {receiver} has no member {}", member.text()),
            )
            .at(Span::new(self.source, member.range())),
        );
    }

    pub(super) fn character_literal(&self, node: Node<'_>) -> Option<ValueType> {
        string_literal(node)
            .and_then(one_scalar)
            .map(|_| "char".into())
    }
}

/// Member names in the standard library; later modules type the rest of their signatures.
fn library_members(receiver: &str) -> Option<&'static str> {
    let family = if receiver.ends_with('?') {
        "option"
    } else {
        receiver
            .split_once('[')
            .map_or(receiver, |(family, _)| family)
    };
    Some(match family {
        "str" => {
            "copy is_empty starts_with ends_with contains find byte_slice split lines strip lower upper replace join"
        }
        "list" => {
            "copy is_empty append insert pop remove replace swap extend clear reverse sort sort_by reserve try_reserve"
        }
        "dict" => "copy is_empty insert remove keys values items clear",
        "set" => "copy is_empty add remove union intersection difference clear",
        "array" | "tuple" | "bytes" => "copy is_empty",
        "slice" => "copy stride",
        "buffer" => "copy is_empty filled uninit",
        "uninit_buffer" => "put into_initialized try_into_initialized",
        "option" => "is_some is_none unwrap ok_or map",
        "result" => "is_ok is_err unwrap ok map map_err",
        "shared" | "weak" => "share upgrade",
        "tensor" => "shape rank reshape reshape_copy transpose copy item to_list",
        "ptr" => "null is_null offset put take drop_value move_from",
        "atomic" => "load store fetch_add fetch_sub fetch_and fetch_or fetch_xor compare_exchange",
        "mutex" => "lock try_lock",
        "rwlock" => "read write",
        "cell" => "get replace try_borrow try_borrow_write",
        _ => return None,
    })
}

pub(super) fn string_literal(mut node: Node<'_>) -> Option<&str> {
    while node.kind() == NodeKind::Paren {
        node = nodes(node).next()?;
    }
    (node.kind() == NodeKind::Literal)
        .then(|| tokens(node).next())
        .flatten()
        .filter(|token| token.kind() == TokenKind::String)
        .map(Token::text)
}

pub(super) fn one_scalar(text: &str) -> Option<char> {
    let (text, raw) = text
        .strip_prefix('r')
        .map_or((text, false), |text| (text, true));
    let quote = text.as_bytes().first()?;
    let marks = if text
        .as_bytes()
        .iter()
        .take(3)
        .filter(|mark| *mark == quote)
        .count()
        == 3
    {
        3
    } else {
        1
    };
    let body = text.get(marks..text.len().checked_sub(marks)?)?;
    if !raw && let Some(escaped) = body.strip_prefix('\\') {
        return match escaped {
            "n" => Some('\n'),
            "r" => Some('\r'),
            "t" => Some('\t'),
            "\\" => Some('\\'),
            "'" => Some('\''),
            "\"" => Some('"'),
            _ => {
                let digits = escaped.strip_prefix("u{")?.strip_suffix('}')?;
                if digits.is_empty() {
                    return None;
                }
                let digits = digits.trim_start_matches('0');
                let scalar = if digits.is_empty() {
                    0
                } else {
                    u32::from_str_radix(digits, 16).ok()?
                };
                char::from_u32(scalar)
            }
        };
    }
    let mut scalars = body.chars();
    let scalar = scalars.next()?;
    scalars.next().is_none().then_some(scalar)
}

/// The result of a callable type, after its balanced parameter list.
fn callable_result(ty: &str) -> Option<&str> {
    callable_parts(ty).map(|(_, result)| result)
}

pub(super) fn sequence_element(ty: &str) -> Option<&str> {
    let (kind, args) = ty.split_once('[')?;
    let args = args.strip_suffix(']')?;
    match kind {
        "list" | "buffer" | "slice" => Some(args),
        "array" => {
            let mut depth = 0;
            for (index, character) in args.char_indices() {
                match character {
                    '[' | '(' => depth += 1,
                    ']' | ')' => depth -= 1,
                    ',' if depth == 0 => return Some(args[..index].trim_end()),
                    _ => {}
                }
            }
            None
        }
        _ => None,
    }
}

fn builtin_result<'a>(name: &str, input: Option<&'a str>, one_argument: bool) -> Option<&'a str> {
    match name {
        "len" | "byte_len" | "numel" | "sizeof" | "alignof" => Some("i64"),
        "print" | "assert" | "debug_assert" | "panic" | "drop" => Some("unit"),
        "is_close" => Some("bool"),
        "chars" => Some("list[char]"),
        "graphemes" => Some("list[str]"),
        "bytes_of" => Some("slice[u8]"),
        "sum" if one_argument => match sequence_element(input?)? {
            "i8" | "i16" | "i32" | "i64" => Some("i64"),
            "u8" | "u16" | "u32" | "u64" => Some("u64"),
            "f8e4m3fn" | "f8e5m2" | "f16" | "bf16" | "f32" => Some("f32"),
            ty @ ("i128" | "u128" | "f64") => Some(ty),
            _ => None,
        },
        _ => None,
    }
}
