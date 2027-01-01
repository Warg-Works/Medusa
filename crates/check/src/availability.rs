//! Report source forms reserved for later release milestones.

use crate::{
    has_syntax_error,
    names::{import_names, nodes, tokens, words},
};
use report::{Diagnostic, Source, Span};
use std::{ops::Range, sync::Arc};
use syntax::{Element, Node, NodeKind};

/// The source span, spelling and release explanation for a known form.
struct Later<'a> {
    place: Range<u32>,
    spelling: &'a str,
    cause: &'static str,
}

const PLACEMENT: &str = "GPU placement variants and regions are planned for milestone B.";
const GRAPHICS: &str =
    "Graphics shaders are planned for Vulkan in milestone D and Direct3D 12 in milestone E.";
const FOREIGN: &str = "Foreign interfaces are planned for milestone C.";
const FP8: &str = "FP8 types are planned for milestone D.";

pub(super) fn check(
    source: &Arc<Source>,
    root: Node<'_>,
    errors: &[u32],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut pending = vec![(root, false)];
    while let Some((node, in_type)) = pending.pop() {
        if node.kind() == NodeKind::Error {
            continue;
        }
        let allows_budget = nodes(node)
            .filter(|part| part.kind() == NodeKind::Attribute)
            .filter_map(attribute_path)
            .any(|path| {
                let mut names = words(path);
                names
                    .next()
                    .is_some_and(|name| matches!(name.text(), "test" | "property" | "bench"))
                    && names.next().is_none()
            });
        if node.kind() != NodeKind::Attribute
            && let Some(later) = later_form(node, in_type)
            && !has_syntax_error_at(&later.place, errors)
        {
            diagnostics.push(unsupported(source, later));
        }
        if in_type {
            for option in tensor_options(node) {
                if !has_syntax_error(option, errors) {
                    diagnostics.push(unsupported(
                        source,
                        Later {
                            place: option.range(),
                            spelling: option.text(),
                            cause: PLACEMENT,
                        },
                    ));
                }
            }
        }
        if node.kind() == NodeKind::Import
            && words(node).next().is_some_and(|word| word.text() == "from")
            && nodes(node).any(|part| part.kind() == NodeKind::Path && part.text() == "std")
        {
            for name in import_names(node) {
                if let Some(cause) = library_cause(name.text())
                    && !has_syntax_error_at(&name.range(), errors)
                {
                    diagnostics.push(unsupported(
                        source,
                        Later {
                            place: name.range(),
                            spelling: name.text(),
                            cause,
                        },
                    ));
                }
            }
        }
        let mut token = "";
        for part in node.children() {
            match part {
                Element::Token(t) => token = t.text(),
                Element::Node(child) if child.kind() == NodeKind::Attribute => {
                    if !has_syntax_error(child, errors)
                        && let Some(diagnostic) = attribute(source, child, allows_budget)
                    {
                        diagnostics.push(diagnostic);
                    }
                }
                Element::Node(child) => {
                    let ty = in_type
                        || match node.kind() {
                            NodeKind::Alias | NodeKind::Type => matches!(token, ":" | "="),
                            NodeKind::Parameter
                            | NodeKind::Constant
                            | NodeKind::Field
                            | NodeKind::Binding
                            | NodeKind::Generic => token == ":",
                            NodeKind::Function => token == "->",
                            NodeKind::Enum => token == "as",
                            NodeKind::FunctionType => true,
                            _ => false,
                        };
                    pending.push((child, ty));
                    token = "";
                }
            }
        }
    }
}

fn has_syntax_error_at(place: &Range<u32>, errors: &[u32]) -> bool {
    errors
        .get(errors.partition_point(|&offset| offset < place.start))
        .is_some_and(|&offset| offset < place.end)
}

fn unsupported(source: &Arc<Source>, later: Later<'_>) -> Diagnostic {
    Diagnostic::error(
        "M8005",
        format!("{} is unsupported in this release", later.spelling),
    )
    .at(Span::new(source, later.place))
    .with_cause(later.cause)
}

pub(super) fn fp8_cast(source: &Arc<Source>, callee: Node<'_>) -> Option<Diagnostic> {
    fp8(callee.text()).then(|| {
        unsupported(
            source,
            Later {
                place: callee.range(),
                spelling: callee.text(),
                cause: FP8,
            },
        )
    })
}

fn fp8(name: &str) -> bool {
    matches!(name, "f8e5m2" | "f8e4m3fn")
}

/// These named tensor options describe placement, not value-name references.
pub(super) fn tensor_option(node: Node<'_>) -> bool {
    node.kind() == NodeKind::Argument
        && words(node)
            .next()
            .is_some_and(|name| matches!(name.text(), "device" | "layout"))
}

pub(super) fn tensor_options(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut parts = nodes(node);
    let tensor = node.kind() == NodeKind::Chain
        && parts
            .next()
            .is_some_and(|base| base.kind() == NodeKind::Name && base.text() == "tensor");
    parts
        .filter(move |part| tensor && part.kind() == NodeKind::Brackets)
        .flat_map(nodes)
        .filter(|&part| tensor_option(part))
}

fn attribute_path(node: Node<'_>) -> Option<Node<'_>> {
    nodes(node).find(|part| part.kind() == NodeKind::Path)
}

fn attribute(source: &Arc<Source>, node: Node<'_>, allows_budget: bool) -> Option<Diagnostic> {
    let path = attribute_path(node)?;
    let name = words(path)
        .map(|part| part.text())
        .collect::<Vec<_>>()
        .join(".");
    let cause = match name.as_str() {
        "proc_macro" => "Procedural macros are planned for milestone F.",
        "vertex" => {
            "Vertex shaders are planned for Vulkan in milestone D and Direct3D 12 in milestone E."
        }
        "fragment" | "geometry" | "tess_control" | "tess_eval" | "mesh" | "task" | "binding"
        | "location" | "builtin" => GRAPHICS,
        "target" | "no_transfer" => PLACEMENT,
        "priority" | "state" => {
            "Scheduling priorities and user interfaces are planned for milestone H."
        }
        "jit" | "reflect" | "traced" => {
            "Run-time and compile-time code are planned for milestone F."
        }
        "link" | "python.export" => FOREIGN,
        "label" | "specializes" => "Specialization is planned for milestone C.",
        "compare" => "Benchmark comparison is planned for milestone B.",
        "budget" if !allows_budget || device_budget(node) => {
            "Planner and device budgets are planned for milestone B."
        }
        "align" | "bench" | "broadcast" | "budget" | "builder" | "kernel" | "linear" | "math"
        | "operator" | "owns" | "property" | "repr" | "test" => return None,
        _ => {
            return Some(
                Diagnostic::error("M8006", format!("Unknown attribute @{name}"))
                    .at(Span::new(source, node.range())),
            );
        }
    };
    Some(unsupported(
        source,
        Later {
            place: node.range(),
            spelling: node.text(),
            cause,
        },
    ))
}

fn device_budget(attribute: Node<'_>) -> bool {
    nodes(attribute)
        .find(|part| part.kind() == NodeKind::Arguments)
        .is_some_and(|args| {
            nodes(args)
                .filter(|arg| arg.kind() == NodeKind::Argument)
                .filter_map(|arg| words(arg).next())
                .any(|name| matches!(name.text(), "launches" | "transfer_bytes" | "device_bytes"))
        })
}

fn later_form(node: Node<'_>, in_type: bool) -> Option<Later<'_>> {
    use NodeKind::*;
    let (place, spelling, cause) = match node.kind() {
        Name if in_type && fp8(node.text()) => (node.range(), node.text(), FP8),
        Prefix
            if tokens(node)
                .next()
                .is_some_and(|word| word.text() == "comptime") =>
        {
            let word = tokens(node).next()?;
            (
                word.range(),
                word.text(),
                "Compile-time expressions are planned for milestone F.",
            )
        }
        Function | FunctionType | Impl => {
            let word = words(node).next()?;
            let cause = match word.text() {
                "extern" => FOREIGN,
                "comptime" => "Compile-time functions are planned for milestone F.",
                "impl" => "Implementation blocks are planned for milestone C.",
                _ => return None,
            };
            (word.range(), word.text(), cause)
        }
        Builder => {
            let head = nodes(node).next()?;
            (
                head.range(),
                head.text(),
                "Declarative blocks are planned for milestone H.",
            )
        }
        Import => {
            let path = nodes(node).find(|part| part.kind() == Path)?;
            let cause = library(path)?;
            (path.range(), path.text(), cause)
        }
        Parameters => {
            let mut direct = tokens(node);
            direct.find(|token| token.text() == "(")?;
            let name = direct.next().filter(|token| token.text() == "target")?;
            direct.next().filter(|token| token.text() == "=")?;
            let target = direct.next().filter(|token| token.text() == "gpu")?;
            (
                name.range().start..target.range().end,
                "target=gpu",
                PLACEMENT,
            )
        }
        Scope | For | Clause | Launch => {
            let mut parts = node.children();
            let on = parts.find_map(|part| match part {
                Element::Token(token) if token.text() == "on" => Some(token),
                _ => None,
            })?;
            let Element::Node(target) = parts.next()? else {
                return None;
            };
            let path = if target.kind() == Chain {
                nodes(target).next()?
            } else {
                target
            };
            let device = words(path).next()?.text();
            if node.kind() == Launch {
                let supported = device == "gpu"
                    && words(path)
                        .nth(1)
                        .is_none_or(|backend| backend.text() == "nvidia")
                    && words(path).nth(2).is_none();
                if supported {
                    return None;
                }
                (
                    target.range(),
                    target.text(),
                    "Additional launch targets are planned for milestones B and E.",
                )
            } else if device == "gpu" {
                (on.range().start..target.range().end, "on gpu", PLACEMENT)
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(Later {
        place,
        spelling,
        cause,
    })
}

fn library(path: Node<'_>) -> Option<&'static str> {
    let mut names = words(path);
    if names.next()?.text() != "std" {
        return None;
    }
    library_cause(names.next()?.text())
}

fn library_cause(name: &str) -> Option<&'static str> {
    Some(match name {
        "syntax" | "eval" => "Compiler libraries are planned for milestone F.",
        "ffi" | "service" | "grad" | "data" | "random" | "linalg" => {
            "This library is planned for milestone C."
        }
        "ml" | "distributed" => "This library is planned for milestone G.",
        "graphics" => "The graphics library is planned for milestone D.",
        _ => return None,
    })
}
