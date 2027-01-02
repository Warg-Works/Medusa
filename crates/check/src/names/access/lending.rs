//! Explain attempts to take lent storage or change a loop element without permission.

use super::{Lowering, Place, Use, argument_value, arms, assignment, nodes};
use crate::{
    states::Site,
    types::{ValueType, builtin_name},
};
use report::{Diagnostic, Span};
use std::{collections::HashMap, ops::Range};
use syntax::{Element, Node, NodeKind};

/// Assignment context used to offer a fix at the original operation.
#[derive(Default)]
pub(super) struct Lending<'a> {
    assigned: HashMap<Range<u32>, Node<'a>>,
    replacements: HashMap<Range<u32>, Node<'a>>,
    writes: HashMap<u32, Vec<(Place, Node<'a>)>>,
    indexed: Vec<(Place, ValueType)>,
    swaps: HashMap<Range<u32>, Option<String>>,
}

/// Whether a loop owns, copies or lends its current element.
pub(super) enum ElementAccess {
    Copied,
    Lent,
    Key(&'static str),
}

impl ElementAccess {
    pub(super) fn is_lent(&self) -> bool {
        !matches!(self, Self::Copied)
    }
}

/// Replacing a binding is not the same as mutating the value reached through it.
#[derive(Clone, Copy)]
pub(super) enum ChangeKind {
    WholeStore,
    WholeValue,
    Part,
}

impl ChangeKind {
    pub(super) fn store(whole: bool) -> Self {
        if whole { Self::WholeStore } else { Self::Part }
    }
}

impl<'a, 'b> Lowering<'_, 'a, 'b> {
    pub(super) fn lending_assignment(&mut self, node: Node<'a>) {
        if let Some((target, operator, value)) = assignment(node) {
            match operator.text() {
                "=" => {
                    let value = unparenthesized(value);
                    self.lending.replacements.insert(target.range(), value);
                    if target.kind() == NodeKind::Name && target.text() != "_" {
                        self.lending.assigned.insert(value.range(), target);
                    }
                    if let Some(place) = self.place(target)
                        && place.name.ends_with("]")
                        && place.name.contains("[_]")
                    {
                        self.lending
                            .writes
                            .entry(place.variable.start)
                            .or_default()
                            .push((place, value));
                    }
                    return;
                }
                "," => {}
                _ => return,
            }
        }

        let mut targets = Vec::new();
        let mut values = Vec::new();
        let mut writing = true;
        for part in node.children() {
            match part {
                Element::Token(token) if token.text() == "=" => writing = false,
                Element::Node(part) if writing => targets.push(part),
                Element::Node(part) => values.push(unparenthesized(part)),
                _ => {}
            }
        }
        let ([left, right], [first, second]) = (targets.as_slice(), values.as_slice()) else {
            return;
        };
        if left.text() != second.text() || right.text() != first.text() {
            return;
        }
        let Some((owner, i)) = self.swap_part(*left) else {
            return;
        };
        let Some((other, j)) = self.swap_part(*right) else {
            return;
        };
        if owner.variable == other.variable && self.may_change(&owner) {
            self.lending.swaps.insert(
                first.range(),
                Some(format!(
                    "Use {}.swap({}, {}) to exchange the two elements.",
                    owner.name,
                    i.text(),
                    j.text()
                )),
            );
            self.lending.swaps.insert(second.range(), None);
        }
    }

    fn swap_part(&self, node: Node<'a>) -> Option<(Place, Node<'a>)> {
        let mut parts = nodes(node);
        let base = parts.next()?;
        let brackets = parts.next()?;
        let index = nodes(brackets).next()?;
        (base.kind() == NodeKind::Name
            && brackets.kind() == NodeKind::Brackets
            && parts.next().is_none()
            && matches!(index.kind(), NodeKind::Name | NodeKind::Literal)
            && self
                .index_receiver(brackets)
                .is_some_and(|ty| self.body.types.has_head(&ty, "list")))
        .then(|| self.name(base).map(|base| (base, index)))?
    }

    pub(super) fn deny_take(&mut self, place: &Place, ty: ValueType, unpack: bool) -> bool {
        let root = self.text(&place.variable);
        let written = self.text(&place.range);
        if place.name.contains("[_]") {
            self.lending.indexed.push((place.clone(), ty));
            return true;
        }
        let part = unpack || place.name.contains(['.', '[']);
        let error = if let Some(&iterable) = self.body.access.iterations.get(&place.variable.start)
            && let Some((iterable, access)) = self.element_access(place.variable.start, iterable)
            && !matches!(access, ElementAccess::Copied)
        {
            let owner = self.place(iterable);
            let collection = owner
                .as_ref()
                .map_or(iterable.text(), |owner| self.text(&owner.variable));
            let mut error = self.loop_error(
                place,
                iterable,
                format!(
                    "Cannot move {} out of {collection}",
                    self.place_spelling(place)
                ),
                format!("The loop lends each {root} to the loop body."),
            );
            if self.supports_copy(ty) && !unpack {
                error = error.with_help(format!("Use {written}.copy() for an independent copy."));
            }
            if iterable.kind() == NodeKind::Name
                && let Some(owner) = owner
                && self.may_give(&owner)
            {
                error = error.with_help(format!(
                    "Use for {root} in move {collection} to take each {root}. You cannot use {collection} afterward."
                ));
            }
            error
        } else if self
            .body
            .headers
            .get(root)
            .is_some_and(|header| header.constant && header.first.range() == place.variable)
        {
            let error = self
                .error("M3107", place, format!("Cannot move constant {root}"))
                .with_related(
                    "constant",
                    Span::new(self.body.source, place.variable.clone()),
                )
                .with_cause("A constant must keep its value.");
            self.copy_help(error, written, ty, unpack)
        } else if let Some(access) = self.body.access.parameters.get(&place.variable.start)
            && !matches!(access.word, Some("owned" | "copy" | "write"))
            && (part
                || access.word == Some("read")
                || (access.word.is_none() && (access.public || access.function.is_none())))
        {
            let error = if part {
                self.error(
                    "M3107",
                    place,
                    format!(
                        "Cannot move {} out of parameter {root}",
                        self.place_spelling(place)
                    ),
                )
                .with_cause(format!(
                    "Taking a field does not give this function ownership of {root}."
                ))
            } else {
                self.error("M3107", place, format!("Cannot move parameter {root}"))
                    .with_cause(if access.word == Some("read") {
                        format!("The parameter read {root} only lends the value.")
                    } else if access.function.is_none() {
                        format!("A closure must declare that it takes ownership of {root}.")
                    } else {
                        format!("A public function must declare that it takes ownership of {root}.")
                    })
            }
            .with_related(
                "parameter",
                Span::new(self.body.source, place.variable.clone()),
            );
            let error = if part && self.supports_copy(ty) && !unpack {
                error.with_help(format!("Use {written}.copy() for an independent copy."))
            } else {
                error
            };
            error.with_help(if part {
                let aggregate = if unpack
                    || place
                        .ty
                        .is_some_and(|ty| self.body.types.is_interned_tuple(&ty))
                {
                    "tuple"
                } else {
                    "record"
                };
                format!("Use owned {root} to take the whole {aggregate} from the caller.")
            } else {
                format!("Use owned {root} to take ownership from the caller.")
            })
        } else {
            return false;
        };
        self.effects.denied.insert(place.at().clone(), error);
        true
    }

    pub(super) fn deny_indexed_call(&mut self, place: &Place) {
        let name = self.place_spelling(place);
        let root = self.text(&place.variable);
        let mut error = self
            .error("M3107", place, format!("Cannot call {name} inside {root}"))
            .with_related(
                "collection",
                Span::new(self.body.source, place.variable.clone()),
            )
            .with_cause("The call uses the callable up, and indexing only lends it.");
        if place.name.strip_prefix(root) == Some("[_]")
            && place
                .indexed_from
                .is_some_and(|ty| self.body.types.list_element(&ty).is_some())
            && self.may_change(place)
            && self
                .parameter_word(place)
                .is_none_or(|word| word == Some("owned"))
            && !self
                .body
                .access
                .iterations
                .contains_key(&place.variable.start)
        {
            error = error.with_help(format!("Use for h in move {root} to call each one."));
        }
        self.effects.denied.insert(place.at().clone(), error);
    }

    pub(super) fn deny_temporary_call(
        &mut self,
        args: Node<'a>,
        at: Range<u32>,
        collection: Range<u32>,
    ) {
        let owner = self.text(&collection).trim_end();
        let value = self.text(&at).trim_end();
        self.effects.postfix_denials.insert(
            args.id(),
            Diagnostic::error("M3107", format!("Cannot call {value} inside {owner}"))
                .at(Span::new(self.body.source, at))
                .with_related("collection", Span::new(self.body.source, collection))
                .with_cause("The call uses the callable up, and indexing only lends it."),
        );
    }

    pub(super) fn deny_change(&mut self, place: &Place, change: ChangeKind) {
        let Some(&source) = self.body.access.iterations.get(&place.variable.start) else {
            self.deny_parameter_change(place, !matches!(change, ChangeKind::Part));
            return;
        };
        let Some((iterable, access)) = self.element_access(place.variable.start, source) else {
            return;
        };
        let root = self.text(&place.variable);
        let changed = self.text(&place.range);
        let error = match access {
            ElementAccess::Copied if !matches!(change, ChangeKind::Part) => return,
            ElementAccess::Copied => {
                let collection = iterable.text();
                let list = self
                    .body
                    .type_state(iterable)
                    .answer()
                    .is_ok_and(|ty| self.body.types.list_element(&ty).is_some());
                let indexed = list && unparenthesized(source).kind() == NodeKind::Name;
                let help = if indexed
                    && let Some(mut owner) = self.unchangeable_iteration_owner(iterable)
                {
                    if self.parameter_word(&owner).is_some() {
                        owner.range = place.range.clone();
                        owner.arm = place.arm.clone();
                        self.deny_parameter_change(&owner, false);
                        return;
                    }
                    "Store the changed value in a new local variable.".to_owned()
                } else if indexed {
                    let suffix = changed.strip_prefix(root).unwrap_or("");
                    let projected = format!("{collection}[i]{suffix}");
                    if let Some(value) = self.lending.replacements.get(&place.range) {
                        format!(
                            "Loop over indices and assign to {projected}, as in {projected} = {}.",
                            value.text()
                        )
                    } else {
                        format!("Loop over indices and change {projected} directly.")
                    }
                } else {
                    "Store the changed value in a new local variable.".to_owned()
                };
                self.error(
                    "M3106",
                    place,
                    format!("Cannot change {changed} on a copy of a loop element"),
                )
                .with_related(
                    "copied here",
                    Span::new(self.body.source, place.variable.clone()),
                )
                .with_cause(format!(
                    "Changing {changed} would leave {collection} unchanged."
                ))
                .with_help(help)
            }
            ElementAccess::Key(cause) => self
                .loop_error(place, iterable, format!("Cannot change {root}"), cause)
                .with_help("Store the changed value in a new local variable."),
            ElementAccess::Lent if matches!(change, ChangeKind::WholeStore) => {
                let help = match self.lending.replacements.get(&place.range) {
                    Some(value) => {
                        let name = if value.text().ends_with(".strip()") {
                            "trimmed"
                        } else {
                            "replacement"
                        };
                        format!("Use a new name, as in {name} = {}.", value.text())
                    }
                    None => "Use a new name for the replacement value.".to_owned(),
                };
                self.loop_error(
                    place,
                    iterable,
                    format!("Cannot assign to lent loop variable {root}"),
                    format!("The loop lends {root} but does not let you replace it."),
                )
                .with_help(help)
            }
            ElementAccess::Lent => {
                let Some(owner) = self.unchangeable_iteration_owner(source) else {
                    return;
                };
                let collection = self.text(&owner.variable);
                let report = self
                    .error(
                        "M3106",
                        place,
                        format!("Cannot change {collection} through {root}"),
                    )
                    .with_related(
                        "parameter",
                        Span::new(self.body.source, owner.variable.clone()),
                    )
                    .with_related(
                        "loop variable",
                        Span::new(self.body.source, place.variable.clone()),
                    )
                    .with_cause(format!(
                        "Changing {root} would change the parameter {collection}."
                    ));
                if self.parameter_word(&owner).is_some() && !self.variadic_parameter(&owner) {
                    report
                        .with_help(format!(
                            "Use write {collection} to change the caller's value."
                        ))
                        .with_help(format!(
                            "Use owned {collection} to take the value from the caller."
                        ))
                } else {
                    report.with_help("Store the changed value in a new local variable.")
                }
            }
        };
        self.effects.denied.insert(place.at().clone(), error);
    }

    pub(super) fn element_access(
        &mut self,
        binding: u32,
        iterable: Node<'a>,
    ) -> Option<(Node<'a>, ElementAccess)> {
        let iterable = self.lending_sources(iterable).into_iter().next()?;
        let types = self.body.types;
        let ty = self.body.type_state(iterable).answer().ok()?;
        let element = self
            .body
            .states
            .value(Site::Binding(binding))
            .resolve(&self.body.inference)
            .answer()
            .ok()?;
        let access = if self.copyable(element) {
            ElementAccess::Copied
        } else if types.dictionary_parts(&ty).is_some() {
            ElementAccess::Key("Dictionary keys are read-only.")
        } else if types.has_head(&ty, "set") {
            ElementAccess::Key("Set elements are read-only.")
        } else {
            ElementAccess::Lent
        };
        Some((iterable, access))
    }

    fn lending_sources(&self, iterable: Node<'a>) -> Vec<Node<'a>> {
        arms::alternatives(iterable)
            .unwrap_or_else(|| vec![unparenthesized(iterable)])
            .into_iter()
            .filter(|&source| {
                let types = self.body.types;
                let Ok(ty) = self.body.type_state(source).answer() else {
                    return false;
                };
                if types.has_head(&ty, "slice") || types.has_head(&ty, "ref") {
                    return true;
                }
                !types.has_head(&ty, "generator")
                    && arms::moved(source).is_none()
                    && (self.place(source).is_some() || self.indexed_iterable(source))
            })
            .collect()
    }

    fn indexed_iterable(&self, source: Node<'a>) -> bool {
        if source.kind() != NodeKind::Chain {
            return false;
        }
        let mut indexed = false;
        for part in nodes(source).skip(1) {
            match part.kind() {
                NodeKind::Arguments => indexed = false,
                NodeKind::Brackets
                    if self
                        .index_receiver(part)
                        .is_some_and(|ty| !self.body.types.is_interned_tuple(&ty)) =>
                {
                    indexed = true;
                }
                _ => {}
            }
        }
        indexed
    }

    fn unchangeable_iteration_owner(&mut self, iterable: Node<'a>) -> Option<Place> {
        let mut work = self.lending_sources(iterable);
        work.reverse();
        while let Some(source) = work.pop() {
            let Some(owner) = self.place(source) else {
                continue;
            };
            match self
                .body
                .access
                .iterations
                .get(&owner.variable.start)
                .copied()
            {
                Some(outer)
                    if self
                        .element_access(owner.variable.start, outer)
                        .is_some_and(|(_, access)| matches!(access, ElementAccess::Lent)) =>
                {
                    work.extend(self.lending_sources(outer).into_iter().rev());
                }
                _ if !self.may_change_iteration_source(source, &owner) => return Some(owner),
                _ => {}
            }
        }
        None
    }

    fn may_change_iteration_source(&self, source: Node<'a>, owner: &Place) -> bool {
        if self.variadic_parameter(owner) {
            return false;
        }
        let types = self.body.types;
        let view = self.body.type_state(source).answer().ok().and_then(|ty| {
            ["slice", "ref"]
                .iter()
                .find_map(|head| types.applied_part(&ty, head, 0))
        });
        if let Some(item) = view {
            types.without_write(item) != item && self.parameter_word(owner) != Some(Some("read"))
        } else {
            self.may_change(owner)
        }
    }

    pub(super) fn iteration_remainder(
        &mut self,
        loop_node: Node<'a>,
        pattern: Node<'a>,
        iterable: Node<'a>,
    ) {
        let iterable = unparenthesized(iterable);
        if !self.lending_sources(iterable).is_empty() {
            return;
        }
        let Ok(ty) = self.body.type_state(iterable).answer() else {
            return;
        };
        let types = self.body.types;
        let generator = types.has_head(&ty, "generator");
        if !generator
            && !["list", "dict", "set", "array"]
                .iter()
                .any(|head| types.has_head(&ty, head))
        {
            return;
        }
        let given = if iterable.kind() == NodeKind::Prefix
            && super::tokens(iterable)
                .next()
                .is_some_and(|op| op.text() == "move")
        {
            nodes(iterable).next()
        } else if generator || self.place(iterable).is_none() {
            Some(iterable)
        } else {
            None
        };
        let Some(given) = given else { return };
        let rest = match self.place(given) {
            Some(place) => (place.variable, format!("{}[..]", place.name)),
            None if pattern.kind() == NodeKind::Name && pattern.text() != "_" => {
                (pattern.range(), format!("{}[..]", pattern.text()))
            }
            None => return, // An unnamed iteration temporary has no source binding.
        };
        self.effects
            .remainders
            .insert(loop_node.range().start, rest);
    }

    fn parameter_word(&self, place: &Place) -> Option<Option<&'a str>> {
        self.body
            .access
            .parameters
            .get(&place.variable.start)
            .map(|parameter| parameter.word)
    }

    fn variadic_parameter(&self, place: &Place) -> bool {
        self.body
            .access
            .parameters
            .get(&place.variable.start)
            .is_some_and(|parameter| parameter.variadic)
    }

    fn deny_parameter_change(&mut self, place: &Place, whole: bool) {
        let Some(parameter) = self
            .body
            .access
            .parameters
            .get(&place.variable.start)
            .copied()
        else {
            return;
        };
        let ty = parameter.ty;
        let types = self.body.types;
        if !parameter.variadic
            && (matches!(parameter.word, Some("write" | "copy" | "owned"))
                || (parameter.word.is_none()
                    && !whole
                    && place.name.contains("[_]")
                    && ty
                        .and_then(|ty| types.applied_part(&ty, "slice", 0))
                        .is_some_and(|item| types.without_write(item) != item)))
        {
            return;
        }
        let name = self.text(&place.variable);
        let function = parameter
            .function
            .map_or("the closure", |function| function.text());
        let mut error = self
            .error("M3106", place, format!("Cannot change parameter {name}"))
            .with_related(
                "parameter",
                Span::new(self.body.source, place.variable.clone()),
            );
        if parameter.variadic {
            error = error
                .with_cause(format!("Variadic parameter {name} is read-only."))
                .with_help("Store the result in a new local variable.");
        } else {
            let read = parameter.word == Some("read");
            if read {
                error = error.with_cause(format!(
                    "The parameter read {name} allows reads but not changes."
                ));
            } else {
                error = error.with_cause(format!(
                    "The declaration does not say how {function} may change {name}."
                ));
            }
            if whole
                && let Some(value) = self.lending.replacements.get(&place.range)
                && value.text() == format!("{name}.strip()")
            {
                error =
                    error.with_help(format!("Use a new name, as in trimmed = {}.", value.text()));
            }
            let change = |word, purpose| {
                if read {
                    format!("Replace read {name} with {word} {name} to {purpose}.")
                } else {
                    format!("Use {word} {name} to {purpose}.")
                }
            };
            error = error.with_help(change("write", "change the caller's value"));
            let copy = ty.is_some_and(|ty| self.copyable(ty));
            if copy {
                error = error.with_help(change("copy", "change only a local copy"));
            }
            let purpose = if copy {
                format!("give {function} its own value")
            } else if ty.is_some_and(|ty| types.has_head(&ty, "list")) {
                "take ownership of the caller's list".to_owned()
            } else {
                "take ownership of the caller's value".to_owned()
            };
            error = error.with_help(change("owned", &purpose));
        }
        self.effects.denied.insert(place.at().clone(), error);
    }

    fn may_change(&self, place: &Place) -> bool {
        self.parameter_word(place)
            .is_none_or(|word| matches!(word, Some("write" | "owned" | "copy")))
            && !self
                .body
                .headers
                .get(self.text(&place.variable))
                .is_some_and(|header| header.constant && header.first.range() == place.variable)
    }

    fn may_give(&self, place: &Place) -> bool {
        self.may_change(place)
            && self
                .parameter_word(place)
                .is_none_or(|word| word == Some("owned"))
            && !self
                .body
                .access
                .iterations
                .contains_key(&place.variable.start)
            && place.ty.is_some_and(|ty| {
                !["slice", "ref"]
                    .iter()
                    .any(|head| self.body.types.has_head(&ty, head))
            })
    }

    pub(super) fn lending_extremum(
        &mut self,
        node: Node<'a>,
        base: Node<'a>,
        args: Node<'a>,
        role: Use,
    ) {
        if !matches!(role, Use::Take | Use::Move | Use::Unpack | Use::Handover) {
            return;
        }
        let Ok(ty) = self.body.type_state(node).answer() else {
            return;
        };
        if self.copyable(ty) {
            return;
        }
        let source = self.body.source;
        let range = node.range();
        let call = node.text();
        let mut error = Diagnostic::error("M3107", format!("Cannot move the result of {call}"))
            .at(Span::new(source, range.clone()))
            .with_cause(format!("{} lends the selected value.", base.text()));
        for arg in nodes(args).filter_map(argument_value) {
            let arg = unparenthesized(arg);
            let related = self
                .place(arg)
                .filter(|place| !place.name.contains(['.', '[']))
                .map_or_else(|| arg.range(), |place| place.variable);
            error = error.with_related("input", Span::new(source, related));
        }
        error = if self.supports_copy(ty) {
            let value = self.lending.assigned.get(&range).map_or_else(
                || call.to_owned(),
                |target| format!("{} = {call}", target.text()),
            );
            error.with_help(format!("Use {value}.copy() for an independent copy."))
        } else {
            error.with_help("Read the value here instead of storing it.")
        };
        self.effects.denied.insert(range, error);
    }

    pub(super) fn deny_temporary_element(
        &mut self,
        node: Node<'a>,
        collection: Range<u32>,
        role: Use,
    ) {
        let Ok(ty) = self.body.type_state(node).answer() else {
            return;
        };
        if !matches!(role, Use::Move)
            && (!matches!(role, Use::Take | Use::Unpack | Use::Handover) || self.copyable(ty))
        {
            return;
        }
        let source = self.body.source;
        let value = node.text();
        let owner = self.text(&collection).trim_end();
        let error = Diagnostic::error("M3107", format!("Cannot move {value} out of {owner}"))
            .at(Span::new(source, node.range()))
            .with_related("collection", Span::new(source, collection))
            .with_cause(format!(
                "Indexing lends the element. It still belongs to {owner}."
            ));
        let error = self.copy_help(error, value, ty, false);
        self.effects.denied.insert(node.range(), error);
    }

    pub(super) fn finish_lending(&mut self) {
        for (place, ty) in std::mem::take(&mut self.lending.indexed) {
            let swapped = self.lending.swaps.get(&place.range);
            if matches!(swapped, Some(None)) {
                continue;
            }
            let root = self.text(&place.variable);
            let taken = self.text(&place.range);
            let name = self.place_spelling(&place);
            let mut error = self
                .error("M3107", &place, format!("Cannot move {name} out of {root}"))
                .with_related(
                    "collection",
                    Span::new(self.body.source, place.variable.clone()),
                )
                .with_cause(format!(
                    "Indexing lends the element. It still belongs to {root}."
                ));
            let target = self.lending.assigned.get(&place.range).copied();
            let change = target.and_then(|target| {
                let binding = self
                    .place(target)
                    .map_or(target.range().start, |target| target.variable.start);
                self.lending
                    .writes
                    .get(&binding)?
                    .iter()
                    .filter(|(write, _)| write.range.start > place.range.end)
                    .min_by_key(|(write, _)| write.range.start)
            });
            error = if let Some(Some(help)) = swapped {
                error.with_help(help.clone())
            } else if let Some((change, value)) = change.filter(|_| self.may_change(&place)) {
                let changed = self.text(&change.range);
                let suffix = changed
                    .strip_prefix(self.text(&change.variable))
                    .unwrap_or("");
                error.with_help(format!(
                    "To change the original row, assign directly to {taken}{suffix}, as in {taken}{suffix} = {}.",
                    value.text()
                ))
            } else if self.supports_copy(ty) {
                let rhs = target.map_or_else(
                    || taken.to_owned(),
                    |target| format!("{} = {taken}", target.text()),
                );
                error.with_help(format!("Use {rhs}.copy() to keep an independent copy."))
            } else {
                error.with_help("Read the value here instead of storing it.")
            };
            self.effects.denied.insert(place.at().clone(), error);
        }
    }

    pub(super) fn supports_copy(&mut self, ty: ValueType) -> bool {
        self.body.types.same(ty, ValueType::STR)
            || matches!(builtin_name(&ty), "bytes")
            || self
                .body
                .types
                .list_element(&ty)
                .is_some_and(|element| self.copyable(element))
    }

    fn copy_help(
        &mut self,
        error: Diagnostic,
        value: &str,
        ty: ValueType,
        unpack: bool,
    ) -> Diagnostic {
        if !unpack && self.supports_copy(ty) {
            error.with_help(format!("Use {value}.copy() for an independent copy."))
        } else {
            error.with_help("Read the value here instead of storing it.")
        }
    }

    pub(super) fn text(&self, range: &Range<u32>) -> &'b str {
        &self.body.source.text()[range.start as usize..range.end as usize]
    }

    fn error(&self, code: &'static str, place: &Place, message: String) -> Diagnostic {
        Diagnostic::error(code, message).at(Span::new(self.body.source, place.range.clone()))
    }

    fn loop_error(
        &self,
        place: &Place,
        iterable: Node<'a>,
        message: String,
        cause: impl Into<String>,
    ) -> Diagnostic {
        let source = self.body.source;
        self.error("M3107", place, message)
            .with_related("loop variable", Span::new(source, place.variable.clone()))
            .with_related("iterable", Span::new(source, iterable.range()))
            .with_cause(cause.into())
    }
}

fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == NodeKind::Paren
        && let Some(inner) = nodes(node).next()
    {
        node = inner;
    }
    node
}
