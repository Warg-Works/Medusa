//! Format a lossless tree with one layout, preserving tokens and refusing errors.

use crate::{Element, Node, NodeKind, Parsed, Token, TokenKind};

mod wrap;

/// Print the canonical layout without changing the meaning of the source.
pub fn format(parsed: &Parsed) -> Option<String> {
    if parsed.has_errors() {
        return None;
    }
    let mut pieces = Vec::new();
    collect(parsed.tree.root(), 0, false, &mut pieces);
    Some(Rows::from_pieces(&wrap::lines(&pieces)).print())
}

/// Line boundaries that depend on the syntax tree rather than source whitespace.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Boundary {
    #[default]
    Source,
    TopGap,
    AfterTopBlock,
    BlockStart,
    Contract,
    Branch,
    Wrap,
}

/// A printable token or an opaque literal, with spacing supplied by its owning node.
#[derive(Clone, Copy)]
struct Piece<'a> {
    text: &'a str,
    kind: TokenKind,
    depth: usize,
    tight_before: bool,
    tight_after: bool,
    owner: NodeKind,
    rank: Option<u8>,
    signature_parameters: bool,
    allow_trailing: bool,
    write_arguments: bool,
    own_line: bool,
    comment_only: bool,
    boundary: Boundary,
}

impl<'a> Piece<'a> {
    fn new(text: &'a str, kind: TokenKind, depth: usize) -> Self {
        Self {
            text,
            kind,
            depth,
            tight_before: false,
            tight_after: false,
            owner: NodeKind::Error,
            rank: None,
            signature_parameters: false,
            allow_trailing: true,
            write_arguments: false,
            own_line: false,
            comment_only: false,
            boundary: Boundary::Source,
        }
    }

    fn token(token: Token<'a>, owner: NodeKind, depth: usize) -> Self {
        use NodeKind::*;
        let text = if token.kind() == TokenKind::Comment {
            token.text().trim_end_matches([' ', '\t'])
        } else {
            token.text()
        };
        let mut piece = Self::new(text, token.kind(), depth);
        piece.owner = owner;
        piece.rank = rank(owner, piece.text);
        piece.allow_trailing = !matches!(owner, Paren | Reduction);
        match piece.text {
            "(" => piece.tight_before = matches!(owner, Arguments | Parameters | Reduction),
            "[" => piece.tight_before = matches!(owner, Brackets | Generics),
            "?" | "??" if owner == Chain => piece.tight_before = true,
            "=" => {
                let tight = matches!(owner, Argument | Parameters | Launch);
                piece.tight_before = tight;
                piece.tight_after = tight;
            }
            "-" | "+" | "~" if owner == Prefix => piece.tight_after = true,
            "*" if matches!(owner, Pack | Parameter | Generic) => piece.tight_after = true,
            "@" if owner == Attribute => piece.tight_after = true,
            _ => {}
        }
        piece
    }

    fn opener(self) -> bool {
        self.kind == TokenKind::Punctuation && matches!(self.text, "(" | "[" | "{")
    }

    fn closer(self) -> bool {
        self.kind == TokenKind::Punctuation && matches!(self.text, ")" | "]" | "}")
    }

    fn spaces_after(self, left: Self) -> usize {
        use TokenKind::*;
        if self.kind == Comment {
            return 2;
        }
        if self.closer() || left.opener() {
            return 0;
        }
        if left.kind == BlockComment || self.kind == BlockComment {
            return 1;
        }
        if left.text == "?" && (self.text.starts_with('?') || self.text == ".") {
            return 1;
        }
        if left.tight_after
            || self.tight_before
            || matches!(left.text, "." | "?.")
            || matches!(self.text, "," | ":" | "." | "?.")
        {
            return 0;
        }
        1
    }
}

fn rank(owner: NodeKind, text: &str) -> Option<u8> {
    use NodeKind::*;
    Some(match (owner, text) {
        (Clause, "for" | "parallel" | "if") => 0,
        (Conditional, "if" | "else") => 1,
        (Binary, "??") => 2,
        (Binary, "or") => 3,
        (Binary, "and") => 4,
        (Comparison, "==" | "!=" | "<" | "<=" | ">" | ">=" | "is" | "in" | "not") => 5,
        (Range, "to" | "to+") => 6,
        (Binary | Alternatives, "|") => 7,
        (Binary, "^") => 8,
        (Binary, "&") => 9,
        (Binary, "<<" | ">>") => 10,
        (Binary, "+" | "-") => 11,
        (Binary, "*" | "/" | "//" | "%" | "@") => 12,
        (Binary, "**") => 13,
        _ => return None,
    })
}

fn collect<'a>(node: Node<'a>, depth: usize, index_start: bool, out: &mut Vec<Piece<'a>>) {
    use NodeKind::*;
    let kind = node.kind();
    if kind == Interpolated {
        out.push(Piece::new(node.text(), TokenKind::String, depth));
        return;
    }
    let start = out.len();
    // A place after `on` starts with a Path; an ordinary postfix chain does not.
    let place = kind == Chain
        && matches!(node.children().next(), Some(Element::Node(base)) if base.kind() == Path);
    let write_arguments = if kind == Chain && index_start {
        let mut children = node.children();
        match (children.next(), children.next()) {
            (Some(Element::Node(name)), Some(Element::Node(arguments)))
                if name.kind() == Name
                    && name.text() == "write"
                    && arguments.kind() == Arguments =>
            {
                Some(arguments.id())
            }
            _ => None,
        }
    } else {
        None
    };
    let mut nested = depth;
    let mut first_suite_child = kind == Suite;
    let mut after_file_block = false;
    for part in node.parts() {
        match part {
            Element::Node(child) => {
                let from = out.len();
                collect(
                    child,
                    nested,
                    kind == Brackets || (index_start && from == start),
                    out,
                );
                if write_arguments == Some(child.id()) {
                    out[from].write_arguments = true;
                }
                if kind == Closure && child.kind() == Parameters {
                    out[from].tight_before = false;
                }
                if kind == Function && child.kind() == Parameters {
                    out[from].signature_parameters = true;
                }
                if (kind == FunctionType && child.kind() == Parameters)
                    || (kind == Launch && child.kind() == Tuple)
                    || (place && child.kind() == Brackets)
                {
                    out[from].allow_trailing = false;
                }
                if first_suite_child {
                    set_boundary(&mut out[from..], Boundary::BlockStart);
                    first_suite_child = false;
                }
                if kind == File {
                    let has_block = child
                        .parts()
                        .any(|part| matches!(part, Element::Node(node) if node.kind() == Suite));
                    if after_file_block {
                        set_boundary(&mut out[from..], Boundary::AfterTopBlock);
                    } else if has_block {
                        set_boundary(&mut out[from..], Boundary::TopGap);
                    }
                    after_file_block = has_block;
                }
            }
            Element::Token(token) => {
                let mut piece = Piece::token(token, kind, nested);
                if first_suite_child && token.kind() == TokenKind::Doc {
                    // A detached document starts the block even without a declaration node.
                    piece.boundary = Boundary::BlockStart;
                    first_suite_child = false;
                } else if kind == File && after_file_block && token.kind() == TokenKind::Doc {
                    piece.boundary = Boundary::AfterTopBlock;
                    after_file_block = false;
                } else if kind == Suite && token.text() == ":" {
                    nested = depth + 1;
                } else if kind == Parameters && token.text() == "=" {
                    // Defaults belong to individual Parameter nodes; the policy owns `=` directly.
                    out[start].allow_trailing = false;
                }
                out.push(piece);
            }
        }
    }
    match kind {
        Contract => set_boundary(&mut out[start..], Boundary::Contract),
        ElseIf | Else => set_boundary(&mut out[start..], Boundary::Branch),
        _ => {}
    }
}

fn set_boundary(pieces: &mut [Piece<'_>], boundary: Boundary) {
    if let Some(first) = pieces.iter_mut().find(|piece| !piece.kind.trivia()) {
        first.boundary = boundary;
    }
}

/// A logical output line. Literal text within it may contain physical newlines.
#[derive(Default)]
struct Row {
    body: String,
    depth: usize,
    source_depth: usize,
    blank_before: bool,
    comment_only: bool,
    in_brackets: bool,
    boundary: Boundary,
}

/// Accumulate complete lines before deciding which blank lines to retain.
#[derive(Default)]
struct Rows {
    rows: Vec<Row>,
    row: Row,
    blank: bool,
}

impl Rows {
    fn from_pieces(pieces: &[Piece<'_>]) -> Self {
        use TokenKind::*;
        let mut writer = Self::default();
        let mut previous = None;
        let mut brackets = 0_usize;
        let mut source_indent = 0;
        let mut source_has_token = false;
        let mut after_comment_break = false;
        for &piece in pieces {
            match piece.kind {
                Space => {
                    if !source_has_token {
                        source_indent += piece.text.len();
                    }
                    continue;
                }
                Newline => {
                    // A multiline block comment already contributes a virtual newline.
                    // Its physical terminator does not also start an empty line.
                    if !after_comment_break
                        && (piece.boundary == Boundary::Wrap
                            || brackets == 0
                            || previous.is_some_and(|left: Piece<'_>| left.kind == Comment))
                    {
                        writer.end();
                        previous = None;
                    }
                    after_comment_break = piece.text.is_empty();
                    source_indent = 0;
                    source_has_token = false;
                    continue;
                }
                _ => {}
            }
            after_comment_break = false;
            if (piece.boundary == Boundary::Contract
                || (piece.kind == Comment && !source_has_token))
                && previous.is_some()
            {
                writer.end();
                previous = None;
            }
            if piece.closer() {
                brackets = brackets.saturating_sub(1);
            }
            let trivia = matches!(piece.kind, Comment | BlockComment);
            if let Some(left) = previous {
                if writer.row.comment_only && !trivia {
                    writer.row.depth = piece.depth + brackets;
                    writer.row.boundary = piece.boundary;
                }
                let gap = if writer.row.comment_only && piece.kind == Comment {
                    1
                } else {
                    piece.spaces_after(left)
                };
                writer.row.body.push_str(&"  "[..gap]);
                writer.row.comment_only &= trivia;
            } else {
                writer.row.depth = piece.depth + brackets;
                writer.row.source_depth = source_indent / 4;
                writer.row.blank_before = writer.blank;
                writer.row.comment_only = trivia;
                writer.row.in_brackets = brackets != 0;
                writer.row.boundary = piece.boundary;
                writer.blank = false;
            }
            if piece.text.contains('\r') {
                writer.row.body.push_str(&piece.text.replace("\r\n", "\n"));
            } else {
                writer.row.body.push_str(piece.text);
            }
            if piece.opener() {
                brackets += 1;
            }
            source_has_token = true;
            previous = Some(piece);
        }
        writer.end();
        writer
    }

    fn end(&mut self) {
        if self.row.body.is_empty() {
            self.blank = true;
        } else {
            self.rows.push(std::mem::take(&mut self.row));
        }
    }

    fn print(mut self) -> String {
        let mut next_depth = 0;
        for row in self.rows.iter_mut().rev() {
            if row.comment_only && !row.in_brackets {
                // The preceding line decides if this was a trailing block comment.
                row.depth = next_depth;
            } else if !row.comment_only {
                next_depth = row.depth;
            }
        }
        let mut previous_depth = 0;
        let mut first_comment = 0;
        let mut attached = None;
        for index in 0..self.rows.len() {
            let row = &mut self.rows[index];
            if row.comment_only {
                if !row.in_brackets && previous_depth > row.depth {
                    row.depth = row.source_depth.clamp(row.depth, previous_depth);
                }
                if row.blank_before || attached.is_none() {
                    attached = Some(index);
                }
                continue;
            }
            previous_depth = row.depth;
            let boundary = row.boundary;
            let touching = attached.take().filter(|_| !row.blank_before);
            match boundary {
                Boundary::BlockStart => self.rows[first_comment].blank_before = false,
                Boundary::Branch | Boundary::AfterTopBlock => {
                    let first_at_depth = (first_comment..index)
                        .find(|&at| self.rows[at].depth == previous_depth)
                        .unwrap_or(index);
                    self.rows[first_at_depth].blank_before = boundary == Boundary::AfterTopBlock;
                    if boundary == Boundary::Branch {
                        self.rows[index].blank_before = false;
                    }
                }
                Boundary::TopGap => {
                    let mut at = index;
                    let first = touching.unwrap_or(index);
                    while at > first && self.rows[at - 1].depth == previous_depth {
                        at -= 1;
                    }
                    self.rows[at].blank_before = true;
                }
                _ => {}
            }
            first_comment = index + 1;
        }
        if previous_depth > 0
            && let Some(comment) = self.rows[first_comment..]
                .iter_mut()
                .find(|row| row.depth == 0)
        {
            comment.blank_before = true;
        }
        let mut out = String::new();
        for row in self.rows {
            if !out.is_empty() && row.blank_before && !row.in_brackets {
                out.push('\n');
            }
            out.extend(std::iter::repeat_n(' ', row.depth * 4));
            out.push_str(&row.body);
            out.push('\n');
        }
        out
    }
}
