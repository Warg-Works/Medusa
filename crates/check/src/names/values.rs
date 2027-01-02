//! Track compile-time scalar values and skip reporting failures on excluded paths.

use super::{
    Body,
    comparison::Comparison,
    context::assignment,
    flow::{AssignmentMark, BlockId, GraphEntry},
    nodes, tokens,
};
use crate::states::{CheckResult, Failure, Stop, TypeState};
use crate::{
    scalar::{Integer, Known},
    types::{ValueType, builtin_name, integer_layout as integer_type},
};
use report::{Diagnostic, Span};
use syntax::{Node, NodeKind, Token};

/// The open ends of a structured region while its children are being visited.
pub(super) struct Path<'a> {
    pub(super) end: Option<BlockId>,
    previous: Option<Node<'a>>,
    attached: bool,
    alternate: Option<BlockId>,
    merge: Option<BlockId>,
    logical_stop: Option<bool>,
    comparison: Option<Comparison<'a>>,
    remaining_arms: Option<usize>,
    guard_miss: Option<BlockId>,
    iterations: Vec<Iteration>,
    store: Option<Store>,
}

/// The address and value are typed in source order, then linked in execution order.
struct Store {
    before: BlockId,
    address: Option<BlockId>,
    address_end: Option<BlockId>,
    value: Option<BlockId>,
    value_end: Option<BlockId>,
}

/// The two targets of a comprehension clause, after its iterable has run.
struct Iteration {
    head: BlockId,
    exit: BlockId,
}

impl<'a> Path<'a> {
    pub(super) fn new(
        node: Node<'a>,
        entry: BlockId,
        body: &mut Body<'a, '_>,
        match_suite: bool,
        guard_miss: Option<BlockId>,
        single: bool,
    ) -> Self {
        let logical_stop = logical(node);
        let comparison = (node.kind() == NodeKind::Comparison).then(|| Comparison::new(node));
        let merge = (logical_stop.is_some()
            || comparison.is_some()
            || node.kind() == NodeKind::Conditional)
            .then(|| body.graph.target(entry));
        let end = match node.kind() {
            NodeKind::While | NodeKind::Loop => body.loop_header(entry),
            _ => entry,
        };
        Self {
            end: Some(end),
            previous: None,
            attached: false,
            alternate: None,
            merge,
            logical_stop,
            comparison,
            remaining_arms: match_suite.then(|| {
                nodes(node)
                    .filter(|arm| arm.kind() == NodeKind::Arm)
                    .count()
            }),
            guard_miss,
            iterations: Vec::new(),
            store: (single
                && node.kind() == NodeKind::Assignment
                && assignment(node).is_some_and(|(target, op, _)| {
                    op.text() == "=" && matches!(target.kind(), NodeKind::Chain | NodeKind::Paren)
                })
                && !crate::has_syntax_error(node, body.syntax_errors))
            .then_some(Store {
                before: entry,
                address: None,
                address_end: None,
                value: None,
                value_end: None,
            }),
        }
    }

    pub(super) fn next_arm_block(&self) -> Option<BlockId> {
        self.remaining_arms.and(self.end)
    }

    pub(super) fn start_iteration(&mut self, body: &mut Body<'a, '_>) {
        let Some(before) = self.end else { return };
        let head = body.graph.target(before);
        body.graph.jump(before, head);
        let (item, exit) = body.graph.branch(Some(head), None, None);
        self.end = item;
        self.iterations.push(Iteration {
            head,
            exit: exit.expect("loop can have no items"),
        });
    }

    pub(super) fn take_iterations(&mut self, clause: &mut Self) {
        self.iterations.append(&mut clause.iterations);
    }

    pub(super) fn enter(
        &mut self,
        body: &mut Body<'a, '_>,
        parent: Node<'a>,
        child: Node<'a>,
    ) -> BlockId {
        use NodeKind::*;
        if let Some(store) = &mut self.store {
            let from = self.end;
            let entry = match from {
                Some(from) => body.graph.target(from),
                None => body.graph.detached(),
            };
            if let Some(from) = from {
                body.graph.jump(from, entry);
            }
            let mark = if store.address.is_none() {
                store.address = Some(entry);
                AssignmentMark::Address
            } else {
                store.value = Some(entry);
                AssignmentMark::Value
            };
            self.previous = Some(child);
            self.attached = from.is_some();
            body.graph_entry(GraphEntry::Assignment(mark));
            return entry;
        }
        let truth = |node| body.condition_value(node);
        let from = match (parent.kind(), child.kind(), self.previous.replace(child)) {
            (Suite, Arm, _) if self.remaining_arms.is_some() => {
                let left = self.remaining_arms.as_mut().expect("match suite");
                *left -= 1;
                // M6 checks exhaustiveness. There is no implicit exit past the last arm.
                let (yes, no) =
                    body.graph
                        .branch(self.end.take(), (*left == 0).then_some(true), None);
                self.end = no;
                yes
            }
            (Arm, _, Some(previous))
                if super::conditions::guard(parent)
                    .is_some_and(|guard| guard.id() == previous.id()) =>
            {
                let truth = truth(previous);
                let (yes, no) = body.graph.branch(self.end, truth, Some(previous));
                if let Some(no) = no {
                    if let Some(next) = self.guard_miss {
                        body.graph.jump(no, next);
                    } else {
                        body.graph.stop(no, previous);
                    }
                }
                self.end = yes;
                yes
            }
            (If | ElseIf, Suite, previous) => {
                let truth = previous.and_then(truth);
                let (yes, no) = body.graph.branch(self.end, truth, previous);
                self.end = no;
                yes
            }
            (While | For, Suite, previous) => {
                let truth = (parent.kind() == While)
                    .then(|| previous.and_then(truth))
                    .flatten();
                if parent.kind() == For {
                    self.end = self.end.map(|end| body.loop_header(end));
                }
                let (yes, no) = body.graph.loop_branch(self.end.take(), truth, previous);
                body.join_implicit_edge(no);
                yes
            }
            (Else | Loop, Suite, _) => self.end.take(),
            (Conditional, _, Some(previous)) => {
                if nodes(parent)
                    .nth(1)
                    .is_some_and(|test| test.id() == previous.id())
                {
                    let truth = truth(previous);
                    let (yes, no) = body.graph.branch(self.end.take(), truth, Some(previous));
                    self.alternate = no;
                    yes
                } else {
                    self.alternate.take()
                }
            }
            (_, _, Some(previous)) if self.logical_stop.is_some() => {
                let truth = truth(previous).map(|value| Some(value) == self.logical_stop);
                self.bypass(body, truth, Some(previous));
                self.end
            }
            (_, _, Some(_))
                if self
                    .comparison
                    .as_ref()
                    .is_some_and(|comparison| comparison.has_pair()) =>
            {
                let truth = self
                    .comparison
                    .as_ref()
                    .and_then(|comparison| comparison.result())
                    .and_then(Known::boolean);
                self.bypass(body, truth.map(|value| !value), None);
                self.end
            }
            _ => self.end,
        };
        self.attached = from.is_some();
        from.unwrap_or_else(|| body.graph.detached())
    }

    fn bypass(
        &mut self,
        body: &mut Body<'a, '_>,
        truth: Option<bool>,
        condition: Option<Node<'_>>,
    ) {
        let (stop, go) = body.graph.branch(self.end, truth, condition);
        if let Some(stop) = stop {
            body.graph
                .jump(stop, self.merge.expect("short-circuit merge"));
        }
        self.end = go;
    }

    pub(super) fn completed(
        &mut self,
        body: &mut Body<'a, '_>,
        parent: Node<'a>,
        child: Node<'a>,
        end: Option<BlockId>,
    ) {
        use NodeKind::*;
        if let Some(store) = &mut self.store {
            if store.value.is_some() {
                store.value_end = end;
            } else {
                store.address_end = end;
            }
        }
        if let Some(comparison) = &mut self.comparison {
            comparison.operand(body, parent, child);
        }
        let end = if self.attached { end } else { None };
        match (parent.kind(), child.kind()) {
            (If | ElseIf | Else | Loop | For | While, Suite) => body.finish_arm(child, end),
            (Suite, Arm) if self.remaining_arms.is_some() => body.finish_arm(child, end),
            (Clause, _)
                if super::conditions::guards(parent).any(|guard| guard.id() == child.id()) =>
            {
                self.end = end;
                if let Some(iteration) = self.iterations.first() {
                    let (item, next) =
                        body.graph
                            .branch(end, body.condition_value(child), Some(child));
                    if let Some(next) = next {
                        body.graph.jump_back(next, iteration.head);
                    }
                    self.end = item;
                }
            }
            (Conditional, _)
                if nodes(parent)
                    .nth(1)
                    .is_none_or(|test| test.id() != child.id()) =>
            {
                if let Some(end) = end {
                    body.graph.jump(end, self.merge.expect("conditional merge"));
                }
            }
            _ => self.end = end,
        }
    }

    pub(super) fn finish(&mut self, body: &mut Body<'a, '_>, node: Node<'a>) {
        if let Some(store) = self.store.take() {
            if let (Some(address), Some(value)) = (store.address, store.value) {
                if let Some(end) = self.end {
                    let write = body.graph.target(end);
                    body.graph.jump(end, write);
                    self.end = Some(write);
                    if let Some(address_end) = store.address_end {
                        body.graph.runtime_jump(address_end, write);
                    }
                }
                body.graph.runtime_jump(store.before, value);
                if let Some(value_end) = store.value_end {
                    body.graph.runtime_jump(value_end, address);
                }
            }
            if store.address.is_some() {
                body.graph_entry(GraphEntry::Assignment(AssignmentMark::End));
            }
        }
        if node.kind() == NodeKind::Generator {
            for iteration in self.iterations.drain(..).rev() {
                if let Some(end) = self.end {
                    body.graph.jump_back(end, iteration.head);
                }
                self.end = Some(iteration.exit);
            }
        }
        if let Some(merge) = self.merge {
            if let Some(end) = self.end {
                body.graph.jump(end, merge);
            }
            self.end = body.graph.after(merge);
        }
        if let Some(comparison) = &mut self.comparison {
            body.remember_value(node, comparison.result());
            if let Some(end) = self.end {
                body.block = end;
            }
            comparison.postpone_result(body, node);
        }
        if let Some(stop) = self.logical_stop {
            body.remember_logic_truth(node, stop);
        }
    }
}

pub(super) fn logical(node: Node<'_>) -> Option<bool> {
    if node.kind() != NodeKind::Binary {
        return None;
    }
    match tokens(node).next()?.text() {
        "and" => Some(false),
        "or" => Some(true),
        _ => None,
    }
}

impl<'a> Body<'a, '_> {
    fn remember_logic_truth(&mut self, node: Node<'_>, stop: bool) {
        let mut undecided = false;
        for operand in nodes(node) {
            match self.condition_value(operand) {
                Some(value) if value == stop => {
                    self.remember_value(node, Some(Known::Bool(stop)));
                    return;
                }
                None => undecided = true,
                _ => {}
            }
        }
        if !undecided {
            self.remember_value(node, Some(Known::Bool(!stop)));
        }
    }

    /// Reachability can be known while the types of some operands are still open.
    pub(super) fn condition_value(&self, mut node: Node<'_>) -> Option<bool> {
        let mut invert = false;
        loop {
            if matches!(
                self.type_state(node),
                TypeState::Failed(_) | TypeState::Never
            ) {
                return None;
            }
            if let Some(value) = self.known.get(&node.id()).and_then(|value| value.boolean()) {
                return Some(value ^ invert);
            }
            match node.kind() {
                NodeKind::Paren => node = nodes(node).next()?,
                NodeKind::Prefix if tokens(node).next()?.text() == "not" => {
                    invert = !invert;
                    node = nodes(node).next()?;
                }
                _ => return Some(self.known_value(node)?.boolean()? ^ invert),
            }
        }
    }

    pub(super) fn always_traps(&self, node: Node<'_>) -> bool {
        let mut parts = nodes(node);
        let Some(callee) = parts.next().filter(|part| part.kind() == NodeKind::Name) else {
            return false;
        };
        let name = callee.text();
        if !matches!(name, "panic" | "assert")
            || self.local(name).is_some()
            || self.headers.contains_key(name)
        {
            return false;
        }
        let Some(args) = parts
            .next()
            .filter(|part| part.kind() == NodeKind::Arguments)
        else {
            return false;
        };
        let mut values = nodes(args);
        let Some(value) = values.next().and_then(super::argument_value) else {
            return false;
        };
        !self.has_failure(args)
            && !self.has_failure(value)
            && values.next().is_none()
            && if name == "panic" {
                match self.type_state(value) {
                    crate::states::TypeState::Open(_) => true,
                    crate::states::TypeState::Known(ty) => ty == ValueType::STR,
                    _ => false,
                }
            } else {
                self.known_value(value).and_then(Known::boolean) == Some(false)
            }
    }

    pub(super) fn known_value(&self, node: Node<'_>) -> Option<Known> {
        if matches!(
            self.type_state(node),
            TypeState::Failed(_) | TypeState::Never | TypeState::Later(_)
        ) {
            return None;
        }
        if let Some(value) = self.known.get(&node.id()) {
            return Some(*value);
        }
        if node.kind() == NodeKind::Literal {
            match node.text() {
                "True" => return Some(Known::Bool(true)),
                "False" => return Some(Known::Bool(false)),
                _ => {}
            }
        }
        if matches!(self.type_state(node), TypeState::Known(ValueType::CHAR))
            && let Some(value) =
                super::members::string_literal(node).and_then(super::members::one_scalar)
        {
            return Some(super::casts::known_scalar(value));
        }
        let number = self.literals.number(node)?;
        let TypeState::Known(ty) = self.type_state(node) else {
            return None;
        };
        Known::number(number, builtin_name(&ty))
    }

    pub(super) fn remember_value(&mut self, node: Node<'_>, value: Option<Known>) {
        if let Some(value) = value {
            self.known.insert(node.id(), value);
        }
    }

    pub(super) fn known_arithmetic(
        &mut self,
        left: Option<Known>,
        right: Option<Known>,
        ty: &ValueType,
        operator: Token<'_>,
        reachable: bool,
    ) -> Result<Option<Known>, crate::states::Stop> {
        let op = operator.text().trim_end_matches('=');
        if matches!(op, "//" | "%") {
            return self.integer_division(left, right, ty, operator, reachable);
        }
        if reachable && (left.is_none() || right.is_none()) && integer_type(ty).is_some() {
            self.guard_operation(operator.range(), *ty);
        }
        match left.zip(right) {
            Some((left, right)) => self.operation_value(
                left.arithmetic(right, op, builtin_name(ty)),
                operator,
                reachable,
            ),
            None => Ok(None),
        }
    }

    fn operation_value(
        &mut self,
        value: Result<Option<Known>, String>,
        operator: Token<'_>,
        reachable: bool,
    ) -> Result<Option<Known>, crate::states::Stop> {
        match value {
            Ok(value) => Ok(value),
            Err(message) if reachable => {
                let cause = self.report_error(
                    Diagnostic::error("M2012", message)
                        .at(Span::new(self.source, operator.range())),
                );
                Err(Stop::Failed(cause))
            }
            Err(_) => Ok(None),
        }
    }

    pub(super) fn unary_or_paren(
        &mut self,
        node: Node<'a>,
        inner: Node<'_>,
        reachable: bool,
    ) -> CheckResult {
        let ty = if list_rejecting_prefix(node)
            && let Some((input, shape)) = self.open_list_shape(inner)
        {
            self.inference.report_type_error(input);
            shape
        } else {
            self.type_state(inner).answer()?
        };
        // A literal wrapper can still take context from a containing operator.
        if self.literals.number(node).is_some() {
            return Ok(ty);
        }
        let known = self.known_value(inner);
        let value = if node.kind() == NodeKind::Paren {
            known
        } else {
            let operator = tokens(node).next().ok_or(Stop::Missing)?;
            let op = operator.text();
            if matches!(op, "+" | "-" | "~" | "not")
                && let super::rules::Rule::Later(module) =
                    self.operator_rule(op, &ty, None, |base, _| match op {
                        "+" | "-" => super::arithmetic::numeric(base),
                        "~" => integer_type(base).is_some(),
                        "not" => *base == ValueType::BOOL,
                        _ => false,
                    })
            {
                return Err(Stop::Later(module));
            }
            match op {
                "+" | "-" => {
                    if !super::arithmetic::numeric(&ty) {
                        return Err(Stop::Failed(self.unary_type_error(
                            operator,
                            "a numeric operand",
                            inner,
                            ty,
                        )));
                    }
                    if operator.text() == "+" {
                        self.remember_value(node, known);
                        return Ok(ty);
                    }
                    if reachable && known.is_none() && integer_type(&ty).is_some() {
                        self.guard_operation(operator.range(), ty);
                    }
                    if let Some(value) = known {
                        self.operation_value(value.negate(builtin_name(&ty)), operator, reachable)?
                    } else {
                        None
                    }
                }
                "not" => {
                    if ty != ValueType::BOOL && !self.has_failure(inner) {
                        return Err(Stop::Failed(
                            self.unary_type_error(operator, "bool", inner, ty),
                        ));
                    }
                    known
                        .and_then(Known::boolean)
                        .map(|value| Known::Bool(!value))
                }
                "~" => {
                    let Some((signed, width)) = integer_type(&ty) else {
                        return Err(Stop::Failed(self.unary_type_error(
                            operator,
                            "an integer operand",
                            inner,
                            ty,
                        )));
                    };
                    match known {
                        Some(Known::Integer(value)) => Some(Known::Integer(Integer::from_bits(
                            !value.bits(),
                            signed,
                            width,
                        ))),
                        _ => None,
                    }
                }
                "move" => return Ok(ty),
                _ => None,
            }
        };
        self.remember_value(node, value);
        Ok(ty)
    }

    pub(super) fn check_logic(&mut self, node: Node<'a>) -> CheckResult {
        let first = tokens(node).next().ok_or(Stop::Missing)?;
        let mut operators = std::iter::once(first).chain(tokens(node));
        let mut last = first;
        let mut later = None;
        for child in nodes(node) {
            last = operators.next().unwrap_or(last);
            let state = self.type_state(child);
            if let Some(ty) = self.known_or_list_shape(child)
                && ty != ValueType::BOOL
            {
                match self.type_rule(&ty, false, |base| *base == ValueType::BOOL) {
                    super::rules::Rule::Later(module) => {
                        later.get_or_insert(module);
                    }
                    _ if !self.has_failure(child) => {
                        self.report_list_operands([child]);
                        return Err(Stop::Failed(self.unary_type_error(last, "bool", child, ty)));
                    }
                    _ => {}
                }
            } else if let TypeState::Later(module) = state {
                later.get_or_insert(module);
            }
        }
        if let Some(module) = later {
            return Err(Stop::Later(module));
        }
        if let Some(cause) = self.failed_operand(nodes(node)) {
            return Err(Stop::Failed(cause));
        }
        if !self.known.contains_key(&node.id()) {
            self.remember_logic_truth(node, logical(node).ok_or(Stop::Missing)?);
        }
        Ok(ValueType::BOOL)
    }

    fn unary_type_error(
        &mut self,
        operator: Token<'a>,
        expected: &'static str,
        value: Node<'_>,
        ty: ValueType,
    ) -> Failure {
        self.failure_message(
            operator.range(),
            [self.message_type(value, ty)],
            move |body, [ty]| {
                body.checked.diagnostics.push(
                    Diagnostic::error(
                        "M2014",
                        format!(
                            "{} requires {expected}, found {}",
                            operator.text(),
                            body.types.display(&ty)
                        ),
                    )
                    .at(Span::new(body.source, operator.range())),
                );
            },
        )
    }
}

pub(super) fn list_rejecting_prefix(node: Node<'_>) -> bool {
    node.kind() == NodeKind::Prefix
        && tokens(node)
            .next()
            .is_some_and(|op| matches!(op.text(), "+" | "-" | "~" | "not"))
}

pub(super) fn prefix_module(node: Node<'_>) -> Option<&'static str> {
    match tokens(node).next()?.text() {
        "borrow" => Some("M4"),
        "shared" | "weak" => Some("M11"),
        "await" | "spawn" => Some("M18"),
        _ => None,
    }
}
