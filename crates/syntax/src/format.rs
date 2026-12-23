//! Format a lossless tree with one layout, preserving tokens and refusing errors.

use crate::{Element, Node, NodeKind, Parsed, Token, TokenKind};

/// Print the canonical layout without changing the meaning of the source.
pub fn format(parsed: &Parsed) -> Option<String> {
    if parsed.has_errors() {
        return None;
    }
    let mut pieces = Vec::new();
    collect(parsed.tree.root(), 0, &mut pieces);
    Some(Rows::from_pieces(&pieces).print())
}

/// Line boundaries that depend on the syntax tree rather than source whitespace.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Boundary {
    #[default]
    Source,
    TopGap,
    BlockStart,
    Contract,
    Branch,
}

/// A printable token or an opaque literal, with spacing supplied by its owning node.
#[derive(Clone, Copy)]
struct Piece<'a> {
    text: &'a str,
    kind: TokenKind,
    depth: usize,
    tight_before: bool,
    tight_after: bool,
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
            boundary: Boundary::Source,
        }
    }

    fn token(token: Token<'a>, owner: NodeKind, depth: usize) -> Self {
        use NodeKind::*;
        let mut piece = Self::new(token.text(), token.kind(), depth);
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
            || matches!(left.text, "." | "?." | "@")
            || matches!(self.text, "," | ":" | "." | "?.")
        {
            return 0;
        }
        1
    }
}

fn collect<'a>(node: Node<'a>, depth: usize, out: &mut Vec<Piece<'a>>) {
    use NodeKind::*;
    let kind = node.kind();
    if kind == Interpolated {
        out.push(Piece::new(node.text(), TokenKind::String, depth));
        return;
    }
    let start = out.len();
    let mut nested = depth;
    let mut first_suite_child = kind == Suite;
    let mut after_file_block = false;
    for part in node.parts() {
        match part {
            Element::Node(child) => {
                let from = out.len();
                collect(child, nested, out);
                if kind == Closure && child.kind() == Parameters {
                    out[from].tight_before = false;
                }
                if first_suite_child {
                    set_boundary(&mut out[from..], Boundary::BlockStart);
                    first_suite_child = false;
                }
                if kind == File {
                    let has_block = child
                        .parts()
                        .any(|part| matches!(part, Element::Node(node) if node.kind() == Suite));
                    if after_file_block || has_block {
                        set_boundary(&mut out[from..], Boundary::TopGap);
                    }
                    after_file_block = has_block;
                }
            }
            Element::Token(token) => {
                out.push(Piece::token(token, kind, nested));
                if kind == Suite && token.text() == ":" {
                    nested = depth + 1;
                }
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
        for &piece in pieces {
            match piece.kind {
                Space => {
                    if !source_has_token {
                        source_indent += piece.text.len();
                    }
                    continue;
                }
                Newline => {
                    if brackets == 0 || previous.is_some_and(|left: Piece<'_>| left.kind == Comment)
                    {
                        writer.end();
                        previous = None;
                    }
                    source_indent = 0;
                    source_has_token = false;
                    continue;
                }
                _ => {}
            }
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
                writer.row.body.push_str(&"  "[..piece.spaces_after(left)]);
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
            let first = attached.take().unwrap_or(index);
            let boundary = row.boundary;
            if matches!(
                boundary,
                Boundary::TopGap | Boundary::BlockStart | Boundary::Branch
            ) {
                let mut at = index;
                while at > first && self.rows[at - 1].depth == previous_depth {
                    at -= 1;
                }
                self.rows[at].blank_before = boundary == Boundary::TopGap;
                if at != index {
                    self.rows[index].blank_before = false;
                }
            }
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
