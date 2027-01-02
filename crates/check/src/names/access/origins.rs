//! Trace the value of each selectable arm through its projections.

use super::{Lowering, Note, Place, is_slice, nodes, tokens};
use crate::{scalar::Known, types::ValueType};
use std::ops::Range;
use syntax::{Node, NodeKind};

/// The value at the start of an address, before any fields, indices or views.
pub(super) enum Root<'a> {
    Binding,
    Fresh,
    Moved(Node<'a>),
    Extremum(Node<'a>, Node<'a>),
    Waits(&'static str),
}

/// A value and the route to it on one path. A lent value need not have an address.
pub(super) struct Origin<'a> {
    pub(super) site: Node<'a>,
    pub(super) root: Root<'a>,
    pub(super) place: Option<Place>,
    pub(super) written: Range<u32>,
    pub(super) arm_spelling: Option<String>,
    pub(super) indexed: Option<Range<u32>>,
    pub(super) formed_slice: bool,
    pub(super) view: Option<(ValueType, bool)>,
    pub(super) view_at_root: bool,
    pub(super) destructor: Option<(Range<u32>, Range<u32>)>,
    pub(super) chosen: bool,
}

impl Origin<'_> {
    pub(super) fn gives(&self) -> bool {
        matches!(self.root, Root::Fresh | Root::Moved(_))
            && self.indexed.is_none()
            && !self.formed_slice
            && self.destructor.is_none()
    }

    pub(super) fn address(&self) -> Option<&Place> {
        (!self.formed_slice)
            .then_some(self.place.as_ref())
            .flatten()
    }

    pub(super) fn access_place(&self, site: Node<'_>, written: &Range<u32>) -> Option<Place> {
        let mut place = self.place.clone()?;
        place.site = site.id();
        place.range = written.clone();
        if let Some(spelling) = &self.arm_spelling {
            place.arm = Some((site.range(), spelling.clone()));
        }
        Some(place)
    }
}

/// A projection suffix shared by every arm that reaches it.
struct Suffix<'a> {
    part: Node<'a>,
    next: Option<usize>,
    arm: Option<usize>,
}

impl<'a> Lowering<'_, 'a, '_> {
    pub(super) fn origins(&self, expression: Node<'a>) -> Vec<Origin<'a>> {
        let mut result = Vec::new();
        let mut suffixes = Vec::<Suffix<'a>>::new();
        let mut work = vec![(expression, None, None)];
        while let Some((node, suffix, arm)) = work.pop() {
            use NodeKind::*;
            let root = match node.kind() {
                Paren => {
                    if let Some(item) = nodes(node).next() {
                        let at = suffixes.len();
                        suffixes.push(Suffix {
                            part: node,
                            next: suffix,
                            arm: arm.map(Node::id),
                        });
                        work.push((item, Some(at), arm));
                        continue;
                    }
                    Root::Waits("M4")
                }
                Conditional => {
                    let mut parts = nodes(node);
                    if let (Some(first), Some(condition), Some(last)) =
                        (parts.next(), parts.next(), parts.next())
                    {
                        match self.body.known_value(condition).and_then(Known::boolean) {
                            Some(true) => work.push((first, suffix, Some(first))),
                            Some(false) => work.push((last, suffix, Some(last))),
                            None => work
                                .extend([(last, suffix, Some(last)), (first, suffix, Some(first))]),
                        }
                        continue;
                    }
                    Root::Waits("M4")
                }
                Match => {
                    let start = work.len();
                    work.extend(
                        crate::names::conditions::match_values(node)
                            .map(|value| (value, suffix, Some(value))),
                    );
                    if work.len() != start {
                        work[start..].reverse();
                        continue;
                    }
                    Root::Waits("M6")
                }
                Chain => {
                    let mut parts = nodes(node);
                    let Some(base) = parts.next() else {
                        result.push(self.root_origin(node, Root::Waits("M4"), arm.is_some()));
                        continue;
                    };
                    let parts: Vec<_> = parts.collect();
                    let call = parts.iter().rposition(|part| part.kind() == Arguments);
                    let start = call.map_or(0, |index| index + 1);
                    let mut next = suffix;
                    for &part in parts[start..].iter().rev() {
                        let at = suffixes.len();
                        suffixes.push(Suffix {
                            part,
                            next,
                            arm: None,
                        });
                        next = Some(at);
                    }
                    if let Some(call) = call {
                        let args = parts[call];
                        let mut origin =
                            self.call_origin(node, base, args, call == 0, arm.is_some());
                        origin.site = arm.unwrap_or(node);
                        self.apply_suffix(&mut origin, next, &suffixes);
                        result.push(origin);
                    } else {
                        work.push((base, next, arm));
                    }
                    continue;
                }
                Name if self.name(node).is_some() => Root::Binding,
                Prefix => {
                    let value = nodes(node).next();
                    match (tokens(node).next().map(|op| op.text()), value) {
                        (Some("move"), Some(value)) => Root::Moved(value),
                        (Some("write"), Some(value)) => {
                            work.push((value, suffix, arm));
                            continue;
                        }
                        (Some("borrow"), _) => Root::Waits("M29"),
                        _ => Root::Fresh,
                    }
                }
                Name | Literal | Interpolated | Tuple | List | Set | Dict | Generator | Binary
                | Comparison | Closure | Range | Builder | Reduction => Root::Fresh,
                File | Error | Suite | Group | Attribute | Modifier | Import | Constant
                | Function | Generics | Generic | Parameters | Parameter | Contract
                | FunctionType | DynType | Pack | Path | Alias | Type | Predicate | Record
                | Component | Trait | Impl | Enum | Variant | Field | Binding | Use | Include
                | Rename | Delegate | Assignment | Expression | Return | Break | Continue
                | Pass | Discard | Defer | If | ElseIf | Else | Loop | While | For | Arm
                | Scope | Placeholder | Pair | Clause | Member | Arguments | Argument
                | Brackets | Dimension | Step | Launch | Alternatives | Destructure => {
                    Root::Waits("M4")
                }
            };
            let mut origin = self.root_origin(node, root, arm.is_some());
            origin.site = arm.unwrap_or(node);
            self.apply_suffix(&mut origin, suffix, &suffixes);
            result.push(origin);
        }
        result
    }

    fn apply_suffix(
        &self,
        origin: &mut Origin<'a>,
        mut next: Option<usize>,
        suffixes: &[Suffix<'a>],
    ) {
        while let Some(index) = next {
            let step = &suffixes[index];
            if step.part.kind() == NodeKind::Paren {
                if origin.chosen && step.arm == Some(origin.site.id()) {
                    origin.written = step.part.range();
                    if let Some(spelling) = &mut origin.arm_spelling {
                        *spelling = format!("({spelling})");
                    }
                } else if !origin.chosen {
                    origin.written = step.part.range();
                }
            } else {
                self.project_origin(origin, step.part);
            }
            next = step.next;
        }
    }

    fn root_origin(&self, site: Node<'a>, root: Root<'a>, chosen: bool) -> Origin<'a> {
        Origin {
            site,
            place: if matches!(root, Root::Binding) {
                self.name(site)
            } else {
                None
            },
            root,
            written: site.range(),
            arm_spelling: chosen.then(|| site.text().to_owned()),
            indexed: None,
            formed_slice: false,
            view: None,
            view_at_root: false,
            destructor: None,
            chosen,
        }
    }

    pub(super) fn call_origin(
        &self,
        chain: Node<'a>,
        base: Node<'a>,
        args: Node<'a>,
        direct: bool,
        chosen: bool,
    ) -> Origin<'a> {
        let root = if direct
            && matches!(base.text(), "min" | "max")
            && !self.body.access.names.contains_key(&base.id())
            && !self.body.headers.contains_key(base.text())
        {
            Root::Extremum(base, args)
        } else {
            Root::Fresh
        };
        let mut origin = self.root_origin(chain, root, false);
        origin.chosen = chosen;
        origin.written.end = args.range().end;
        origin.arm_spelling = chosen.then(|| self.text(&origin.written).to_owned());
        origin
    }

    pub(super) fn project_origin(&self, origin: &mut Origin<'a>, part: Node<'a>) {
        let receiver = self.index_receiver(part);
        if origin.destructor.is_none()
            && let Some(declaration) = origin
                .place
                .as_ref()
                .and_then(|p| p.ty)
                .or(receiver)
                .and_then(|ty| self.body.records.destructor(ty))
        {
            if let Some(place) = &mut origin.place {
                place.destructor = Some(Note::Destructor {
                    declaration: declaration.clone(),
                    owner: origin.written.clone(),
                    spelling: None,
                });
            }
            origin.destructor = Some((declaration, origin.written.clone()));
        }
        if part.kind() == NodeKind::Brackets {
            if !origin.formed_slice
                && let Some((ty, write)) = receiver.and_then(|ty| self.view_permission(ty))
                && origin.view.is_none_or(|(_, earlier)| earlier)
            {
                origin.view = Some((ty, write));
                origin.view_at_root = origin
                    .place
                    .as_ref()
                    .is_some_and(|place| !place.name.contains(['.', '[']));
            }
            if is_slice(part) {
                origin.formed_slice = true;
            } else {
                origin.formed_slice = false;
                if receiver.is_some_and(|ty| !self.body.types.is_interned_tuple(&ty))
                    && origin.indexed.is_none()
                {
                    origin.indexed = Some(origin.written.clone());
                }
                if let Some(place) = &mut origin.place {
                    self.index(place, part);
                }
            }
        } else if part.kind() == NodeKind::Member {
            origin.formed_slice = false;
            if let Some(place) = &mut origin.place {
                self.field(place, part);
            }
        }
        origin.written.end = part.range().end;
        if let Some(spelling) = &mut origin.arm_spelling {
            spelling.push_str(part.text());
        }
    }

    pub(super) fn view_permission(&self, ty: ValueType) -> Option<(ValueType, bool)> {
        let types = self.body.types;
        let item = ["slice", "ref"]
            .iter()
            .find_map(|head| types.applied_part(&ty, head, 0))?;
        Some((ty, types.without_write(item) != item))
    }

    /// Resolve the address for operations that need one name, never infer ownership from it.
    pub(super) fn single_address(&self, expression: Node<'a>) -> Option<Place> {
        let mut origins = self.origins(expression);
        if origins.len() != 1 {
            return None;
        }
        let origin = origins.pop()?;
        let mut place = origin.address()?.clone();
        place.range = expression.range();
        Some(place)
    }
}
