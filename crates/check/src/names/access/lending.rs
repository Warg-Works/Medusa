//! Explain attempts to take lent storage or change a loop element without permission.
//! @spec FR-12

use super::{
    Lowering, Note, Place, Use, argument_value, assignment, nodes,
    origins::{Origin, Root},
};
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

/// The first restriction found when following a change back to its source.
enum ChangeLimit<'a> {
    Parameter(Place),
    View(Option<Place>, ValueType),
    Copied(Place, Node<'a>),
    Key(Place, Node<'a>, &'static str),
    LentStore(Place, Node<'a>),
    Waits(&'static str),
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
                    if let Some(place) = self.single_address(target)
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
        if place.name.contains("[_]") {
            self.lending.indexed.push((place.clone(), ty));
            return true;
        }
        if let Some(error) = self.named_take_refusal(place, ty, unpack) {
            self.refuse(place.site, error);
            return true;
        }
        false
    }

    fn named_take_refusal(
        &mut self,
        place: &Place,
        ty: ValueType,
        unpack: bool,
    ) -> Option<Diagnostic> {
        let root = self.text(&place.variable);
        let written = self.text(&place.range);
        let part = unpack || place.name.contains(['.', '[']);
        let error = if let Some(&iterable) = self.body.access.iterations.get(&place.variable.start)
            && let Some((iterable, access)) = self.element_access(place.variable.start, iterable)
            && !matches!(access, ElementAccess::Copied)
        {
            let collection = self
                .origins(iterable)
                .into_iter()
                .find_map(|origin| origin.place)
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
            if let Some(help) =
                self.move_iteration_help(root, self.body.access.iterations[&place.variable.start])
            {
                error = error.with_help(help);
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
            return None;
        };
        Some(error)
    }

    fn move_iteration_help(&self, element: &str, iterable: Node<'a>) -> Option<String> {
        let iterable = unparenthesized(iterable);
        let mut arms = Vec::new();
        let mut names = Vec::new();
        for origin in self.origins(iterable) {
            let place = origin.address()?;
            if place.name.contains(['.', '[']) || !self.may_give(place) {
                return None;
            }
            let name = self.text(&place.variable);
            // Insert before the name, inside any parentheses around this arm.
            arms.push(place.range.start - iterable.range().start);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if arms.is_empty() {
            return None;
        }
        let mut source = iterable.text().to_owned();
        arms.sort_unstable();
        arms.dedup();
        for at in arms.into_iter().rev() {
            source.insert_str(at as usize, "move ");
        }
        let names = names.join(" or ");
        Some(format!(
            "Use for {element} in {source} to take each {element}. You cannot use {names} afterward."
        ))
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
        self.refuse(place.site, error);
    }

    fn loop_change(&mut self, place: &Place, iterable: Node<'a>, access: ElementAccess) {
        let root = self.text(&place.variable);
        let changed = self.place_spelling(place);
        let error = match access {
            ElementAccess::Copied => {
                let collection = iterable.text();
                let list = self
                    .body
                    .type_state(iterable)
                    .answer()
                    .is_ok_and(|ty| self.body.types.list_element(&ty).is_some());
                let indexed = list && unparenthesized(iterable).kind() == NodeKind::Name;
                let mut error = self
                    .error(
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
                    ));
                let owner = indexed.then(|| self.single_address(iterable)).flatten();
                let help = if let Some(owner) = owner.filter(|owner| !self.may_change(owner)) {
                    if let Some(parameter) = self.parameter_change(&owner, false) {
                        error.help = parameter.help;
                        self.refuse(place.site, error);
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
                error.with_help(help)
            }
            ElementAccess::Key(cause) => self
                .loop_error(place, iterable, format!("Cannot change {root}"), cause)
                .with_help("Store the changed value in a new local variable."),
            ElementAccess::Lent => {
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
        };
        self.refuse(place.site, error);
    }

    pub(super) fn element_access(
        &mut self,
        binding: u32,
        iterable: Node<'a>,
    ) -> Option<(Node<'a>, ElementAccess)> {
        let types = self.body.types;
        let ty = self.body.type_state(iterable).answer().ok()?;
        if types.has_head(&ty, "generator") {
            return None;
        }
        let origin = self
            .origins(iterable)
            .into_iter()
            .find(|origin| !origin.gives() || self.view_permission(ty).is_some())?;
        let iterable = if origin.chosen {
            origin.site
        } else {
            unparenthesized(iterable)
        };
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

    pub(super) fn check_origin_change(
        &mut self,
        origin: &Origin<'a>,
        place: Option<&Place>,
        site: Node<'a>,
        written: &Range<u32>,
        change: ChangeKind,
    ) {
        let mut sources = Vec::new();
        let limit = self.change_limit(origin, change, &mut sources);
        if !sources.is_empty() {
            self.effects
                .change_sources
                .entry(site.id())
                .or_default()
                .extend(sources);
        }
        let Some(limit) = limit else {
            return;
        };
        match limit {
            ChangeLimit::Parameter(mut owner) => {
                owner.range = written.clone();
                owner.site = site.id();
                if let Some(place) = place
                    && self
                        .body
                        .access
                        .iterations
                        .contains_key(&place.variable.start)
                {
                    self.loop_parameter_change(place, &owner, None);
                } else {
                    if let Some(error) =
                        self.parameter_change(&owner, !matches!(change, ChangeKind::Part))
                    {
                        self.refuse(site.id(), error);
                    }
                }
            }
            ChangeLimit::View(owner, ty) => {
                if let Some(mut owner) = owner {
                    if let Some(place) = place
                        && owner.variable != place.variable
                        && self
                            .body
                            .access
                            .iterations
                            .contains_key(&place.variable.start)
                    {
                        self.loop_parameter_change(place, &owner, Some(ty));
                        return;
                    }
                    owner.range = written.clone();
                    owner.site = site.id();
                    let name = self.text(&owner.variable);
                    let error = self
                        .error("M3106", &owner, format!("Cannot change parameter {name}"))
                        .with_related(
                            "parameter",
                            Span::new(self.body.source, owner.variable.clone()),
                        );
                    let (cause, help) = self.view_help(ty, Some(&owner));
                    self.refuse(site.id(), error.with_cause(cause).with_help(help));
                } else {
                    let (cause, help) = self.view_help(ty, None);
                    let error = Diagnostic::error(
                        "M3106",
                        format!(
                            "Cannot change {} through a view that only reads",
                            self.text(written)
                        ),
                    )
                    .at(Span::new(self.body.source, written.clone()))
                    .with_cause(cause)
                    .with_help(help);
                    self.refuse(site.id(), error);
                }
            }
            ChangeLimit::Copied(mut owner, iterable) => {
                owner.range = written.clone();
                owner.site = site.id();
                self.loop_change(&owner, iterable, ElementAccess::Copied);
            }
            ChangeLimit::LentStore(mut owner, iterable) => {
                owner.range = written.clone();
                owner.site = site.id();
                self.loop_change(&owner, iterable, ElementAccess::Lent);
            }
            ChangeLimit::Key(mut owner, iterable, cause) => {
                owner.range = written.clone();
                owner.site = site.id();
                self.loop_change(&owner, iterable, ElementAccess::Key(cause));
            }
            ChangeLimit::Waits(module) => self.effects.obstacles.push(crate::Undecided {
                range: written.clone(),
                module,
            }),
        }
    }

    fn change_limit(
        &mut self,
        origin: &Origin<'a>,
        change: ChangeKind,
        sources: &mut Vec<u32>,
    ) -> Option<ChangeLimit<'a>> {
        let mut work = Vec::<(Origin<'a>, Option<ValueType>)>::new();
        let mut seen = std::collections::HashSet::new();
        let mut current = Some((origin, change, None));
        loop {
            let owned;
            let (origin, change, iterable_ty) = if let Some(next) = current.take() {
                next
            } else {
                let (next, ty) = work.pop()?;
                owned = next;
                (&owned, ChangeKind::Part, ty)
            };
            let place = origin.place.as_ref();
            let view_at_root = origin.view_at_root
                || (origin.view.is_none() && place.is_some_and(|p| !p.name.contains(['.', '['])));
            let view = origin.view.or_else(|| {
                (!origin.formed_slice)
                    .then(|| self.view_permission(iterable_ty?))
                    .flatten()
            });
            // The read-only slice of a variadic parameter is implicit, not an
            // annotation the caller can replace with `slice[write T]`.
            if matches!(origin.root, Root::Binding)
                && let Some(place) = place.filter(|p| self.variadic_parameter(p))
            {
                return Some(ChangeLimit::Parameter(place.clone()));
            }
            if let Some((ty, false)) = view {
                let root = place.filter(|_| view_at_root);
                if let Some(root) = root
                    && self.parameter_word(root).is_none()
                    && !self
                        .body
                        .access
                        .iterations
                        .contains_key(&root.variable.start)
                {
                    return Some(ChangeLimit::Waits("M29"));
                }
                return Some(ChangeLimit::View(
                    root.filter(|p| self.parameter_word(p).is_some()).cloned(),
                    ty,
                ));
            }
            match origin.root {
                Root::Waits(module) => return Some(ChangeLimit::Waits(module)),
                Root::Fresh | Root::Moved(_) => continue,
                Root::Extremum(_, args) => {
                    let start = work.len();
                    for input in nodes(args).filter_map(argument_value) {
                        work.extend(self.origins(input).into_iter().map(|origin| (origin, None)));
                    }
                    work[start..].reverse();
                    continue;
                }
                Root::Binding => {}
            }
            let Some(place) = place else { continue };
            if let Some(&iterable) = self.body.access.iterations.get(&place.variable.start)
                && let Some((source, access)) = self.element_access(place.variable.start, iterable)
            {
                match access {
                    ElementAccess::Copied if matches!(change, ChangeKind::Part) => {
                        return Some(ChangeLimit::Copied(place.clone(), iterable));
                    }
                    ElementAccess::Copied => {}
                    ElementAccess::Key(cause) => {
                        return Some(ChangeLimit::Key(place.clone(), source, cause));
                    }
                    ElementAccess::Lent if matches!(change, ChangeKind::WholeStore) => {
                        return Some(ChangeLimit::LentStore(place.clone(), source));
                    }
                    ElementAccess::Lent => {
                        if seen.insert(iterable.id()) {
                            let ty = self.body.type_state(iterable).answer().ok();
                            work.extend(
                                self.origins(iterable)
                                    .into_iter()
                                    .rev()
                                    .map(|origin| (origin, ty)),
                            );
                        }
                    }
                }
            } else {
                sources.push(place.variable.start);
                if !self.may_change(place)
                    && !(view_at_root && view.is_some() && self.parameter_word(place) == Some(None))
                    && self.parameter_word(place).is_some()
                {
                    return Some(ChangeLimit::Parameter(place.clone()));
                }
            }
        }
    }

    fn loop_parameter_change(&mut self, place: &Place, owner: &Place, ty: Option<ValueType>) {
        let root = self.text(&place.variable);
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
            );
        let error = if let Some(ty) = ty {
            let (cause, help) = self.view_help(ty, Some(owner));
            report.with_cause(cause).with_help(help)
        } else {
            let report = report.with_cause(format!(
                "Changing {root} would change the parameter {collection}."
            ));
            if self.variadic_parameter(owner) {
                report.with_help("Store the changed value in a new local variable.")
            } else {
                report
                    .with_help(format!(
                        "Use write {collection} to change the caller's value."
                    ))
                    .with_help(format!(
                        "Use owned {collection} to take the value from the caller."
                    ))
            }
        };
        self.refuse(place.site, error);
    }

    fn view_help(&self, ty: ValueType, owner: Option<&Place>) -> (String, String) {
        let parameter = owner.and_then(|p| self.body.access.parameters.get(&p.variable.start));
        let shown = parameter.and_then(|p| p.annotation).map_or_else(
            || default_type_spelling(&self.body.types.display(&ty)),
            |ty| ty.text().to_owned(),
        );
        if let Some(parameter) = parameter {
            let name = parameter.name.text();
            let writable = shown.replacen('[', "[write ", 1);
            (
                format!("The type {shown} of {name} only allows reads."),
                format!("Use {name}: {writable} to change the caller's values."),
            )
        } else {
            (
                format!("The type {shown} only allows reads."),
                "Store the changed value in a new local variable.".to_owned(),
            )
        }
    }

    pub(super) fn iteration_remainder(
        &mut self,
        loop_node: Node<'a>,
        pattern: Node<'a>,
        iterable: Node<'a>,
    ) {
        let iterable = unparenthesized(iterable);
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
        let origins = self.origins(iterable);
        if !generator && (self.view_permission(ty).is_some() || !origins.iter().all(Origin::gives))
        {
            return;
        }
        let addressed = if origins.len() == 1 {
            match origins[0].root {
                Root::Moved(value) => self.single_address(value),
                Root::Binding if generator => self.single_address(iterable),
                _ => None,
            }
        } else {
            None
        };
        let rest = match addressed {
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

    fn parameter_change(&mut self, place: &Place, whole: bool) -> Option<Diagnostic> {
        let parameter = self
            .body
            .access
            .parameters
            .get(&place.variable.start)
            .copied()?;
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
            return None;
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
        Some(error)
    }

    fn may_change(&self, place: &Place) -> bool {
        !self.variadic_parameter(place)
            && self
                .parameter_word(place)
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

    fn lending_extremum(
        &mut self,
        base: Node<'a>,
        args: Node<'a>,
        range: Range<u32>,
        ty: ValueType,
    ) -> Diagnostic {
        let source = self.body.source;
        let call = self.text(&range);
        let mut error = Diagnostic::error("M3107", format!("Cannot move the result of {call}"))
            .at(Span::new(source, range.clone()))
            .with_cause(format!("{} lends the selected value.", base.text()));
        for arg in nodes(args).filter_map(argument_value) {
            let arg = unparenthesized(arg);
            let related = self
                .single_address(arg)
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
        error
    }

    pub(super) fn unnamed_take(
        &mut self,
        origin: &Origin<'a>,
        range: &Range<u32>,
        ty: ValueType,
        role: Use,
    ) -> Option<Diagnostic> {
        if origin.formed_slice {
            return None;
        }
        if let Some((declaration, owner)) = &origin.destructor {
            return Some(super::super::moves::destructor(
                self.body.source,
                range,
                declaration,
                owner,
                origin.arm_spelling.as_deref(),
            ));
        }
        if let Root::Extremum(base, args) = origin.root {
            return Some(self.lending_extremum(base, args, origin.written.clone(), ty));
        }
        let collection = origin.indexed.clone()?;
        let source = self.body.source;
        let value = origin
            .arm_spelling
            .as_deref()
            .unwrap_or_else(|| self.text(range));
        let owner = self.text(&collection).trim_end();
        if matches!(role, Use::InvokeOnce(_)) {
            return Some(
                Diagnostic::error("M3107", format!("Cannot call {value} inside {owner}"))
                    .at(Span::new(source, range.clone()))
                    .with_related("collection", Span::new(source, collection))
                    .with_cause("The call uses the callable up, and indexing only lends it."),
            );
        }
        let error = Diagnostic::error("M3107", format!("Cannot move {value} out of {owner}"))
            .at(Span::new(source, range.clone()))
            .with_related("collection", Span::new(source, collection))
            .with_cause(format!(
                "Indexing lends the element. It still belongs to {owner}."
            ));
        Some(self.copy_help(error, value, ty, false))
    }

    pub(super) fn finish_lending(&mut self) {
        for (place, ty) in std::mem::take(&mut self.lending.indexed) {
            let swapped = self.lending.swaps.get(&place.range);
            if matches!(swapped, Some(None)) {
                continue;
            }
            let taken = self.text(&place.range);
            let mut error = self.indexed_error(&place);
            let target = self.lending.assigned.get(&place.range).copied();
            let change = target.and_then(|target| {
                let binding = self
                    .single_address(target)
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
            self.refuse(place.site, error);
        }
    }

    pub(super) fn handover_refusal(
        &mut self,
        origin: &Origin<'a>,
        place: &Place,
        ty: ValueType,
    ) -> Option<Diagnostic> {
        if let Some(Note::Destructor {
            declaration, owner, ..
        }) = &place.destructor
        {
            return Some(super::super::moves::destructor(
                self.body.source,
                &place.range,
                declaration,
                owner,
                origin.arm_spelling.as_deref(),
            ));
        }
        if place.name.contains("[_]") {
            let value = self.place_spelling(place);
            let error = self.indexed_error(place);
            return Some(if self.supports_copy(ty) {
                error.with_help(format!("Use {value}.copy() to keep an independent copy."))
            } else {
                error.with_help("Read the value here instead of storing it.")
            });
        }
        self.named_take_refusal(place, ty, false)
    }

    fn indexed_error(&self, place: &Place) -> Diagnostic {
        let root = self.text(&place.variable);
        let name = self.place_spelling(place);
        self.error("M3107", place, format!("Cannot move {name} out of {root}"))
            .with_related(
                "collection",
                Span::new(self.body.source, place.variable.clone()),
            )
            .with_cause(format!(
                "Indexing lends the element. It still belongs to {root}."
            ))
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

/// Use the language's usual spellings when no written annotation is available.
fn default_type_spelling(ty: &str) -> String {
    let mut out = String::new();
    let mut start = 0;
    for (at, ch) in ty.char_indices() {
        if ch.is_alphanumeric() || ch == '_' {
            continue;
        }
        out.push_str(default_scalar(&ty[start..at]));
        out.push(ch);
        start = at + ch.len_utf8();
    }
    out.push_str(default_scalar(&ty[start..]));
    out
}

fn default_scalar(word: &str) -> &str {
    match word {
        "i64" => "int",
        "f64" => "float",
        _ => word,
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
