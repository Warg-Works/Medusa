//! Find writes to a constant through a binding, field or index.

use super::{Body, members::index_result, nodes, words};
use report::{Diagnostic, Span};
use syntax::{Element, Node, NodeKind, Token};

impl<'a> Body<'a, '_> {
    pub(super) fn constant_assignment(&mut self, assignment: Node<'a>) -> bool {
        use NodeKind::{List, Tuple};
        let mut syntax = assignment.children();
        let mut targets = Vec::new();
        for part in syntax.by_ref() {
            match part {
                Element::Node(target) => targets.push(target),
                Element::Token(op) if op.text().ends_with('=') => break,
                _ => {}
            }
        }
        let rhs = syntax.find_map(|part| match part {
            Element::Node(rhs) => Some(rhs),
            _ => None,
        });
        let mut rejected = false;
        targets.reverse();
        while let Some(target) = targets.pop() {
            if matches!(target.kind(), List | Tuple) {
                let start = targets.len();
                targets.extend(nodes(target));
                targets[start..].reverse();
                continue;
            }
            if let Some(base) = place_root(target)
                && let Some(declaration) = self.shadowed_constant(base.text())
            {
                self.constant_write(base, declaration, target.kind() == NodeKind::Name, rhs);
                rejected = true;
            }
        }
        rejected
    }

    pub(super) fn constant_append(&self, chain: Node<'a>) -> Option<(Token<'a>, Token<'a>)> {
        let mut parts = nodes(chain).peekable();
        let receiver = parts.next()?;
        let base = place_root(receiver)?;
        let origin = self.shadowed_constant(base.text())?;
        let mut ty = self.expression_type(receiver)?;
        while let Some(part) = parts.next() {
            match part.kind() {
                NodeKind::Brackets => ty = index_result(&ty, part)?,
                NodeKind::Member => {
                    let name = words(part).next()?.text();
                    if parts
                        .peek()
                        .is_some_and(|part| part.kind() == NodeKind::Arguments)
                    {
                        return (name == "append" && ty.starts_with("list["))
                            .then_some((base, origin));
                    }
                    ty = self.place_field_type(&ty, name)?;
                }
                _ => return None,
            }
        }
        None
    }

    pub(super) fn constant_write(
        &mut self,
        base: Token<'a>,
        origin: Token<'a>,
        reassign: bool,
        rhs: Option<Node<'a>>,
    ) {
        let name = base.text();
        let message = if reassign {
            format!("Cannot reassign {name}")
        } else {
            format!("Cannot write through {name}")
        };
        let mut error = Diagnostic::error("M2001", message)
            .at(Span::new(self.source, base.range()))
            .with_related("declared here", Span::new(self.source, origin.range()))
            .with_cause(format!("{name} is a constant."));
        if reassign && let Some(value) = rhs {
            error = error.with_help(format!("Use a new variable for {}.", value.text()));
        }
        self.checked.diagnostics.push(error);
    }
}

fn place_root(mut node: Node<'_>) -> Option<Token<'_>> {
    loop {
        match node.kind() {
            NodeKind::Name => return words(node).next(),
            NodeKind::Paren => node = nodes(node).next()?,
            NodeKind::Chain => {
                let mut parts = nodes(node);
                let base = parts.next()?;
                if !parts.all(|part| matches!(part.kind(), NodeKind::Brackets | NodeKind::Member)) {
                    return None;
                }
                node = base;
            }
            _ => return None,
        }
    }
}
