//! Flat syntax storage; node and token handles borrow it rather than owning subtrees.

use report::Source;
use std::{fmt, ops::Range, sync::Arc};

/// A production recognized by the parser.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NodeKind {
    File,
    Error,
    Suite,
    Group,
    Attribute,
    Modifier,
    Import,
    Constant,
    Function,
    Generics,
    Generic,
    Parameters,
    Parameter,
    Contract,
    FunctionType,
    DynType,
    Pack,
    Path,
    Alias,
    Type,
    Predicate,
    Record,
    Component,
    Trait,
    Impl,
    Enum,
    Variant,
    Field,
    Binding,
    Use,
    Include,
    Rename,
    Delegate,
    Assignment,
    Expression,
    Return,
    Break,
    Continue,
    Pass,
    Discard,
    Defer,
    If,
    ElseIf,
    Else,
    Loop,
    While,
    For,
    Reduction,
    Match,
    Arm,
    Scope,
    Builder,
    Name,
    Literal,
    Interpolated,
    Placeholder,
    Paren,
    Tuple,
    List,
    Set,
    Dict,
    Pair,
    Generator,
    Clause,
    Chain,
    Member,
    Arguments,
    Argument,
    Brackets,
    Dimension,
    Prefix,
    Binary,
    Comparison,
    Conditional,
    Closure,
    Range,
    Step,
    Launch,
    Alternatives,
    Destructure,
}

/// The kinds of raw tokens, including original whitespace and malformed text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenKind {
    Space,
    Newline,
    Comment,
    BlockComment,
    Doc,
    Continuation,
    Word,
    Number,
    String,
    BrokenString,
    StringOpen,
    StringText,
    StringClose,
    FieldOpen,
    FieldFormat,
    FieldClose,
    Punctuation,
    Invalid,
}

impl TokenKind {
    pub(crate) fn trivia(self) -> bool {
        matches!(
            self,
            Self::Space | Self::Newline | Self::Comment | Self::BlockComment | Self::Continuation
        )
    }
}

/// One lexical token's original byte interval.
pub(crate) struct RawToken {
    pub kind: TokenKind,
    pub start: u32,
    pub end: u32,
}

impl RawToken {
    pub fn range(&self) -> Range<u32> {
        self.start..self.end
    }

    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.start as usize..self.end as usize]
    }
}

/// One node in preorder; `next` skips its entire subtree.
struct Row {
    kind: NodeKind,
    tokens: Range<usize>,
    next: usize,
}

/// Every raw token of a file and a compact preorder index of its syntax nodes.
pub struct Tree {
    source: Arc<Source>,
    tokens: Vec<RawToken>,
    nodes: Vec<Row>,
}

/// A completed node before the builder has laid out its subtree.
pub(crate) struct Pending {
    pub kind: NodeKind,
    pub tokens: Range<usize>,
    children: Range<usize>,
}

/// A handle into a tree's flat node index.
#[derive(Clone, Copy)]
pub struct Node<'a> {
    tree: &'a Tree,
    index: usize,
}

/// A handle into a tree's raw tokens.
#[derive(Clone, Copy)]
pub struct Token<'a> {
    tree: &'a Tree,
    index: usize,
}

/// A non-trivia child of a syntax node.
#[derive(Clone, Copy)]
pub enum Element<'a> {
    Node(Node<'a>),
    Token(Token<'a>),
}

/// Builds node intervals bottom-up without copying or moving subtrees.
#[derive(Default)]
pub(crate) struct Builder {
    nodes: Vec<Pending>,
    children: Vec<usize>,
    pending: Vec<usize>,
}

impl Builder {
    pub fn mark(&self) -> usize {
        self.pending.len()
    }

    pub fn roots_since(&self, mark: usize) -> impl Iterator<Item = &Pending> + Clone {
        self.pending[mark..].iter().map(|&index| &self.nodes[index])
    }

    pub fn children(&self, node: &Pending) -> impl Iterator<Item = &Pending> + Clone {
        self.children[node.children.clone()]
            .iter()
            .map(|&index| &self.nodes[index])
    }

    pub fn finish(&mut self, mark: usize, kind: NodeKind, tokens: Range<usize>) {
        let begin = self.children.len();
        self.children.extend(self.pending.drain(mark..));
        self.pending.push(self.nodes.len());
        self.nodes.push(Pending {
            kind,
            tokens,
            children: begin..self.children.len(),
        });
    }

    pub fn tree(self, source: &Arc<Source>, tokens: Vec<RawToken>) -> Tree {
        let mut nodes: Vec<Row> = Vec::with_capacity(self.nodes.len());
        let mut visit = self.pending.first().copied();
        let mut stack = Vec::new();
        while let Some(index) = visit {
            let node = &self.nodes[index];
            stack.push((nodes.len(), node.children.clone()));
            nodes.push(Row {
                kind: node.kind,
                tokens: node.tokens.clone(),
                next: 0,
            });
            visit = loop {
                let Some((parent, children)) = stack.last_mut() else {
                    break None;
                };
                if let Some(child) = children.next() {
                    break Some(self.children[child]);
                }
                nodes[*parent].next = nodes.len();
                stack.pop();
            };
        }
        Tree {
            source: Arc::clone(source),
            tokens,
            nodes,
        }
    }
}

impl Tree {
    pub fn root(&self) -> Node<'_> {
        Node {
            tree: self,
            index: 0,
        }
    }

    pub fn tokens(&self) -> impl ExactSizeIterator<Item = Token<'_>> {
        (0..self.tokens.len()).map(|index| Token { tree: self, index })
    }
}

impl<'a> Node<'a> {
    /// A node's identity within this tree, including when it shares another node's byte range.
    pub fn id(self) -> usize {
        self.index
    }

    pub fn kind(self) -> NodeKind {
        self.tree.nodes[self.index].kind
    }

    pub fn range(self) -> Range<u32> {
        let range = &self.tree.nodes[self.index].tokens;
        let offset = self
            .tree
            .tokens
            .get(range.start)
            .map_or(self.tree.source.text().len() as u32, |token| token.start);
        let end = if range.is_empty() {
            offset
        } else {
            self.tree.tokens[range.end - 1].end
        };
        offset..end
    }

    pub fn text(self) -> &'a str {
        let range = self.range();
        &self.tree.source.text()[range.start as usize..range.end as usize]
    }

    pub fn children(self) -> impl Iterator<Item = Element<'a>> {
        self.parts().filter(|element| match element {
            Element::Node(_) => true,
            Element::Token(token) => !token.kind().trivia(),
        })
    }

    pub(crate) fn parts(self) -> impl Iterator<Item = Element<'a>> {
        let row = &self.tree.nodes[self.index];
        let mut raw = row.tokens.start;
        let mut nested = self.index + 1;
        std::iter::from_fn(move || {
            if nested < row.next {
                let child = &self.tree.nodes[nested];
                if raw == child.tokens.start {
                    let index = nested;
                    raw = child.tokens.end;
                    nested = child.next;
                    return Some(Element::Node(Node {
                        tree: self.tree,
                        index,
                    }));
                }
            }
            if raw >= row.tokens.end {
                return None;
            }
            let index = raw;
            raw += 1;
            Some(Element::Token(Token {
                tree: self.tree,
                index,
            }))
        })
    }
}

impl<'a> Token<'a> {
    pub fn kind(self) -> TokenKind {
        self.tree.tokens[self.index].kind
    }

    pub fn range(self) -> Range<u32> {
        self.tree.tokens[self.index].range()
    }

    pub fn text(self) -> &'a str {
        let range = self.range();
        &self.tree.source.text()[range.start as usize..range.end as usize]
    }
}

impl fmt::Debug for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        outline(self.root(), f)
    }
}

fn outline(node: Node<'_>, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if matches!(node.kind(), NodeKind::Name | NodeKind::Literal) {
        return f.write_str(node.text());
    }
    write!(f, "({:?}", node.kind())?;
    for element in node.children() {
        f.write_str(" ")?;
        match element {
            Element::Node(child) => outline(child, f)?,
            Element::Token(token) => f.write_str(token.text())?,
        }
    }
    f.write_str(")")
}
