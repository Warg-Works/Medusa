//! Check written copy contracts against the same type rules as storage accesses.

use crate::{
    names::{child, members::Records, nodes, words},
    syntax_error_in,
    types::{
        RuleParts, TypeNames, TypePosition, ValueType, builtin_name, scalar_type, type_positions,
    },
};
use report::{Diagnostic, Severity, Source, Span};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use syntax::{Node, NodeKind};

/// Whether an access copies, moves, or needs a later module to decide.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Copying {
    Copy,
    Move,
    Wait(&'static str),
}

pub(in crate::names) fn check_copy_contracts(
    source: &Arc<Source>,
    root: Node<'_>,
    types: &TypeNames<'_>,
    records: &Records<'_>,
    syntax_errors: &[u32],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut errors = syntax_errors.to_vec();
    errors.extend(diagnostics.iter().filter_map(|error| {
        (error.severity == Severity::Error).then_some(error.span.as_ref()?.start)
    }));
    errors.sort_unstable();
    let mut cache = HashMap::new();
    let mut generic_names = HashMap::<&str, usize>::new();
    let mut stack = vec![(root, false, false)];
    while let Some((node, callable_inputs, leaving)) = stack.pop() {
        if !leaving
            && (node.kind() == NodeKind::Error
                || (matches!(node.kind(), NodeKind::Function | NodeKind::Closure)
                    && syntax_error_in(node.range(), &errors)))
        {
            continue;
        }
        if let Some(generics) = child(node, NodeKind::Generics) {
            if leaving {
                for name in nodes(generics).filter_map(|parameter| words(parameter).next()) {
                    let count = generic_names
                        .get_mut(name.text())
                        .expect("entered generic scope");
                    *count -= 1;
                    if *count == 0 {
                        generic_names.remove(name.text());
                    }
                }
                continue;
            }
            for name in nodes(generics).filter_map(|parameter| words(parameter).next()) {
                *generic_names.entry(name.text()).or_default() += 1;
            }
            stack.push((node, false, true));
        }
        if node.kind() == NodeKind::Parameter {
            let mut words = words(node);
            if words.next().is_some_and(|word| word.text() == "copy") {
                let name = words.next();
                if (callable_inputs || name.is_some())
                    && let Some(ty_node) =
                        nodes(node).find(|part| part.kind() != NodeKind::Attribute)
                    && !syntax_error_in(node.range(), &errors)
                    && types.known_annotation(ty_node, |_| false)
                    && !type_positions(ty_node, TypePosition::Type).any(|(part, _)| {
                        generic_names.contains_key(part.text())
                            || types.failed_type_name(part.text())
                    })
                    && let Some(ty) = types.annotation(ty_node)
                    && copying(types, records, &mut cache, ty) == Copying::Move
                {
                    let written = ty_node.text();
                    let label = name.map_or_else(
                        || "an argument".to_owned(),
                        |name| format!("parameter {}", name.text()),
                    );
                    let suffix = name.map_or_else(String::new, |name| format!(" {}", name.text()));
                    let at = name.map_or_else(|| ty_node.range(), |name| name.range());
                    diagnostics.push(
                        Diagnostic::error(
                            "M3112",
                            format!("Cannot copy {label} of type {written}"),
                        )
                        .at(Span::new(source, at))
                        .with_cause(format!(
                            "Values of type {written} move, so a call cannot make a copy of one."
                        ))
                        .with_help(format!("Use read{suffix} to only read the caller's value."))
                        .with_help(format!("Use owned{suffix} to take the value over.")),
                    );
                }
            }
        }
        let start = stack.len();
        stack.extend(nodes(node).map(|part| {
            let inputs = (node.kind() == NodeKind::FunctionType
                && part.kind() == NodeKind::Parameters)
                || (callable_inputs && node.kind() == NodeKind::Parameters);
            (part, inputs, false)
        }));
        stack[start..].reverse();
    }
}

pub(super) fn copying(
    types: &TypeNames<'_>,
    records: &Records<'_>,
    cache: &mut HashMap<ValueType, Copying>,
    ty: ValueType,
) -> Copying {
    if let Some(&answer) = cache.get(&ty) {
        return answer;
    }
    let mut work = vec![ty];
    let mut seen = HashSet::new();
    let mut answer = Copying::Copy;
    while let Some(part) = work.pop() {
        if !seen.insert(part) {
            continue;
        }
        if scalar_type(builtin_name(&part))
            || matches!(part, ValueType::BOOL | ValueType::UNIT)
            || ["slice", "ref"].iter().any(|head| {
                types
                    .applied_part(&part, head, 0)
                    .is_some_and(|item| types.without_write(item) == item)
            })
        {
            continue;
        }
        if let Some(base) = types.distinct_base(&part) {
            work.push(base);
            continue;
        }
        let waits = if types.is_enum(&part) {
            Some("M6")
        } else {
            types.generic_nominal_head(&part).and_then(|head| {
                let base = types.named(&head);
                if types.is_enum(&base) {
                    Some("M6")
                } else {
                    records.is_record(&base).then_some("M7")
                }
            })
        };
        if let Some(module) = waits {
            // A later part may still force the whole value to move.
            answer = Copying::Wait(match answer {
                Copying::Wait(earlier) => earlier.min(module),
                _ => module,
            });
            continue;
        }
        match types.rule_parts(&part) {
            RuleParts::Option(item) => work.push(item),
            RuleParts::Union(items) => work.extend(items),
            RuleParts::Plain | RuleParts::Dyn(_) => {
                if let Some(parts) = types
                    .tuple_parts(&part)
                    .or_else(|| records.copy_fields(&part))
                {
                    work.extend(parts);
                } else {
                    cache.insert(ty, Copying::Move);
                    return Copying::Move;
                }
            }
        }
    }
    cache.insert(ty, answer);
    answer
}
