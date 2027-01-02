//! Resolve record fields, collection postfix operations and elementary prelude calls.

use super::{
    Body, Headers, NonValueName,
    arithmetic::numeric,
    callable_origins::CallableValue,
    calls::{ArgumentExpected, callable_result},
    child, declaration_name, nodes, tokens, words,
};
use super::{builtins::policy, methods, rules::Rule};
use crate::states::{CheckResult, Failure, Stop, TypeState};
use crate::types::{RuleParts, TypeNames, ValueType, integer_layout};
use report::{Diagnostic, Span};
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::ops::Range;
use syntax::{Node, NodeKind, Token, TokenKind};

/// Declared record members, indexed separately from values in local scope.
pub(super) struct Records<'a>(HashMap<ValueType, Record<'a>>);

/// Local fields and the inheritance that can supply more fields.
struct Record<'a> {
    fields: HashMap<&'a str, Member<'a>>,
    bases: Vec<ValueType>,
    selective: bool,
    component: bool,
    destructor: Option<Range<u32>>,
}

/// Only an unambiguous inherited field can be checked before M6.
enum MemberLookup<'m, 'a> {
    Found(&'m Member<'a>),
    Later,
    Missing,
}

/// The type and declaration location of a record member.
struct Member<'a> {
    ty: Option<ValueType>,
    name: Token<'a>,
    method: bool,
}

impl<'a> Records<'a> {
    pub(super) fn has_type(&self, ty: &ValueType) -> bool {
        self.0.contains_key(ty)
    }

    pub(super) fn is_record(&self, ty: &ValueType) -> bool {
        self.0.get(ty).is_some_and(|record| !record.component)
    }

    pub(super) fn destructor(&self, ty: ValueType) -> Option<Range<u32>> {
        self.0.get(&ty)?.destructor.clone()
    }

    /// Locally declared record fields, in the constructor's positional order.
    pub(super) fn constructor_fields(&self, ty: ValueType) -> Option<Vec<Token<'a>>> {
        let record = self.0.get(&ty)?;
        if record.component || record.selective || !record.bases.is_empty() {
            return None;
        }
        let mut fields: Vec<_> = record
            .fields
            .values()
            .filter(|field| !field.method)
            .map(|field| field.name)
            .collect();
        fields.sort_unstable_by_key(|field| field.range().start);
        Some(fields)
    }

    /// The fields of a record that can be cleaned up in parts, in declaration order.
    pub(super) fn cleanup_fields(&self, ty: ValueType) -> Option<Vec<(String, ValueType)>> {
        let root = self.0.get(&ty)?;
        if root.destructor.is_some() || root.selective {
            return None;
        }
        let mut work = vec![ty];
        let mut seen = HashSet::new();
        let mut visited = HashSet::new();
        let mut fields = Vec::new();
        while let Some(ty) = work.pop() {
            if !visited.insert(ty) {
                continue;
            }
            let Some(record) = self.0.get(&ty) else {
                continue;
            };
            let mut local: Vec<_> = record
                .fields
                .values()
                .filter(|field| !field.method)
                .collect();
            local.sort_unstable_by_key(|field| field.name.range().start);
            fields.extend(
                local
                    .into_iter()
                    .filter(|field| seen.insert(field.name.text())),
            );
            work.extend(record.bases.iter().rev().copied());
        }
        fields
            .into_iter()
            .map(|field| Some((format!(".{}", field.name.text()), field.ty?)))
            .collect()
    }

    pub(super) fn copy_fields(&self, ty: &ValueType) -> Option<Vec<ValueType>> {
        let record = self.0.get(ty)?;
        if record.component || record.selective {
            return None;
        }
        let mut fields = record.bases.clone();
        for field in record.fields.values().filter(|field| !field.method) {
            fields.push(field.ty?);
        }
        Some(fields)
    }

    pub(super) fn has_method(&self, ty: &ValueType, name: &str) -> bool {
        self.field(ty, name).is_some_and(|member| member.method)
    }

    fn field(&self, ty: &ValueType, name: &str) -> Option<&Member<'a>> {
        match self.lookup(ty, name) {
            MemberLookup::Found(field) => Some(field),
            _ => None,
        }
    }

    fn lookup(&self, ty: &ValueType, name: &str) -> MemberLookup<'_, 'a> {
        let Some(root) = self.0.get(ty) else {
            return MemberLookup::Missing;
        };
        if let Some(field) = root.fields.get(name) {
            return MemberLookup::Found(field);
        }
        let mut found = None;
        let mut pending = vec![root];
        let mut seen = HashSet::from([ty]);
        while let Some(record) = pending.pop() {
            if record.selective {
                return MemberLookup::Later;
            }
            for base in &record.bases {
                if !seen.insert(base) {
                    continue;
                }
                let Some(parent) = self.0.get(base) else {
                    return MemberLookup::Later;
                };
                if let Some(field) = parent.fields.get(name) {
                    if found.replace(field).is_some() {
                        return MemberLookup::Later;
                    }
                } else {
                    pending.push(parent);
                }
            }
        }
        found.map_or(MemberLookup::Missing, MemberLookup::Found)
    }

    pub(super) fn inherits(&self, ty: &ValueType, base: &ValueType) -> bool {
        if !self.has_type(base) || !self.has_type(ty) {
            return false;
        }
        let mut pending = vec![ty];
        let mut seen = HashSet::new();
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            if let Some(record) = self.0.get(ty) {
                for parent in &record.bases {
                    if parent == base {
                        return true;
                    }
                    pending.push(parent);
                }
            }
        }
        false
    }

    pub(super) fn collect(
        declarations: &[Node<'a>],
        headers: &Headers<'a>,
        types: &TypeNames<'a>,
        syntax_errors: &[u32],
    ) -> Self {
        let mut records = HashMap::new();
        for &record in declarations {
            if !matches!(record.kind(), NodeKind::Record | NodeKind::Component) {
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
            let mut destructor = None;
            let mut selective = false;
            let bases = if record.kind() == NodeKind::Record {
                nodes(record)
                    .filter(|node| {
                        !matches!(
                            node.kind(),
                            NodeKind::Suite
                                | NodeKind::Generics
                                | NodeKind::Attribute
                                | NodeKind::Modifier
                        )
                    })
                    .filter_map(|base| types.annotation(base))
                    .collect()
            } else {
                Vec::new()
            };
            let type_parameters: HashSet<_> = child(record, NodeKind::Generics)
                .into_iter()
                .flat_map(nodes)
                .filter_map(|parameter| words(parameter).next().map(Token::text))
                .collect();
            let mut levels = Vec::new();
            if let Some(suite) = child(record, NodeKind::Suite) {
                levels.push(nodes(suite));
            }
            while let Some(children) = levels.last_mut() {
                match children.next() {
                    Some(member) if member.kind() == NodeKind::Group => {
                        if let Some(suite) = child(member, NodeKind::Suite) {
                            if nodes(suite).next().is_none()
                                && crate::has_syntax_error(member, syntax_errors)
                                && let Some(name) = words(member).next()
                            {
                                fields.entry(name.text()).or_insert(Member {
                                    ty: None,
                                    name,
                                    method: false,
                                });
                            }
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
                                    .filter(|_| {
                                        super::value_name(name.text()) != super::ValueName::Invalid
                                    })
                                    .filter(|&annotation| {
                                        types.known_annotation(annotation, |name| {
                                            name == "Self" || type_parameters.contains(name)
                                        })
                                    })
                                    .and_then(|annotation| types.annotation(annotation)),
                                name,
                                method: false,
                            });
                        }
                    }
                    Some(member) if member.kind() == NodeKind::Function => {
                        if let Some(name) = declaration_name(member) {
                            if record.kind() == NodeKind::Component
                                && name.text() == "drop"
                                && let Some(keyword) =
                                    words(member).find(|word| word.text() == "fn")
                            {
                                destructor = Some(keyword.range().start..name.range().end);
                            }
                            fields.entry(name.text()).or_insert(Member {
                                ty: None,
                                name,
                                method: true,
                            });
                        }
                    }
                    Some(member)
                        if matches!(member.kind(), NodeKind::Include | NodeKind::Rename) =>
                    {
                        selective = true;
                    }
                    Some(_) => {}
                    None => {
                        levels.pop();
                    }
                }
            }
            records.insert(
                types.named(name.text()),
                Record {
                    fields,
                    bases,
                    selective,
                    component: record.kind() == NodeKind::Component,
                    destructor,
                },
            );
        }
        Self(records)
    }
}

/// The checked prefix of a chain, ready to supply context to its next link.
#[derive(Clone)]
pub(super) struct Postfix<'a> {
    chain: Node<'a>,
    base: Node<'a>,
    previous: Option<Node<'a>>,
    member: Option<Token<'a>>,
    method_call: Option<methods::Call<'a>>,
    ty: Option<ValueType>,
    pending: Option<crate::inference::Pending>,
    projected: Option<crate::inference::Pending>,
    constant: Option<super::writes::ConstantPlace<'a>>,
    origin: Option<Token<'a>>,
    callable: Option<CallableValue>,
    direct: bool,
    type_arguments: bool,
    failed: bool,
    end: u32,
    propagation: Option<u32>,
}

/// A link's receiver span and the name lookup facts fixed at the source site.
struct Link<'a> {
    part: Node<'a>,
    place: Range<u32>,
    direct: bool,
    prelude: bool,
    local: Option<Token<'a>>,
    reachable: bool,
}

impl<'a> Postfix<'a> {
    pub(super) fn new(chain: Node<'a>) -> Option<Self> {
        let base = nodes(chain).next()?;
        Some(Self {
            chain,
            base,
            previous: None,
            member: None,
            method_call: None,
            ty: None,
            pending: None,
            projected: None,
            constant: None,
            origin: None,
            callable: None,
            direct: true,
            type_arguments: false,
            failed: false,
            end: base.range().end,
            propagation: tokens(chain)
                .find(|token| matches!(token.text(), "?" | "??"))
                .map(|token| token.range().start),
        })
    }

    pub(super) fn next(
        &mut self,
        body: &mut Body<'a, '_>,
        child: Option<Node<'a>>,
        reachable: bool,
    ) {
        let Some(part) = std::mem::replace(&mut self.previous, child) else {
            return;
        };
        if part.id() == self.base.id() {
            (self.ty, self.pending) = match body.type_state(part) {
                TypeState::Known(ty) => (Some(ty), None),
                TypeState::Open(pending) => (None, Some(pending)),
                _ => (None, None),
            };
            self.projected = body.inference_input(part);
            self.constant = body.constant_place(part);
            self.origin = body.origins.get(&part.id()).copied();
            self.callable = body.callable_origins.at(part);
            self.failed = body.has_failure(part);
            return;
        }
        if let Some(pending) = self.pending {
            self.failed |= body.inference.failed(pending);
            if let Some(ty) = body.inference.known(pending) {
                self.ty = Some(ty);
                self.pending = None;
            }
        }
        if self.failed
            || self
                .propagation
                .is_some_and(|stop| stop <= part.range().start)
        {
            self.ty = None;
            self.pending = None;
            return;
        }
        if self.direct
            && part.kind() == NodeKind::Brackets
            && child.is_some_and(|next| next.kind() == NodeKind::Arguments)
            && self.base.kind() == NodeKind::Name
            && body.local(self.base.text()).is_none()
            && !body.headers.contains_key(self.base.text())
        {
            let name = self.base.text();
            if body.has_failure(part) {
                self.failed = true;
                self.pending = None;
                self.ty = None;
                return;
            }
            if matches!(name, "sizeof" | "alignof") {
                body.reject(
                    part,
                    Diagnostic::error(
                        "M2024",
                        format!("Write {name}(Type): the type goes into the parentheses"),
                    )
                    .at(Span::new(body.source, part.range())),
                );
                self.failed = true;
                return;
            }
            if super::explicit_type_prelude(name) {
                self.end = part.range().end;
                return;
            }
        }
        if self.direct
            && part.kind() == NodeKind::Brackets
            && matches!(body.type_state(part), TypeState::NoValue)
            && self.base.kind() == NodeKind::Name
            && body.non_value_name(self.base.text()) == Some(NonValueName::Type)
        {
            self.type_arguments = true;
            self.end = part.range().end;
            return;
        }
        if part.kind() == NodeKind::Member
            && child.is_some_and(|child| child.kind() == NodeKind::Arguments)
        {
            self.member = words(part).next();
            return;
        }
        if part.kind() == NodeKind::Arguments
            && let Some(place) = self.constant_list_write(body)
        {
            let cause = if let Some(cause) = body.failure(part) {
                if let Some(input) = place.pending {
                    body.inference.report_type_error(input);
                }
                cause
            } else {
                body.constant_write(place, false, None)
            };
            self.failed = true;
            body.mark_failed(self.chain, cause);
            self.member = None;
            self.pending = None;
            self.ty = None;
            return;
        }
        let direct = std::mem::replace(&mut self.direct, false);
        let link = Link {
            part,
            place: self.base.range().start..self.end,
            direct,
            prelude: direct
                && self.base.kind() == NodeKind::Name
                && body.local(self.base.text()).is_none()
                && !body.headers.contains_key(self.base.text()),
            local: direct
                .then(|| body.local(self.base.text())?.origin)
                .flatten(),
            reachable,
        };
        self.end = part.range().end;
        if part.kind() == NodeKind::Arguments {
            self.prepare_method(body, part);
            if let Some(call) = &self.method_call {
                body.access.methods.insert(part.id(), call.method.receiver);
            }
        }
        if matches!(part.kind(), NodeKind::Brackets | NodeKind::Member) {
            let receiver = self
                .ty
                .map(TypeState::Known)
                .or_else(|| self.pending.map(TypeState::Open));
            if let Some(receiver) = receiver {
                body.access.indices.insert(part.id(), receiver);
            }
        }
        if matches!(part.kind(), NodeKind::Arguments | NodeKind::Brackets) {
            body.graph_entry(super::flow::GraphEntry::AfterPostfix {
                site: part.id(),
                block: body.block,
            });
        }
        let last = child.is_none();
        let values: Vec<_> = match part.kind() {
            NodeKind::Arguments => nodes(part).filter_map(super::argument_value).collect(),
            NodeKind::Brackets => super::indexing::index_values(part).collect(),
            _ => Vec::new(),
        };
        if direct
            && part.kind() == NodeKind::Arguments
            && let Some((site, ty)) = body.visible_cast(self.chain)
            && site.arguments.id() == part.id()
        {
            self.convert(body, site, ty, values, last, reachable);
        } else if !body.has_failure(part) && !body.has_failure(self.chain) {
            self.complete_link(body, link, values);
        } else {
            self.pending = None;
            self.ty = None;
        }
        self.failed = body.has_failure(part) || body.has_failure(self.chain);
        if part.kind() == NodeKind::Arguments {
            // A call produces a new value, not another path to this constant.
            self.constant = None;
        }
    }

    fn constant_list_write(&self, body: &Body<'a, '_>) -> Option<super::writes::ConstantPlace<'a>> {
        let place = self.constant?;
        let name = self.member?.text();
        let receiver = self.receiver_shape(body);
        if let Some(ty) = receiver.filter(|ty| !body.types.same(*ty, body.types.open_part())) {
            body.types.list_element(&ty)?;
        } else {
            // An indexed element of an open constant list may not have a type yet.
            self.pending?;
            if !body.inference.is_open_list(place.pending?) {
                return None;
            }
        }
        (methods::list_method(name)?.receiver == methods::Access::Write).then_some(place)
    }

    fn receiver_shape(&self, body: &Body<'a, '_>) -> Option<ValueType> {
        self.ty
            .or_else(|| body.inference.partial_type(self.pending?))
    }

    fn prepare_method(&mut self, body: &mut Body<'a, '_>, args: Node<'a>) {
        let Some(shape) = self.receiver_shape(body) else {
            return;
        };
        if !body.has_failure(args)
            && let Some(call) = &self.method_call
        {
            call.check_inputs(body, self.chain, args, shape);
        }
        if body.has_failure(args)
            && (self.method_call.is_some()
                || self.member.is_some()
                    && library_family(body.types, &shape, library_members)
                        .flatten()
                        .is_some())
        {
            if let Some(input) = self.pending {
                body.inference.report_type_error(input);
            }
            body.report_list_operands(nodes(args).filter_map(super::argument_value));
            body.carry_failure(self.chain, args);
            return;
        }
        let Some(call) = &self.method_call else {
            return;
        };
        if let Some(input) = self
            .pending
            .filter(|&input| body.inference.is_open_list(input))
        {
            call.supply_evidence(body, input);
            if let Some(cause) = body.inference.failure(input) {
                body.mark_failed(self.chain, cause);
            }
            self.ty = body.inference.known(input);
            self.pending = self.ty.is_none().then_some(input);
        }
    }

    fn convert(
        &mut self,
        body: &mut Body<'a, '_>,
        site: super::casts::CastSite<'a>,
        ty: ValueType,
        values: Vec<Node<'a>>,
        last: bool,
        reachable: bool,
    ) {
        self.member = None;
        let recovering = last && !site.exact && self.propagation.is_none();
        if recovering {
            body.conversions.insert(self.chain.id(), ty);
        }
        let inputs = body.open_inputs(values);
        let result = last.then_some(self.chain);
        let chain = self.chain;
        let arguments = site.arguments;
        self.pending = None;
        if inputs.is_empty() || body.open_conversion_refused(&site, ty) {
            let answer = body.check_conversion(result, site, ty, reachable);
            self.ty = answer.ok();
            if let Err(stop) = answer {
                body.states.set(chain, TypeState::checked(Err(stop)));
                if matches!(stop, Stop::Later(_)) {
                    body.states.set(arguments, TypeState::checked(Err(stop)));
                }
            }
        } else {
            let output = body.defer(inputs, move |body| {
                let answer = body.check_conversion(result, site, ty, reachable);
                if let Err(stop @ Stop::Later(_)) = answer {
                    body.states.set(arguments, TypeState::checked(Err(stop)));
                }
                answer
            });
            self.ty = None;
            self.pending = Some(output);
        }
    }

    fn complete_link(&mut self, body: &mut Body<'a, '_>, link: Link<'a>, values: Vec<Node<'a>>) {
        let receiver = self.pending.take();
        let projected = self.projected.take();
        if link.part.kind() == NodeKind::Brackets
            && let Some(input) =
                receiver
                    .or(projected)
                    .or_else(|| match body.states.at(self.base) {
                        TypeState::Open(input) if link.direct => Some(input),
                        _ => None,
                    })
            && let Some((item, guard)) = body.project_open_index(input, link.part)
        {
            let place = link.part.range();
            self.ty = None;
            match item {
                TypeState::Open(part) => {
                    self.projected = Some(part);
                    if let Some(ty) = body.inference.known(part) {
                        self.ty = Some(ty);
                        if guard && link.reachable {
                            body.guard_operation(place, ty);
                        }
                    } else {
                        self.pending = Some(part);
                        if guard && link.reachable {
                            body.defer_effect([part], move |body| {
                                if let Some(ty) = body.inference.known(part) {
                                    body.guard_operation(place, ty);
                                }
                            });
                        }
                    }
                }
                TypeState::Known(ty) => {
                    if guard && link.reachable {
                        body.guard_operation(place, ty);
                    }
                    self.ty = Some(ty);
                }
                TypeState::Later(module) => body.leave_to(self.chain, module),
                TypeState::Failed(cause) => body.states.set(self.chain, TypeState::Failed(cause)),
                _ => return,
            }
            return;
        }
        if let Some(module) = self.later_call(body, &link) {
            for &value in &values {
                body.hint_list_input(value, module);
            }
            if self.member.is_some() && body.types.qualified_module(self.base.text()).is_some()
                || link.prelude && matches!(self.base.text(), "Some" | "None" | "Ok" | "Err")
            {
                body.leave_to(self.chain, module);
                self.ty = None;
                return;
            }
        }
        if link.prelude
            && self.member.is_none()
            && link.part.kind() == NodeKind::Arguments
            && matches!(self.base.text(), "min" | "max")
            && values.len() == 2
            && body.defer_optional_peers(self.chain, values.iter().copied())
        {
            if !body.prelude_arguments(self.chain) {
                body.carry_failure(self.chain, link.part);
            }
            self.ty = None;
            return;
        }
        let member = self.member.or_else(|| {
            (link.part.kind() == NodeKind::Member)
                .then(|| words(link.part).next())
                .flatten()
        });
        // Reject a missing member of a known form, not of an item without any type yet.
        if let Some(input) = receiver
            && let Some(shape) = body.inference.partial_type(input)
            && (member.is_some_and(|member| !library_has_member(body.types, &shape, member.text()))
                || member.is_none() && link.part.kind() == NodeKind::Arguments)
        {
            body.inference.report_type_error(input);
            // The mistake can be in a part of the base, which then asks for no type either.
            body.report_list_operands([self.base]);
            let ty = super::deferred::MessageType::at(shape, Some(input));
            let (name, place, origin, local) = if link.direct {
                (
                    self.base.text(),
                    self.base.range(),
                    link.local.or(self.origin),
                    link.local.is_some(),
                )
            } else {
                ("the result", link.part.range(), self.origin, false)
            };
            let cause = body.failure_message(self.chain.range(), [ty], move |body, [ty]| {
                if let Some(member) = member {
                    body.member_error("Type", &body.types.display(&ty), member);
                } else {
                    body.not_callable(name, place, &ty, origin, local);
                }
            });
            body.mark_failed(self.chain, cause);
            self.ty = None;
            return;
        }
        if link.part.kind() == NodeKind::Arguments
            && let Some(ty) = self.ty
            && let Some(member) = member
            && !body.records.has_type(&ty)
            && body.rejects_builtin_member(&ty, member.text())
        {
            // The receiver has already ruled this member out; its arguments
            // do not need an item type to explain the failure.
            self.ty = body
                .run_value_check(self.chain, |body| self.check_link(body, link))
                .ok();
            return;
        }
        if let Some(input) = receiver
            && matches!(
                body.inference.collection_kind(input),
                Some(
                    crate::inference::OpenItems::Set | crate::inference::OpenItems::Dictionary(..)
                )
            )
            && let Some(member) = member
            && !matches!(member.text(), "copy" | "is_empty")
            && let Some(shape) = body.inference.partial_type(input)
            && library_has_member(body.types, &shape, member.text())
        {
            body.inference.list_may_need(input, "M11");
            body.leave_to(self.chain, "M11");
            self.ty = None;
            return;
        }
        if link.prelude
            && link.part.kind() == NodeKind::Arguments
            && !body.open_inputs(values.iter().copied()).is_empty()
            && body.needs_open_prelude_check(self.chain)
            && !body.prelude_arguments(self.chain)
        {
            body.carry_failure(self.chain, link.part);
            self.ty = None;
            return;
        }
        if link.prelude
            && self.member.is_none()
            && link.part.kind() == NodeKind::Arguments
            && self.base.text() == "len"
            && let [value] = values.as_slice()
            && let TypeState::Open(input) = body.type_state(*value)
            && body.inference.has_length(input)
        {
            self.ty = if body.prelude_arguments(self.chain) {
                Some(ValueType::I64)
            } else {
                body.carry_failure(self.chain, link.part);
                None
            };
            return;
        }
        if link.part.kind() == NodeKind::Arguments
            && let Some(input) = receiver
            && let Some(member) = self.member
        {
            if member.text() == "copy"
                && nodes(link.part).next().is_none()
                && !crate::has_syntax_error(link.part, body.syntax_errors)
                && let Some(reader) = body.inference.list_reader(input)
            {
                self.pending = Some(reader);
                self.member = None;
                self.ty = None;
                self.callable = None;
                return;
            }
            if self
                .method_call
                .as_ref()
                .is_some_and(|call| call.method.reads_item())
                && values
                    .iter()
                    .all(|&value| matches!(body.type_state(value), TypeState::Known(_)))
                && let Some(item) = body.inference.read_element(input)
            {
                self.pending = Some(item);
                self.member = None;
                self.method_call = None;
                self.ty = None;
                self.callable = None;
                return;
            }
        }
        if link.prelude
            && self.member.is_none()
            && link.part.kind() == NodeKind::Arguments
            && values
                .iter()
                .any(|&value| body.open_list_shape(value).is_some())
            && matches!(self.base.text(), "min" | "max" | "sum")
        {
            if matches!(self.base.text(), "min" | "max") {
                body.extremum(self.chain, link.part);
            } else {
                body.reject_open_sum(self.chain, link.part);
            }
            if body.has_failure(self.chain) {
                self.ty = None;
                return;
            }
        }
        if link.part.kind() == NodeKind::Brackets
            && let [index] = values.as_slice()
            && super::indexing::as_range(*index).is_none()
            && let Some(key) = self
                .ty
                .and_then(|ty| body.types.dictionary_parts(&ty))
                .map(|(key, _)| key)
                .or_else(|| match body.inference.shape(receiver?) {
                    Some(crate::inference::Shape::Dict(key, _, true)) => Some(*key),
                    _ => None,
                })
        {
            body.apply_list_context(*index, &key, None);
        }
        let inputs: Vec<_> = receiver
            .into_iter()
            .chain(body.open_inputs([link.part]))
            .chain(
                values
                    .iter()
                    .copied()
                    .filter(|_| {
                        link.part.kind() == NodeKind::Brackets
                            || (link.prelude
                                && body.non_value_name(self.base.text())
                                    != Some(NonValueName::Type))
                            || self.member.is_some()
                    })
                    .filter_map(|value| match body.type_state(value) {
                        TypeState::Open(pending) => {
                            let incompatible_index = link.part.kind() == NodeKind::Brackets
                                && self.ty.is_some_and(|ty| {
                                    body.open_index_refused(ty, link.part, value)
                                });
                            (!incompatible_index).then_some(pending)
                        }
                        _ => None,
                    }),
            )
            .collect();
        if inputs.is_empty() {
            let copied = (link.part.kind() == NodeKind::Arguments
                && member.is_some_and(|member| member.text() == "copy"))
                || link.part.kind() == NodeKind::Brackets
                    && nodes(link.part)
                        .next()
                        .and_then(super::indexing::as_range)
                        .is_some();
            self.ty = body
                .run_value_check(self.chain, |body| self.check_link(body, link))
                .ok();
            if copied
                && self.ty.is_some()
                && let Some(input) = receiver.or(projected)
                && body.inference.read_element(input).is_some()
            {
                self.projected = Some(input);
            }
            return;
        }
        let open_slice = receiver.is_some_and(|input| {
            matches!(
                body.inference.shape(input),
                Some(crate::inference::Shape::Slice(..))
            )
        });
        if let Some(input) = receiver
            && let Some(element) = body.inference.element(input).or_else(|| {
                open_slice
                    .then(|| body.inference.read_element(input))
                    .flatten()
            })
            && link.part.kind() == NodeKind::Brackets
            && inputs.len() == 1
        {
            let open = body.types.open_part();
            let receiver = if open_slice {
                body.types.apply("slice", [open])
            } else {
                body.types.list(open)
            };
            let kind =
                body.check_index(self.chain, &receiver, link.place.clone(), link.part, false);
            if kind == Some(open) {
                // An ordinary index does not supply evidence unless it reads a derived list.
                if link.reachable {
                    let site = link.part.range();
                    body.defer_effect([element], move |body| {
                        if let Some(ty) = body.inference.known(element) {
                            body.guard_operation(site, ty);
                        }
                    });
                }
                self.pending = Some(element);
                self.ty = None;
                return;
            }
            if kind.is_some_and(|ty| body.types.has_head(&ty, "slice"))
                && let Some(slice) = body.open_slice(input, link.part, link.reachable)
            {
                self.pending = Some(slice);
                self.ty = None;
                return;
            }
            if body.has_failure(self.chain) {
                self.ty = None;
                return;
            }
        }
        for value in values {
            body.literals.hold(value);
        }
        // The next link can read what an element of an open list already is.
        let element = receiver
            .filter(|_| body.is_one_element(link.part))
            .and_then(|input| body.inference.partial_type(input))
            .and_then(|ty| body.types.list_element(&ty));
        let mut prefix = self.clone();
        let output = body.defer(inputs, move |body| {
            body.run_value_check(prefix.chain, |body| {
                if let Some(receiver) = receiver {
                    prefix.ty = body.inference.known(receiver);
                    if link.part.kind() == NodeKind::Arguments {
                        if let Some(place) = prefix.constant_list_write(body) {
                            prefix.bind(body, link.part);
                            let cause = body
                                .failure(link.part)
                                .unwrap_or_else(|| body.constant_write(place, false, None));
                            body.mark_failed(prefix.chain, cause);
                            return None;
                        }
                        prefix.bind_late(body, link.part);
                        if body.has_failure(link.part) {
                            body.carry_failure(prefix.chain, link.part);
                            return None;
                        }
                    }
                }
                prefix.check_link(body, link)
            })
        });
        if let Some(element) = element {
            let shape = crate::inference::Shape::Value(TypeState::Known(element));
            body.inference.remember_shape(output, shape);
        }
        self.pending = Some(output);
        self.member = None;
        self.method_call = None;
        self.ty = None;
        self.callable = None;
    }

    fn later_call(&self, body: &Body<'a, '_>, link: &Link<'a>) -> Option<&'static str> {
        if link.part.kind() != NodeKind::Arguments || self.base.kind() != NodeKind::Name {
            return None;
        }
        let name = self.base.text();
        if body.local(name).is_some() {
            return None;
        }
        if self.member.is_some() {
            return body.types.qualified_module(name);
        }
        if !link.direct {
            return None;
        }
        if link.prelude && matches!(name, "Some" | "None" | "Ok" | "Err")
            || body
                .types
                .type_named(name)
                .is_some_and(|ty| body.records.has_type(&ty))
        {
            return Some("M6");
        }
        let header = body.headers.get(name)?;
        if header
            .overloads
            .as_ref()
            .is_some_and(|overloads| overloads.len() > 1)
        {
            Some("M10")
        } else if body
            .named_signature(self.base)
            .is_some_and(|signature| signature.generic)
        {
            Some("M7")
        } else {
            header.later
        }
    }

    fn bind_late(&self, body: &mut Body<'a, '_>, args: Node<'a>) {
        let Some(receiver) = self.ty else {
            return;
        };
        let (ty, callable, origin) = if let Some(member) = self.member {
            let Some(field) = body.records.field(&receiver, member.text()) else {
                return;
            };
            let Some(ty) = field.ty else { return };
            (ty, None, Some(field.name))
        } else {
            (receiver, self.callable, None)
        };
        if let Some(call) = body.postfix_arguments(args, &ty, callable, origin) {
            body.check_late_arguments(args, call);
        }
    }

    fn check_link(
        &mut self,
        body: &mut Body<'a, '_>,
        Link {
            part,
            place,
            direct,
            prelude,
            local,
            reachable,
        }: Link<'a>,
    ) -> Option<ValueType> {
        let member = self.member.take();
        let method_call = self.method_call.take();
        let callable = self.callable.take();
        if prelude
            && super::builtin(self.base.text())
            && body.non_value_name(self.base.text()).is_none()
            && let Some(name) = member.or_else(|| {
                (part.kind() == NodeKind::Member)
                    .then(|| words(part).next())
                    .flatten()
            })
        {
            let cause = body.member_error("Function", self.base.text(), name);
            body.mark_failed(self.chain, cause);
            return None;
        }
        if prelude
            && self.base.text() == "memory"
            && let Some(name) = member.or_else(|| {
                (part.kind() == NodeKind::Member)
                    .then(|| words(part).next())
                    .flatten()
            })
        {
            if name.text() == "overlaps" {
                let module = if part.kind() == NodeKind::Arguments {
                    "M11"
                } else {
                    "M10"
                };
                body.leave_to(self.chain, module);
            } else {
                let cause = body.member_error("Module", "memory", name);
                body.mark_failed(self.chain, cause);
            }
            return None;
        }
        if direct
            && member.is_none()
            && part.kind() == NodeKind::Arguments
            && self.base.kind() == NodeKind::Name
            && body.non_value_name(self.base.text()) == Some(NonValueName::Type)
        {
            return match body.call_named_type(self.base, self.type_arguments) {
                Ok(ty) => Some(ty),
                Err(Stop::Later(module)) => {
                    body.leave_to(self.chain, module);
                    None
                }
                Err(stop) => {
                    body.report_list_operands(nodes(part).filter_map(super::argument_value));
                    body.states.set(self.chain, TypeState::checked(Err(stop)));
                    None
                }
            };
        }
        if self.base.kind() == NodeKind::Name && body.local(self.base.text()).is_none() {
            if let Some(module) = body
                .headers
                .get(self.base.text())
                .and_then(|header| header.later)
            {
                body.leave_to(self.chain, module);
                return None;
            }
            if let Some(module) = body.types.qualified_module(self.base.text())
                && (member.is_some() || part.kind() == NodeKind::Member)
            {
                body.leave_to(self.chain, module);
                return None;
            }
        }
        if let TypeState::Later(module) = body.first_later([self.chain, self.base]) {
            body.leave_to(self.chain, module);
            return None;
        }
        if prelude && matches!(self.base.text(), "tensor" | "vec" | "matrix") {
            body.leave_to(self.chain, "M12");
            return None;
        }
        if self.ty.is_none()
            && prelude
            && !super::builtin_type_name(self.base.text())
            && part.kind() == NodeKind::Brackets
        {
            let cause = body.index_error(
                place.clone(),
                format!("Cannot index the prelude function {}", self.base.text()),
            );
            body.mark_failed(self.chain, cause);
            return None;
        }
        if prelude && part.kind() == NodeKind::Arguments {
            if !body.prelude_arguments(self.chain) {
                body.carry_failure(self.chain, part);
                return None;
            }
            if let TypeState::Later(module) = body.type_state(part) {
                if matches!(self.base.text(), "min" | "max") {
                    body.hold_peer_literals(nodes(part).filter_map(super::argument_value), module);
                }
                body.leave_to(self.chain, module);
                return None;
            }
            if let Some(ty) = body
                .arithmetic_policy(self.chain)
                .or_else(|| body.named_division(self.chain, reachable))
            {
                return Some(ty);
            }
            if member.is_none() {
                return body.call_prelude(self.chain, self.base, part);
            }
        }
        if direct && member.is_none() && part.kind() == NodeKind::Arguments {
            if self
                .ty
                .as_ref()
                .is_some_and(|receiver| body.defer_callable(self.chain, receiver))
            {
                return None;
            }
            if let Some(local) = local {
                return body.call_value(
                    self.chain,
                    self.base,
                    part,
                    self.ty.as_ref()?,
                    Some(local),
                    true,
                );
            }
            return body.call(self.chain, self.base, part, self.ty.take());
        }
        if let Some(member) = member.or_else(|| {
            (part.kind() == NodeKind::Member)
                .then(|| words(part).next())
                .flatten()
        }) {
            if prelude && matches!(self.base.text(), "checked" | "wrapping" | "saturating") {
                if policy(self.base.text(), member.text()).is_none() {
                    let cause = body.member_error("Arithmetic policy", self.base.text(), member);
                    body.mark_failed(self.chain, cause);
                } else {
                    body.leave_to(self.chain, "M10");
                }
                return None;
            }
            let Some(receiver) = self.ty.as_ref() else {
                body.leave_type_member(self.chain, self.base, member);
                return None;
            };
            let args = (part.kind() == NodeKind::Arguments).then_some(part);
            if let Some(field) = body.records.field(receiver, member.text()) {
                self.origin = Some(field.name);
            }
            return body.member_result(self.chain, receiver, member, args, method_call);
        }
        let receiver = self.ty.as_ref()?;
        match part.kind() {
            NodeKind::Brackets => {
                let result = body.check_index(self.chain, receiver, place, part, reachable);
                if result.is_some_and(|ty| callable_result(body.types, &ty).is_some()) {
                    self.callable = body.indexed_callable(callable, part);
                }
                result
            }
            NodeKind::Arguments => {
                if body.defer_callable(self.chain, receiver) {
                    return None;
                }
                if let Some(result) = callable_result(body.types, receiver) {
                    (!body.has_failure(part)).then_some(result)
                } else {
                    let cause =
                        body.not_callable("the result", part.range(), receiver, self.origin, false);
                    body.mark_failed(self.chain, cause);
                    None
                }
            }
            _ => None,
        }
    }

    pub(super) fn bind<'b>(
        &mut self,
        body: &mut Body<'a, 'b>,
        arguments: Node<'a>,
    ) -> Option<super::calls::BoundCall<'a, 'b>> {
        if self.failed
            || self
                .propagation
                .is_some_and(|stop| stop <= arguments.range().start)
        {
            return None;
        }
        if let Some(member) = self.member {
            let receiver = if self.constant_list_write(body).is_some() {
                // Bind the arguments without letting a forbidden write settle the list.
                Some(body.types.list(body.types.open_part()))
            } else {
                self.receiver_shape(body)
            };
            if let Some(receiver) = receiver
                && let Some(method) = methods::lookup(body.types, receiver, member.text())
            {
                let (call, context) = body.bind_method(
                    member,
                    arguments,
                    method,
                    receiver,
                    self.origin.map(Token::range),
                    if self.constant_list_write(body).is_some() {
                        None
                    } else {
                        self.pending.or(self.projected)
                    },
                );
                self.method_call = Some(call);
                return Some(context);
            }
            let field = body.records.field(self.ty.as_ref()?, member.text())?;
            let ty = field.ty?;
            return body.postfix_arguments(arguments, &ty, None, Some(field.name));
        }
        if self.direct {
            return body.direct_call(self.chain, arguments);
        }
        body.postfix_arguments(arguments, self.ty.as_ref()?, self.callable, None)
    }

    pub(super) fn result(self, body: &mut Body<'a, '_>) -> Option<ValueType> {
        if self.propagation.is_some() {
            if !self.failed {
                body.leave_to(self.chain, "M6");
            }
            return None;
        }
        if let Some(origin) = self.origin {
            body.origins.insert(self.chain.id(), origin);
        }
        body.callable_origins.save(self.chain, self.callable);
        if let Some(pending) = self.pending {
            body.remember_pending(self.chain, pending);
        }
        if let Some(input) = self.projected {
            body.inference.alias(self.chain.range(), input);
        }
        self.ty
    }
}

impl<'a> Body<'a, '_> {
    /// Whether the link is brackets with one integer in them, which reads one item of a list.
    fn is_one_element(&self, part: Node<'a>) -> bool {
        let mut indices = nodes(part);
        part.kind() == NodeKind::Brackets
            && indices.next().is_some_and(|index| {
                super::indexing::as_range(index).is_none()
                    && matches!(self.type_state(index), TypeState::Known(ty) if integer_layout(&ty).is_some())
            })
            && indices.next().is_none()
    }

    fn defer_callable(&mut self, chain: Node<'a>, receiver: &ValueType) -> bool {
        if self.types.has_packed_inputs(*receiver) {
            self.leave_to(chain, "M7");
            return true;
        }
        if let Rule::Later(module) =
            self.receiver_rule(receiver, |base| callable_result(self.types, base).is_some())
        {
            self.leave_to(chain, module);
            true
        } else {
            false
        }
    }

    /// The later module that types this value or decides what its type allows.
    fn deciding_module(&self, value: Node<'_>) -> Option<&'static str> {
        match self.type_state(value) {
            TypeState::Later(module) => Some(module),
            TypeState::Known(ty) => match self.type_rule(&ty, true, |_| true) {
                Rule::Later(module) => Some(module),
                _ => None,
            },
            _ => None,
        }
    }

    /// A member after the name of a scalar, alias or library type comes with a
    /// later module.
    fn leave_type_member(&mut self, chain: Node<'_>, base: Node<'_>, member: Token<'_>) {
        let name = base.text();
        if base.kind() != NodeKind::Name || self.local(name).is_some() {
            return;
        }
        let Some(ty) = self.types.type_named(name) else {
            return;
        };
        let module = if ty == ValueType::STR && member.text() == "join" {
            "M10"
        } else {
            match self.receiver_rule(&ty, |_| true) {
                Rule::Later(module) => module,
                _ => library_module(self.types, &ty),
            }
        };
        self.leave_to(chain, module);
    }

    pub(super) fn place_field_type(&self, receiver: &ValueType, field: &str) -> Option<ValueType> {
        self.records.field(receiver, field)?.ty
    }

    fn call(
        &mut self,
        chain: Node<'a>,
        callee: Node<'a>,
        arguments: Node<'a>,
        callee_type: Option<ValueType>,
    ) -> Option<ValueType> {
        if self.has_failure(callee) {
            return None;
        }
        if callee.kind() != NodeKind::Name {
            return self.call_value(
                chain,
                callee,
                arguments,
                callee_type.as_ref()?,
                self.origins.get(&callee.id()).copied(),
                false,
            );
        }
        let name = callee.text();
        if let Some(binding) = self.local(name) {
            let ty = callee_type?;
            return self.call_value(chain, callee, arguments, &ty, binding.origin, true);
        }
        if self.has_failure(arguments) {
            return None;
        }
        if let Some(signature) = self.named_signature(callee) {
            if signature.generic {
                self.leave_to(chain, "M7");
                return None;
            }
            return signature.result;
        }
        if let Some(header) = self.headers.get(name) {
            if header
                .overloads
                .as_ref()
                .is_some_and(|overloads| overloads.len() > 1)
            {
                self.leave_to(chain, "M10");
                return None;
            }
            if let Some(ty) = callee_type {
                return self.call_value(
                    chain,
                    callee,
                    arguments,
                    &ty,
                    self.origins.get(&callee.id()).copied(),
                    false,
                );
            }
            return None;
        }
        self.call_prelude(chain, callee, arguments)
    }

    fn call_prelude(
        &mut self,
        chain: Node<'a>,
        callee: Node<'a>,
        arguments: Node<'a>,
    ) -> Option<ValueType> {
        if self.has_failure(arguments) {
            return None;
        }
        let name = callee.text();
        if matches!(name, "global_id" | "barrier" | "workgroup_array") {
            self.leave_to(chain, "M20");
            return None;
        }
        if let Some(module) = match name {
            "map" | "parse" => Some("M8"),
            "get" | "box" | "pin" | "split_at_mut" | "try_borrow_regions" | "memory" => Some("M11"),
            "replace_fields" | "project" | "typeof" | "bitcast" => Some("M6"),
            _ => None,
        } {
            self.leave_to(chain, module);
            return None;
        }
        if matches!(name, "linspace" | "fma" | "broadcast_to" | "eq_elements") {
            self.leave_to(chain, "M12");
            return None;
        }
        let axis = nodes(arguments).any(|arg| {
            arg.kind() == NodeKind::Argument
                && words(arg)
                    .next()
                    .is_some_and(|label| label.text() == "axis")
        });
        if matches!(
            name,
            "mean"
                | "median"
                | "variance"
                | "std"
                | "try_sum"
                | "try_mean"
                | "try_median"
                | "try_min"
                | "try_max"
                | "try_variance"
                | "try_std"
        ) || (axis && matches!(name, "sum" | "min" | "max"))
        {
            let module = if axis {
                Some("M12")
            } else {
                nodes(arguments)
                    .filter_map(super::argument_value)
                    .find_map(|value| self.deciding_module(value))
            };
            self.leave_to(chain, module.unwrap_or("M8"));
            return None;
        }
        if matches!(name, "Some" | "None" | "Ok" | "Err") {
            self.leave_to(chain, "M6");
            return None;
        }
        if matches!(name, "min" | "max") {
            return self.extremum(chain, arguments);
        }
        let mut supplied = nodes(arguments).filter_map(super::argument_value);
        let first = supplied.next();
        let input = first.and_then(|value| match self.type_state(value) {
            TypeState::Known(ty) => Some(ty),
            _ => None,
        });
        let single = supplied.next().is_none();
        let result = builtin_result(self.types, name, input.as_ref(), single);
        if name == "sum"
            && single
            && result.is_none()
            && let (Some(value), Some(ty)) = (first, input)
        {
            if self.types.has_head(&ty, "set") {
                self.leave_to(chain, "M8");
            } else {
                self.sum_input_error(chain, value, ty);
            }
        }
        result
    }

    fn reject_open_sum(&mut self, chain: Node<'a>, args: Node<'a>) {
        let mut supplied = nodes(args);
        if let Some(value) = supplied
            .next()
            .filter(|value| value.kind() != NodeKind::Argument)
            && supplied.next().is_none()
            && let Some((_, ty)) = self.open_list_shape(value)
            && !self.types.has_head(&ty, "set")
            && sequence_element(self.types, &ty)
                .or_else(|| super::collections::generated_item(self.types, &ty))
                .is_none_or(|element| element != self.types.open_part())
            && builtin_result(self.types, "sum", Some(&ty), true).is_none()
        {
            self.report_list_operands([value]);
            self.sum_input_error(chain, value, ty);
        }
    }

    fn sum_input_error(&mut self, chain: Node<'a>, value: Node<'a>, ty: ValueType) {
        let cause = self.argument_type_error(
            value,
            Some("values"),
            ArgumentExpected::Description("a collection of numbers"),
            &ty,
            None,
        );
        self.mark_failed(chain, cause);
    }

    fn call_named_type(&mut self, callee: Node<'a>, applied: bool) -> CheckResult {
        let name = callee.text();
        if self
            .local(name)
            .is_some_and(|binding| binding.kind == super::BindingKind::TypeParameter)
        {
            return Err(Stop::Later("M7"));
        }
        let ty = self.types.type_named(name).ok_or(Stop::Missing)?;
        let head = self.types.root_name(&ty, true);
        let family = if self.types.is_option(&ty) {
            "option"
        } else {
            head.as_deref().unwrap_or("")
        };
        if self.types.is_generic_declaration(family) {
            return Err(Stop::Later("M7"));
        }
        if let Some(module) = match family {
            "set" | "cell" | "shared" | "weak" => Some("M11"),
            "atomic" | "mutex" | "rwlock" => Some("M14"),
            "ptr" => Some("M7"),
            "vec" | "matrix" | "tensor" => Some("M12"),
            _ => None,
        } {
            return Err(Stop::Later(module));
        }
        let help = if let Some(variant) = self.types.first_variant(family) {
            Some(format!("Name a variant, such as {name}.{variant}."))
        } else if self.types.is_trait_name(family) {
            Some(format!("Call a type that implements {name}."))
        } else if let Some(help) = constructor_help(family) {
            Some(help.to_owned())
        } else if applied {
            return Err(Stop::Later("M7"));
        } else if self.records.has_type(&ty) {
            return Ok(ty);
        } else {
            None
        };
        let mut error = Diagnostic::error(
            "M2021",
            format!("Cannot call {name} because it is a type without a constructor"),
        )
        .at(Span::new(self.source, callee.range()));
        if let Some(help) = help {
            error = error.with_help(help);
        }
        Err(Stop::Failed(self.report_error(error)))
    }

    fn call_value(
        &mut self,
        chain: Node<'_>,
        callee: Node<'_>,
        arguments: Node<'_>,
        ty: &ValueType,
        origin: Option<Token<'_>>,
        local: bool,
    ) -> Option<ValueType> {
        if let Some(result) = callable_result(self.types, ty) {
            if self.has_failure(arguments) {
                self.carry_failure(chain, arguments);
            }
            return (!self.has_failure(arguments)).then_some(result);
        }
        let cause = self.not_callable(callee.text(), callee.range(), ty, origin, local);
        self.mark_failed(chain, cause);
        None
    }

    fn not_callable(
        &mut self,
        name: &str,
        place: Range<u32>,
        ty: &ValueType,
        origin: Option<Token<'_>>,
        local: bool,
    ) -> Failure {
        let mut diagnostic = Diagnostic::error(
            "M2021",
            format!(
                "Cannot call {name} because its type is {}",
                self.types.display(ty)
            ),
        )
        .at(Span::new(self.source, place));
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
        self.report_error(diagnostic)
    }

    fn member_result(
        &mut self,
        chain: Node<'a>,
        receiver: &ValueType,
        member: Token<'a>,
        args: Option<Node<'a>>,
        method_call: Option<methods::Call<'a>>,
    ) -> Option<ValueType> {
        let name = member.text();
        if self.types.is_declared_application(receiver) {
            self.leave_to(chain, "M7");
            return None;
        }
        if name == "copy" && (self.records.has_type(receiver) || self.types.is_enum(receiver)) {
            self.leave_to(chain, "M6");
            return None;
        }
        if self.types.is_enum(receiver) {
            let cause = self.member_error("Type", &self.types.display(receiver), member);
            self.mark_failed(chain, cause);
            return None;
        }
        if self.types.is_option(receiver) && library_has_member(self.types, receiver, name) {
            self.leave_to(chain, "M6");
            return None;
        }
        if self.types.implements(receiver, &self.types.named(name)) {
            self.leave_to(chain, "M10");
            return None;
        }
        match self.receiver_rule(receiver, |base| {
            library_has_member(self.types, base, name)
                || !matches!(self.records.lookup(base, name), MemberLookup::Missing)
        }) {
            Rule::Later(module) => {
                self.leave_to(chain, module);
                return None;
            }
            Rule::Refused if self.type_view(receiver).wrapper.is_some() => {
                let cause = self.member_error("Type", &self.types.display(receiver), member);
                self.mark_failed(chain, cause);
                return None;
            }
            _ => {}
        }
        match self.records.lookup(receiver, name) {
            MemberLookup::Found(field) => {
                let Some(ty) = field.ty else {
                    if field.method {
                        self.leave_to(chain, "M6");
                    } else {
                        self.mark_failed(chain, Failure::Declaration);
                    }
                    return None;
                };
                let Some(args) = args else { return Some(ty) };
                if let Some(result) = callable_result(self.types, &ty) {
                    return (!self.has_failure(args)).then_some(result);
                }
                let cause =
                    self.not_callable(member.text(), args.range(), &ty, Some(field.name), false);
                self.mark_failed(chain, cause);
                return None;
            }
            MemberLookup::Later => {
                self.leave_to(chain, "M6");
                return None;
            }
            MemberLookup::Missing if self.records.has_type(receiver) => {
                let cause = self.member_error("Type", &self.types.display(receiver), member);
                self.mark_failed(chain, cause);
                return None;
            }
            MemberLookup::Missing => {}
        }
        if self.rejects_builtin_member(receiver, name) {
            let cause = self.member_error("Type", &self.types.display(receiver), member);
            self.mark_failed(chain, cause);
            return None;
        }
        if let Some(method) = methods::lookup(self.types, *receiver, name) {
            let Some(args) = args else {
                self.leave_to(chain, library_module(self.types, receiver));
                return None;
            };
            let call = method_call.unwrap_or_else(|| {
                self.bind_method(member, args, method, *receiver, None, None)
                    .0
            });
            if self.has_failure(args) {
                self.carry_failure(chain, args);
                return None;
            }
            return call.result(self, chain, member, args, *receiver);
        }
        if library_family(self.types, receiver, library_members)
            .flatten()
            .is_some()
        {
            if let Some(args) = args {
                if self.has_failure(args) {
                    return None;
                }
                return match name {
                    "copy" => self.check_builtin_arguments(member, args, &[]).then(|| {
                        sequence_element(self.types, receiver)
                            .map_or(*receiver, |element| self.types.list(element))
                    }),
                    "is_empty" => self
                        .check_builtin_arguments(member, args, &[])
                        .then_some(ValueType::BOOL),
                    _ => {
                        self.leave_to(chain, library_module(self.types, receiver));
                        None
                    }
                };
            }
            self.leave_to(chain, library_module(self.types, receiver));
        }
        None
    }

    fn rejects_builtin_member(&self, receiver: &ValueType, name: &str) -> bool {
        numeric(receiver)
            || matches!(
                *receiver,
                ValueType::CHAR | ValueType::BOOL | ValueType::UNIT
            )
            || callable_result(self.types, receiver).is_some()
            || self.types.is_distinct(receiver)
            || library_family(self.types, receiver, library_members)
                .flatten()
                .is_some()
                && !library_has_member(self.types, receiver, name)
    }

    pub(super) fn list_item_argument(
        &mut self,
        chain: Node<'a>,
        value: Node<'a>,
        expected: &ValueType,
    ) -> bool {
        if let Some(actual) = self.type_for_contract(value, expected)
            && !self.types.same(actual, *expected)
        {
            let origin = nodes(chain)
                .next()
                .and_then(|base| self.origins.get(&base.id()).copied());
            let evidence = self.inference.receiver_place(value.range());
            let expected = *expected;
            let cause = self.failure_message(
                chain.range(),
                [self.message_type(value, actual)],
                move |body, [actual]| {
                    let mut error = Diagnostic::error(
                        "M2008",
                        format!(
                            "Element has type {}, expected {}",
                            body.types.display(&actual),
                            body.types.display(&expected)
                        ),
                    )
                    .at(Span::new(body.source, value.range()));
                    if let Some(evidence) = evidence {
                        error = error.with_related(
                            "Element type inferred here",
                            Span::new(body.source, evidence),
                        );
                    } else if let Some(origin) = origin {
                        error = error.with_related(
                            "List declared here",
                            Span::new(body.source, origin.range()),
                        );
                    }
                    body.checked.diagnostics.push(error);
                },
            );
            self.mark_failed(chain, cause);
            return false;
        }
        true
    }

    /// A list takes exactly one type, so appending an item that was only read from an
    /// open list, such as `z[0]`, settles that list (D-46).
    pub(super) fn settle_read_item(&mut self, value: Node<'a>, expected: &ValueType) {
        // An option, a union, a refined type and `dyn` take other types too.
        if matches!(self.types.rule_parts(expected), RuleParts::Plain)
            && self.types.refinement_base(expected).is_none()
            && let TypeState::Open(pending) = self.type_state(value)
            && self.inference.known(pending).is_none()
            && let Some(list) = self.inference.element_owner(pending)
        {
            self.constrain_element(list, value, Some(*expected), None);
        }
    }

    fn member_error(&mut self, kind: &str, receiver: &str, member: Token<'_>) -> Failure {
        self.report_error(
            Diagnostic::error(
                "M2009",
                format!("{kind} {receiver} has no member {}", member.text()),
            )
            .at(Span::new(self.source, member.range())),
        )
    }

    pub(super) fn character_literal(&self, node: Node<'_>) -> Option<ValueType> {
        string_literal(node)
            .and_then(one_scalar)
            .map(|_| ValueType::CHAR)
    }
}

fn library_has_member(types: &TypeNames<'_>, receiver: &ValueType, name: &str) -> bool {
    methods::lookup(types, *receiver, name).is_some()
        || library_family(types, receiver, library_members)
            .flatten()
            .is_some_and(|names| names.split_ascii_whitespace().any(|known| known == name))
}

fn constructor_help(name: &str) -> Option<&'static str> {
    Some(match name {
        "list" => "Write [] for an empty list",
        "dict" => "Write {} for an empty dictionary",
        "tuple" => "Write a tuple literal such as (item,)",
        "bytes" => "Write bytes_of(text) to view the bytes of text",
        "array" => "Write an array literal with brackets",
        "slice" => "Write values[start to end] to take a slice",
        "buffer" => "Use buffer[int].filled(count, value)",
        "option" => "Write Some(value) or None",
        "result" => "Write Ok(value) or Err(error)",
        "unit" => "Omit the value when returning unit",
        _ => return None,
    })
}

/// Member names in the standard library; later modules type the rest of their signatures.
fn library_family<T>(
    types: &TypeNames<'_>,
    receiver: &ValueType,
    f: impl FnOnce(&str) -> T,
) -> Option<T> {
    if types.is_option(receiver) {
        Some(f("option"))
    } else if let Some(head) = types.application_head(receiver) {
        Some(f(&head))
    } else {
        types.with_name(receiver, f)
    }
}

fn library_members(family: &str) -> Option<&'static str> {
    Some(match family {
        "str" | "list" | "slice" => "",
        "dict" => "copy is_empty insert remove keys values items clear",
        "set" => "copy is_empty add remove union intersection difference clear",
        "generator" | "StatsError" => "",
        "array" | "tuple" | "bytes" => "copy is_empty",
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

fn library_module(types: &TypeNames<'_>, ty: &ValueType) -> &'static str {
    library_family(types, ty, |family| match family {
        "option" | "result" => "M6",
        "list" | "str" | "bytes" => "M8",
        "tensor" => "M12",
        _ => "M11",
    })
    .unwrap_or("M11")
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

pub(super) fn sequence_element(types: &TypeNames<'_>, ty: &ValueType) -> Option<ValueType> {
    let kind = types.application_head(ty)?;
    match kind.as_ref() {
        "list" | "buffer" | "slice" | "array" => types.applied_part(ty, &kind, 0),
        _ => None,
    }
}

fn builtin_result(
    types: &TypeNames<'_>,
    name: &str,
    input: Option<&ValueType>,
    one_argument: bool,
) -> Option<ValueType> {
    match name {
        "len" | "byte_len" | "numel" | "sizeof" | "alignof" => Some(ValueType::I64),
        "print" | "assert" | "debug_assert" | "panic" | "drop" => Some(ValueType::UNIT),
        "is_close" => Some(ValueType::BOOL),
        "chars" => Some(types.list(ValueType::CHAR)),
        "graphemes" => Some(types.list(ValueType::STR)),
        "bytes_of" => Some(types.apply("slice", [ValueType::U8])),
        "sum" if one_argument => {
            let ty = input?;
            let element = sequence_element(types, ty)
                .or_else(|| super::collections::generated_item(types, ty))?;
            match element {
                ValueType::I8 | ValueType::I16 | ValueType::I32 | ValueType::I64 => {
                    Some(ValueType::I64)
                }
                ValueType::U8 | ValueType::U16 | ValueType::U32 | ValueType::U64 => {
                    Some(ValueType::U64)
                }
                ValueType::F8E4M3FN
                | ValueType::F8E5M2
                | ValueType::F16
                | ValueType::BF16
                | ValueType::F32 => Some(ValueType::F32),
                ValueType::I128 | ValueType::U128 | ValueType::F64 => Some(element),
                _ => None,
            }
        }
        _ => None,
    }
}
