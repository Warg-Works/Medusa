//! Check Medusa's context rules without changing the parsed source.

use report::{Diagnostic, Severity, Source, Span};
use std::sync::Arc;
use std::{collections::BTreeMap, ops::Range};
use syntax::{Element, Node, NodeKind, Parsed, Token, TokenKind};

mod availability;
mod conversion;
mod declarations;
mod inference;
mod names;
mod numbers;
mod scalar;
mod states;
mod types;
pub use names::Access;
pub use types::TypeId;

const CHECKER_GAP: &str = "M9002";

/// Types of source occurrences, separate from intermediate expression types.
#[derive(Default)]
struct Occurrences(BTreeMap<u32, (u32, types::ValueType)>);

impl Occurrences {
    fn record(&mut self, range: Range<u32>, ty: types::ValueType) {
        self.0.insert(range.start, (range.end, ty));
    }
}

/// An operation in a checked body's graph, after type inference has finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub range: Range<u32>,
    pub kind: &'static str,
    /// The type to compare when reading operations from this checked file.
    pub id: Option<TypeId>,
    /// A bounded spelling for people; different IDs can have the same spelling.
    pub ty: Option<String>,
}

/// A value whose type is left to a named later compiler module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undecided {
    pub range: Range<u32>,
    pub module: &'static str,
}

/// Storage to clean up at a scope exit or immediately before a replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    pub range: Range<u32>,
    /// An owner is `maybe` when it is present only on some paths or only if a dictionary entry exists.
    pub owners: Vec<(Range<u32>, String, &'static str)>,
}

/// The semantic results of checking one parsed source file.
pub struct Checked {
    pub diagnostics: Vec<Diagnostic>,
    occurrences: Occurrences,
    undecided: Vec<Undecided>,
    left_out: Vec<Undecided>,
    parameter_accesses: BTreeMap<u32, &'static str>,
    ownership: bool,
    /// Source-located control flow and operations for each checked body.
    bodies: Vec<(Range<u32>, names::Graph)>,
    types: types::Table,
    cleanup_types: std::collections::HashMap<TypeId, names::CleanupType>,
}

impl Checked {
    /// Whether checking failed inside Medusa rather than only rejecting the source.
    pub fn has_internal_fault(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|error| error.code == CHECKER_GAP)
    }

    /// Return operations in graph order across the checked bodies.
    pub fn operations(&self) -> Vec<Recorded> {
        names::Graph::recorded(&self.bodies, &self.types)
    }

    /// Return storage accesses in graph order.
    pub fn accesses(&self) -> Vec<Access> {
        names::Graph::accesses(&self.bodies)
    }

    /// Return the canonical type of the name or literal covering this byte.
    pub fn type_at(&self, offset: u32) -> Option<&str> {
        let (_, (end, ty)) = self.occurrences.0.range(..=offset).next_back()?;
        (offset < *end).then(|| self.types.display(*ty).as_ref())
    }

    /// Return the source places that still need a later type-checking module.
    pub fn undecided(&self) -> &[Undecided] {
        &self.undecided
    }

    /// The first reason, per function, that prevents its ownership check.
    pub fn left_out(&self) -> &[Undecided] {
        &self.left_out
    }

    /// The ownership contract of the parameter whose name begins at this byte.
    pub fn parameter_access(&self, offset: u32) -> Option<&'static str> {
        self.parameter_accesses.get(&offset).copied()
    }

    /// The cleanup schedule in source order; this does not run the destructors.
    pub fn exits(&self) -> Vec<Exit> {
        if self.ownership {
            names::cleanup_schedule(self)
        } else {
            Vec::new()
        }
    }
}

/// Check the tree using the original source. Parsing diagnostics stay in `parsed`.
pub fn check(source: &Arc<Source>, parsed: &Parsed) -> Checked {
    check_tree(source, parsed, true)
}

/// Check names and types without running the ownership stages.
pub fn types(source: &Arc<Source>, parsed: &Parsed) -> Checked {
    check_tree(source, parsed, false)
}

/// Only a testing build accepts the type-only switch used by compiler tests.
#[doc(hidden)]
pub fn check_for_cli(source: &Arc<Source>, parsed: &Parsed) -> Checked {
    if cfg!(feature = "testing")
        && std::env::var_os("MEDUSA_TEST_STAGE").is_some_and(|stage| stage == "types")
    {
        types(source, parsed)
    } else {
        check(source, parsed)
    }
}

fn check_tree(source: &Arc<Source>, parsed: &Parsed, ownership: bool) -> Checked {
    let mut diagnostics = Vec::new();
    let mut syntax_errors: Vec<_> = parsed
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .filter_map(|diagnostic| diagnostic.span.as_ref().map(|span| span.start))
        .collect();
    syntax_errors.sort_unstable();

    // A flat operator sequence can still make a deep tree. Keep the walk off the call stack.
    let root = parsed.tree.root();
    let mut levels = vec![(root.kind(), root.children())];
    while let Some((parent, children)) = levels.last_mut() {
        match children.next() {
            Some(Element::Node(node)) if node.kind() != NodeKind::Error => {
                if node.kind() == NodeKind::Parameters
                    && matches!(parent, NodeKind::Function | NodeKind::Variant)
                {
                    if intact_parameters(node, &syntax_errors) {
                        check_markers(source, node, &mut diagnostics);
                    }
                } else {
                    levels.push((node.kind(), node.children()));
                }
            }
            Some(_) => {}
            None => {
                levels.pop();
            }
        }
    }
    let mut checked = Checked {
        diagnostics,
        occurrences: Occurrences::default(),
        undecided: Vec::new(),
        left_out: Vec::new(),
        parameter_accesses: BTreeMap::new(),
        ownership,
        bodies: Vec::new(),
        types: types::Table::default(),
        cleanup_types: std::collections::HashMap::new(),
    };
    availability::check(source, root, &syntax_errors, &mut checked.diagnostics);
    names::check(source, root, &mut checked, &syntax_errors, ownership);
    checked
        .undecided
        .sort_unstable_by_key(|place| (place.range.start, place.range.end, place.module));
    checked.undecided.dedup();
    checked
}

fn has_syntax_error(node: Node<'_>, syntax_errors: &[u32]) -> bool {
    syntax_error_in(node.range(), syntax_errors)
}

fn syntax_error_in(range: Range<u32>, syntax_errors: &[u32]) -> bool {
    let next_error = syntax_errors.partition_point(|&start| start < range.start);
    syntax_errors
        .get(next_error)
        .is_some_and(|&start| start < range.end)
}

fn intact_parameters(parameters: Node<'_>, syntax_errors: &[u32]) -> bool {
    !has_syntax_error(parameters, syntax_errors)
        && matches!(parameters.children().last(), Some(Element::Token(token)) if token.text() == ")")
}

fn check_markers(source: &Arc<Source>, parameters: Node<'_>, diagnostics: &mut Vec<Diagnostic>) {
    let mut slash = None;
    let mut star = None;
    for element in parameters.children() {
        let Element::Node(parameter) = element else {
            continue;
        };
        if parameter.kind() != NodeKind::Parameter {
            continue;
        }
        for part in parameter.children() {
            let marker = match part {
                Element::Node(node) if node.kind() == NodeKind::Attribute => continue,
                Element::Token(token) if token.kind() == TokenKind::Punctuation => token,
                _ => break,
            };
            let (earlier, message) = match marker.text() {
                "/" => {
                    if let Some(first) = slash {
                        (Some(first), "Use / only once")
                    } else {
                        slash = Some(marker);
                        (star, "Place / before *")
                    }
                }
                "*" => {
                    let duplicate = star;
                    star.get_or_insert(marker);
                    (duplicate, "Use * only once")
                }
                _ => break,
            };
            if let Some(earlier) = earlier {
                diagnostics.push(marker_error(source, marker, message, earlier));
            }
        }
    }
}

fn marker_error(
    source: &Arc<Source>,
    marker: Token<'_>,
    message: &str,
    earlier: Token<'_>,
) -> Diagnostic {
    Diagnostic::error("M1012", message)
        .at(Span::new(source, marker.range()))
        .with_related(
            format!("Earlier {}", earlier.text()),
            Span::new(source, earlier.range()),
        )
}
