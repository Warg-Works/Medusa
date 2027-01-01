//! Lower structured control flow to source-located blocks with explicit exit edges.

use super::{Body, child, context::function_values, declaration_name, nodes, tokens};
use crate::{has_syntax_error, scalar::Known};
use report::{Diagnostic, Span};
use syntax::{Node, NodeKind};

type BlockId = usize;

/// A block's successors or its reason for ending the invocation.
enum Exit {
    Jump(BlockId),
    Test { yes: BlockId, no: BlockId },
    Return,
    Fallthrough,
    Stop,
}

/// Outcomes known before a branch executes; unknown preserves both successors.
enum Condition {
    Yes,
    No,
    Either,
    Stops,
}

/// The syntax attached to a block is also the source of its diagnostics.
struct Block<'a> {
    source: Node<'a>,
    exit: Exit,
}

/// Destinations for a loop's early exit and next iteration.
#[derive(Clone, Copy)]
struct LoopTargets {
    exit: BlockId,
    repeat: BlockId,
}

/// A source block waiting to be connected to its continuation.
struct Region<'a> {
    node: Node<'a>,
    entry: BlockId,
    next: BlockId,
    targets: Option<LoopTargets>,
}

/// Control-flow blocks of one function; back edges use the same block IDs as entries.
struct Graph<'a> {
    blocks: Vec<Block<'a>>,
    pending: Vec<Region<'a>>,
}

impl<'a> Graph<'a> {
    fn new(suite: Node<'a>, body: &Body<'a, '_>) -> (Self, BlockId) {
        use NodeKind::*;
        let mut graph = Self {
            blocks: vec![Block {
                source: suite,
                exit: Exit::Fallthrough,
            }],
            pending: Vec::new(),
        };
        let entry = graph.schedule(suite, 0, None);
        while let Some(Region {
            node,
            entry,
            next,
            targets,
        }) = graph.pending.pop()
        {
            let exit = match node.kind() {
                Suite => {
                    let statements: Vec<_> = nodes(node).collect();
                    let first = statements.into_iter().rev().fold(next, |next, statement| {
                        graph.schedule(statement, next, targets)
                    });
                    Exit::Jump(first)
                }
                If => {
                    let mut no = next;
                    let branches: Vec<_> = nodes(node)
                        .filter(|part| matches!(part.kind(), Else | ElseIf))
                        .collect();
                    for branch in branches.into_iter().rev() {
                        let yes = graph.suite(branch, next, targets);
                        no = if branch.kind() == Else {
                            yes
                        } else {
                            graph.push(branch, test(nodes(branch).next(), yes, no, body))
                        };
                    }
                    let yes = graph.suite(node, next, targets);
                    test(nodes(node).next(), yes, no, body)
                }
                Loop | While | For => {
                    let loop_targets = LoopTargets {
                        exit: next,
                        repeat: entry,
                    };
                    let yes = graph.suite(node, entry, Some(loop_targets));
                    match node.kind() {
                        Loop => Exit::Jump(yes),
                        While => test(nodes(node).next(), yes, next, body),
                        _ => Exit::Test { yes, no: next },
                    }
                }
                Scope => Exit::Jump(graph.suite(node, next, targets)),
                Assignment | Field => match loop_value(node) {
                    Some(value) => Exit::Jump(graph.schedule(value, next, targets)),
                    None => Exit::Jump(next),
                },
                Return => {
                    if let Some(value) = nodes(node).next() {
                        let returned = graph.push(node, Exit::Return);
                        Exit::Jump(graph.schedule(value, returned, targets))
                    } else {
                        Exit::Return
                    }
                }
                Break if nodes(node).any(|value| body.aborts.contains(&value.id())) => Exit::Stop,
                Break => targets.map_or(Exit::Stop, |targets| Exit::Jump(targets.exit)),
                Continue => targets.map_or(Exit::Stop, |targets| Exit::Jump(targets.repeat)),
                _ if body.aborts.contains(&node.id()) => Exit::Stop,
                _ => Exit::Jump(next),
            };
            graph.blocks[entry].exit = exit;
        }
        (graph, entry)
    }

    fn push(&mut self, source: Node<'a>, exit: Exit) -> BlockId {
        let id = self.blocks.len();
        self.blocks.push(Block { source, exit });
        id
    }

    fn schedule(&mut self, node: Node<'a>, next: BlockId, targets: Option<LoopTargets>) -> BlockId {
        let entry = self.push(node, Exit::Stop);
        self.pending.push(Region {
            node,
            entry,
            next,
            targets,
        });
        entry
    }

    fn suite(&mut self, node: Node<'a>, next: BlockId, targets: Option<LoopTargets>) -> BlockId {
        child(node, NodeKind::Suite).map_or(next, |suite| self.schedule(suite, next, targets))
    }

    fn reachable_exits(&self, entry: BlockId) -> impl Iterator<Item = &Block<'a>> {
        let mut seen = vec![false; self.blocks.len()];
        let mut pending = vec![entry];
        std::iter::from_fn(move || {
            while let Some(id) = pending.pop() {
                if std::mem::replace(&mut seen[id], true) {
                    continue;
                }
                let block = &self.blocks[id];
                match block.exit {
                    Exit::Jump(next) => pending.push(next),
                    Exit::Test { yes, no } => pending.extend([no, yes]),
                    _ => return Some(block),
                }
            }
            None
        })
    }
}

fn test<'a>(condition: Option<Node<'a>>, yes: BlockId, no: BlockId, body: &Body<'a, '_>) -> Exit {
    match decision(condition, body) {
        Condition::Yes => Exit::Jump(yes),
        Condition::No => Exit::Jump(no),
        Condition::Either => Exit::Test { yes, no },
        Condition::Stops => Exit::Stop,
    }
}

fn decision<'a>(condition: Option<Node<'a>>, body: &Body<'a, '_>) -> Condition {
    if condition.is_some_and(|node| body.aborts.contains(&node.id())) {
        return Condition::Stops;
    }
    match condition
        .and_then(|condition| body.known_value(condition))
        .and_then(Known::boolean)
    {
        Some(true) => Condition::Yes,
        Some(false) => Condition::No,
        None => Condition::Either,
    }
}

fn loop_value(node: Node<'_>) -> Option<Node<'_>> {
    nodes(node)
        .last()
        .filter(|value| value.kind() == NodeKind::Loop)
}

impl<'a> Body<'a, '_> {
    pub(super) fn loop_can_skip(&self, node: Node<'a>) -> bool {
        match node.kind() {
            NodeKind::For => true,
            NodeKind::While => !matches!(
                decision(nodes(node).next(), self),
                Condition::Stops | Condition::Yes
            ),
            _ => false,
        }
    }

    pub(super) fn flows_through(&mut self, node: Node<'a>) -> bool {
        if self.aborts.contains(&node.id()) {
            return false;
        }
        match node.kind() {
            NodeKind::Return | NodeKind::Break | NodeKind::Continue => false,
            NodeKind::Assignment | NodeKind::Field => {
                loop_value(node).is_none_or(|value| self.flows_through(value))
            }
            NodeKind::Suite
            | NodeKind::If
            | NodeKind::While
            | NodeKind::For
            | NodeKind::Loop
            | NodeKind::Scope => {
                if let Some(&result) = self.continuations.get(&node.id()) {
                    return result;
                }
                let (graph, entry) = Graph::new(node, self);
                let result = graph
                    .reachable_exits(entry)
                    .any(|block| matches!(block.exit, Exit::Fallthrough));
                self.continuations.insert(node.id(), result);
                result
            }
            _ => true,
        }
    }

    pub(super) fn check_returns(&mut self, function: Node<'a>) {
        let Some(name) = declaration_name(function) else {
            return;
        };
        let (annotation, expression) = function_values(function);
        let expected = match annotation {
            Some(node) => {
                let Some(ty) = self.types.annotation(node) else {
                    return;
                };
                ty
            }
            None => "unit".into(),
        };
        let declared = annotation.map_or("unit", Node::text);
        let signature = Span::new(
            self.source,
            annotation.map_or_else(|| name.range(), |node| node.range()),
        );
        let wrong_exit = |node: Node<'a>, value: Option<Node<'a>>, body: &mut Self| {
            if let Some(value) = value
                && (body.failed.contains(&value.id()) || body.aborts.contains(&value.id()))
            {
                return;
            }
            let actual = match value {
                Some(value) => body.type_for_contract(value, &expected),
                None => Some("unit".into()),
            };
            if let Some(actual) = actual
                && actual != expected
            {
                let place = value.map_or_else(
                    || {
                        tokens(node)
                            .next()
                            .map_or_else(|| node.range(), |word| word.range())
                    },
                    |value| value.range(),
                );
                body.checked.diagnostics.push(
                    Diagnostic::error(
                        "M2026",
                        format!(
                            "Function {} returns {actual}, expected {declared}",
                            name.text()
                        ),
                    )
                    .at(Span::new(body.source, place))
                    .with_related("Result declared here", signature.clone()),
                );
            }
        };
        if let Some(expression) = expression {
            wrong_exit(expression, Some(expression), self);
        } else if let Some(suite) = child(function, NodeKind::Suite) {
            let (graph, entry) = Graph::new(suite, self);
            for block in graph.reachable_exits(entry) {
                let node = block.source;
                match block.exit {
                    Exit::Return if !has_syntax_error(node, self.syntax_errors) => {
                        wrong_exit(node, nodes(node).next(), self);
                    }
                    Exit::Fallthrough
                        if expected.as_ref() != "unit"
                            && !has_syntax_error(node, self.syntax_errors) =>
                    {
                        self.checked.diagnostics.push(
                            Diagnostic::error(
                                "M2026",
                                format!(
                                    "Function {} can reach its end without returning {declared}",
                                    name.text()
                                ),
                            )
                            .at(Span::new(self.source, name.range()))
                            .with_related("Result declared here", signature.clone()),
                        );
                    }
                    _ => {}
                }
            }
        }
    }
}
