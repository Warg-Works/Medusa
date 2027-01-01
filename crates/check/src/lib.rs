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
    pub ty: Option<String>,
}

/// A value whose type is left to a named later compiler module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undecided {
    pub range: Range<u32>,
    pub module: &'static str,
}

/// The semantic results of checking one parsed source file.
pub struct Checked {
    pub diagnostics: Vec<Diagnostic>,
    occurrences: Occurrences,
    undecided: Vec<Undecided>,
    /// Source-located control flow and operations for each checked body.
    bodies: Vec<(Range<u32>, names::Graph)>,
}

impl Checked {
    fn display_types(&mut self, types: &types::TypeNames<'_>) {
        for (_, ty) in self.occurrences.0.values_mut() {
            if let Some(text) = types.display(ty) {
                *ty = text;
            }
        }
        for (_, graph) in &mut self.bodies {
            graph.display_types(types);
        }
        for diagnostic in &mut self.diagnostics {
            let texts = std::iter::once(&mut diagnostic.message)
                .chain(diagnostic.cause.iter_mut())
                .chain(&mut diagnostic.help)
                .chain(
                    diagnostic
                        .related
                        .iter_mut()
                        .map(|related| &mut related.label),
                );
            for text in texts {
                if let Some(display) = types.display(text) {
                    *text = display.to_string();
                }
            }
        }
    }

    /// Return operations in graph order across the checked bodies.
    pub fn operations(&self) -> Vec<Recorded> {
        self.bodies
            .iter()
            .flat_map(|(_, graph)| graph.recorded())
            .collect()
    }

    /// Return the canonical type of the name or literal covering this byte.
    pub fn type_at(&self, offset: u32) -> Option<&str> {
        let (_, (end, ty)) = self.occurrences.0.range(..=offset).next_back()?;
        (offset < *end).then_some(ty.as_ref())
    }

    /// Return the source places that still need a later type-checking module.
    pub fn undecided(&self) -> &[Undecided] {
        &self.undecided
    }
}

/// Check the tree using the original source. Parsing diagnostics stay in `parsed`.
pub fn check(source: &Arc<Source>, parsed: &Parsed) -> Checked {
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
        bodies: Vec::new(),
    };
    availability::check(source, root, &syntax_errors, &mut checked.diagnostics);
    names::check(source, root, &mut checked, &syntax_errors);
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
