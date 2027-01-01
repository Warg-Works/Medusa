//! Measure delimited groups once and break long logical lines at syntax boundaries.

use super::{Boundary, Piece};
use crate::{NodeKind, TokenKind};
use std::ops::Range;

const LIMIT: usize = 100;

pub(super) fn lines<'a>(pieces: &[Piece<'a>]) -> Vec<Piece<'a>> {
    let mut result = Vec::with_capacity(pieces.len());
    let mut start = 0;
    let mut depth = 0_usize;
    for (index, piece) in pieces.iter().enumerate() {
        if depth == 0 && (piece.kind == TokenKind::Newline || piece.boundary == Boundary::Contract)
        {
            line(&pieces[start..index], &mut result);
            if piece.kind == TokenKind::Newline {
                result.push(*piece);
                start = index + 1;
            } else {
                start = index;
            }
        }
        if piece.opener() {
            depth += 1;
        } else if piece.closer() {
            depth = depth.saturating_sub(1);
        }
    }
    line(&pieces[start..], &mut result);
    result
}

fn line<'a>(pieces: &[Piece<'a>], out: &mut Vec<Piece<'a>>) {
    use TokenKind::*;
    if !pieces.iter().any(|piece| piece.opener()) {
        out.extend_from_slice(pieces);
        return;
    }
    let prefix = pieces
        .iter()
        .take_while(|piece| piece.kind == Space)
        .count();
    out.extend_from_slice(&pieces[..prefix]);
    let mut tokens: Vec<Piece<'a>> = Vec::with_capacity(pieces.len() - prefix);
    let mut line_start = 0;
    let mut has_code = false;
    for mut piece in pieces[prefix..].iter().copied() {
        match piece.kind {
            Space => continue,
            Newline => {
                if !piece.text.is_empty() {
                    mark_comment_line(&mut tokens[line_start..], has_code);
                    line_start = tokens.len();
                    has_code = false;
                }
                continue;
            }
            Comment | BlockComment => piece.own_line = tokens.len() == line_start,
            _ => has_code = true,
        }
        if tokens.last().is_some_and(|left| {
            matches!(
                (left.text, piece.text),
                ("parallel", "for") | ("is", "not") | ("not", "in")
            )
        }) {
            piece.rank = None;
        }
        tokens.push(piece);
    }
    mark_comment_line(&mut tokens[line_start..], has_code);
    let mut line = Line::new(&tokens, out);
    line.paint(0..tokens.len(), 0, BreakOperators::No);
    if line
        .out
        .last()
        .is_some_and(|piece| piece.boundary == Boundary::Wrap)
    {
        line.out.pop();
    }
}

fn mark_comment_line(pieces: &mut [Piece<'_>], has_code: bool) {
    if !has_code {
        for piece in pieces {
            piece.comment_only = true;
        }
    }
}

fn has_no_width(piece: Piece<'_>) -> bool {
    piece.kind == TokenKind::Comment || piece.comment_only
}

/// An opaque token or measured span may contain line breaks inside a literal.
#[derive(Clone, Copy, Default)]
struct Width {
    first: usize,
    last: usize,
    middle: usize,
    multiline: bool,
}

impl Width {
    const COMMA: Self = Self {
        first: 1,
        last: 1,
        middle: 0,
        multiline: false,
    };

    fn token(piece: Piece<'_>) -> Self {
        if has_no_width(piece) {
            return Self::default();
        }
        if let Some((first, rest)) = piece.text.split_once('\n') {
            return Self {
                first: first.strip_suffix('\r').unwrap_or(first).chars().count(),
                last: rest.rsplit('\n').next().unwrap_or("").chars().count(),
                middle: 0,
                multiline: true,
            };
        }
        let columns = piece.text.chars().count();
        Self {
            first: columns,
            last: columns,
            ..Self::default()
        }
    }

    fn then(self, gap: usize, next: Self) -> Self {
        let join = self.last + gap + next.first;
        Self {
            first: if self.multiline { self.first } else { join },
            last: if next.multiline { next.last } else { join },
            middle: self
                .middle
                .max(next.middle)
                .max(if self.multiline && next.multiline {
                    join
                } else {
                    0
                }),
            multiline: self.multiline || next.multiline,
        }
    }

    fn columns(self, start: usize) -> usize {
        (self.first + start).max(self.last).max(self.middle)
    }
}

/// A paired bracket with its cached flat width and optional final comma.
#[derive(Clone, Copy)]
struct Bracket {
    close: usize,
    width: Width,
    trailing: Option<usize>,
    omit_trailing: bool,
    keep_write_comma: bool,
    has_comment: bool,
    comprehension: bool,
}

/// Decide whether to break at the weakest operator while laying out an item.
#[derive(Clone, Copy)]
enum BreakOperators {
    No,
    Item {
        continuation: usize,
        comprehension: bool,
    },
}

/// The layout of one logical line, with bracket positions indexed by token.
struct Line<'a, 'b> {
    tokens: &'b [Piece<'a>],
    widths: Vec<Width>,
    brackets: Vec<Option<Bracket>>,
    out: &'b mut Vec<Piece<'a>>,
    commas_after: Vec<usize>,
    column: usize,
    depth: usize,
    previous: Option<Piece<'a>>,
}

impl<'a, 'b> Line<'a, 'b> {
    fn new(tokens: &'b [Piece<'a>], out: &'b mut Vec<Piece<'a>>) -> Self {
        let mut line = Self {
            tokens,
            widths: tokens.iter().copied().map(Width::token).collect(),
            brackets: vec![None; tokens.len()],
            out,
            commas_after: Vec::new(),
            column: 0,
            depth: 0,
            previous: None,
        };
        let mut stack = Vec::new();
        for (index, piece) in tokens.iter().enumerate() {
            if piece.opener() {
                stack.push(index);
            } else if piece.closer()
                && let Some(open) = stack.pop()
            {
                line.measure(open, index);
            }
        }
        line
    }

    fn next(&self, index: usize) -> usize {
        self.brackets[index].map_or(index + 1, |group| group.close + 1)
    }

    fn items(&self, range: Range<usize>) -> impl Iterator<Item = usize> + '_ {
        let mut index = range.start;
        std::iter::from_fn(move || {
            if index >= range.end {
                return None;
            }
            let current = index;
            index = self.next(index);
            Some(current)
        })
    }

    // Keep a line-leading run of inline block comments with the code after it.
    fn before_inline_comments(&self, start: usize, end: usize) -> usize {
        for index in (start..end).rev() {
            let piece = self.tokens[index];
            if piece.kind != TokenKind::BlockComment || piece.comment_only {
                break;
            }
            if piece.own_line {
                return index;
            }
        }
        end
    }

    fn measure(&mut self, open: usize, close: usize) {
        let mut has_comment = false;
        let mut comprehension = false;
        let mut commas = 0;
        let mut named = false;
        let mut last_code = open;
        for index in self.items(open + 1..close) {
            let piece = self.tokens[index];
            has_comment |=
                has_no_width(piece) || self.brackets[index].is_some_and(|group| group.has_comment);
            comprehension |= piece.rank == Some(0);
            if piece.text == "," {
                commas += 1;
            }
            named |= piece.owner == NodeKind::Argument && piece.text == "=";
            if !matches!(piece.kind, TokenKind::Comment | TokenKind::BlockComment) {
                last_code = index;
            }
        }
        let trailing = (self.tokens[last_code].text == ",").then_some(last_code);
        // A named item already makes a pattern a tuple without its comma.
        let singleton = self.tokens[open].owner == NodeKind::Tuple && commas == 1 && !named;
        // In an index, changing this comma could change whether the item is a value or a type.
        let keep_write_comma = self.tokens[open].write_arguments
            && last_code != open
            && !named
            && commas == usize::from(trailing.is_some());
        let omit_trailing = trailing.is_some() && !singleton && !keep_write_comma;
        let mut width = self.widths[open];
        let mut left = open;
        for index in self.items(open + 1..close).chain(std::iter::once(close)) {
            if omit_trailing && trailing == Some(index) {
                continue;
            }
            (width, left) = self.append(width, left, index, self.brackets[index]);
        }
        self.brackets[open] = Some(Bracket {
            close,
            width,
            trailing,
            omit_trailing,
            keep_write_comma,
            has_comment,
            comprehension,
        });
    }

    fn append(
        &self,
        width: Width,
        left: usize,
        index: usize,
        group: Option<Bracket>,
    ) -> (Width, usize) {
        if has_no_width(self.tokens[index]) {
            return (width, left);
        }
        let gap = self.tokens[index].spaces_after(self.tokens[left]);
        if let Some(group) = group {
            (width.then(gap, group.width), group.close)
        } else {
            (width.then(gap, self.widths[index]), index)
        }
    }

    fn paint(&mut self, range: Range<usize>, extra: usize, operators: BreakOperators) {
        // Take the longest outer group, preferring signature parameters and required comment breaks.
        // Choose the middle tied group by count; adding a comma must not shift the choice.
        if range.is_empty() {
            return;
        }
        let mut width = Width::default();
        let mut left = None;
        let mut weakest = None;
        let mut best = None;
        let mut tied = Vec::new();
        for index in self.items(range.clone()) {
            let piece = self.tokens[index];
            let group = self.brackets[index].filter(|group| group.close < range.end);
            if !has_no_width(piece) {
                if let Some(previous) = left {
                    let (next, last) = self.append(width, previous, index, group);
                    width = next;
                    left = Some(last);
                } else {
                    width = group.map_or(self.widths[index], |group| group.width);
                    left = Some(group.map_or(index, |group| group.close));
                }
                if left.is_some_and(|last| self.commas_after.last() == Some(&last)) {
                    width = width.then(0, Width::COMMA);
                }
            }
            weakest = weakest.into_iter().chain(piece.rank).min();
            if let Some(group) = group
                && (group.close > index + 1 || group.has_comment)
            {
                let key = (
                    group.has_comment,
                    piece.signature_parameters,
                    group.width.columns(0),
                );
                if best.is_none_or(|best| key > best) {
                    best = Some(key);
                    tied.clear();
                }
                if best == Some(key) {
                    tied.push((index, group));
                }
            }
        }
        let first = self.tokens[range.start];
        let start = self
            .previous
            .map_or((first.depth + self.depth + extra) * 4, |left| {
                self.column + first.spaces_after(left)
            });
        let long = width.columns(start) > LIMIT;
        if let BreakOperators::Item {
            continuation,
            comprehension,
        } = operators
            && let Some(rank) = weakest
            && (long || (comprehension && rank == 0))
        {
            let mut from = range.start;
            let mut indent = extra;
            let mut index = range.start;
            while index < range.end {
                if index > from && self.tokens[index].rank == Some(rank) {
                    let mut split = self.before_inline_comments(from, index);
                    while split > from && self.tokens[split - 1].comment_only {
                        split -= 1;
                    }
                    if split > from {
                        self.paint(from..split, indent, BreakOperators::No);
                        self.newline();
                        from = split;
                        indent = extra + continuation;
                    }
                }
                index = self.next(index);
            }
            if from != range.start {
                self.paint(from..range.end, indent, BreakOperators::No);
                return;
            }
        }
        if let Some(&(open, group)) = tied.get(tied.len() / 2)
            && (group.has_comment || long)
        {
            // The opener and any space before it are still part of this line.
            self.paint(range.start..open + 1, extra, BreakOperators::No);
            self.broken(open, group, extra);
            self.token(group.close, extra);
            self.paint(group.close + 1..range.end, extra, BreakOperators::No);
        } else {
            self.flat(range, extra);
        }
    }

    fn flat(&mut self, range: Range<usize>, extra: usize) {
        let mut index = range.start;
        while index < range.end {
            self.token(index, extra);
            if let Some(group) = self.brackets[index].filter(|group| group.close < range.end) {
                let end = group
                    .trailing
                    .filter(|_| group.omit_trailing)
                    .unwrap_or(group.close);
                self.flat(index + 1..end, extra);
                if end != group.close {
                    self.flat(end + 1..group.close, extra);
                }
                self.token(group.close, extra);
                index = group.close;
            }
            index += 1;
        }
    }

    fn broken(&mut self, open: usize, group: Bracket, extra: usize) {
        let mut from = open + 1;
        while from < group.close
            && matches!(
                self.tokens[from].kind,
                TokenKind::Comment | TokenKind::BlockComment
            )
            && !self.tokens[from].own_line
        {
            self.token(from, extra);
            from += 1;
        }
        self.newline();
        let close_prefix = self.before_inline_comments(from, group.close);
        let mut items = Vec::new();
        let mut item = from;
        let mut at = from;
        let mut last = None;
        while at < close_prefix {
            let piece = self.tokens[at];
            let end = self.next(at);
            if !matches!(piece.kind, TokenKind::Comment | TokenKind::BlockComment) {
                last = Some(end - 1);
            }
            if piece.text == "," {
                let mut end = end;
                while end < close_prefix
                    && matches!(
                        self.tokens[end].kind,
                        TokenKind::Comment | TokenKind::BlockComment
                    )
                    && !self.tokens[end].own_line
                {
                    end += 1;
                }
                items.push(item..end);
                item = end;
                at = end;
            } else {
                at = end;
            }
        }
        // Only a comment on its own line ends the final element.
        let comments = last.map_or(from, |last| {
            let after = last + 1;
            self.tokens[after..close_prefix]
                .iter()
                .position(|piece| piece.own_line)
                .map_or(close_prefix, |offset| after + offset)
        });
        if item < comments {
            items.push(item..comments);
        }
        let comma = if self.tokens[open].allow_trailing
            && !group.comprehension
            && !group.keep_write_comma
            && group.trailing.is_none()
        {
            last
        } else {
            None
        };
        self.commas_after.extend(comma);
        let numbers = self.tokens[open].owner == NodeKind::List
            && self.tokens[from..group.close].iter().all(|piece| {
                piece.kind == TokenKind::Number || matches!(piece.text, "," | "-" | "+")
            });
        if numbers {
            self.numbers(&items, extra);
        } else {
            let continuation = usize::from(items.len() > 1);
            for item in items {
                self.paint(
                    item,
                    extra,
                    BreakOperators::Item {
                        continuation,
                        comprehension: group.comprehension,
                    },
                );
                self.newline();
            }
        }
        self.flat(comments..close_prefix, extra);
        if comma.is_some() {
            self.commas_after.pop();
        }
        self.newline();
        if close_prefix < group.close {
            // These comments share the closing bracket's indentation, not the item's.
            self.depth -= 1;
            self.flat(close_prefix..group.close, extra);
            self.depth += 1;
        }
    }

    fn numbers(&mut self, items: &[Range<usize>], extra: usize) {
        for item in items {
            let (width, _) = item
                .clone()
                .fold((Width::default(), None), |(width, left), at| {
                    let part = self.widths[at];
                    let gap = left.map_or(0, |left| self.tokens[at].spaces_after(left));
                    (width.then(gap, part), Some(self.tokens[at]))
                });
            let comma = usize::from(self.commas_after.contains(&(item.end - 1)));
            if self.previous.is_some() && self.column + 1 + width.first + comma > LIMIT {
                self.newline();
            }
            self.flat(item.clone(), extra);
        }
    }

    fn token(&mut self, index: usize, extra: usize) {
        let mut piece = self.tokens[index];
        piece.depth += extra;
        if piece.comment_only && piece.own_line {
            self.newline();
        }
        self.push(piece, self.widths[index]);
        if self.commas_after.contains(&index) {
            self.push(
                Piece::new(",", TokenKind::Punctuation, piece.depth),
                Width::COMMA,
            );
        }
        if piece.kind == TokenKind::Comment
            || (piece.comment_only
                && self
                    .tokens
                    .get(index + 1)
                    .is_none_or(|next| !next.comment_only || next.own_line))
        {
            self.newline();
        }
    }

    fn push(&mut self, piece: Piece<'a>, width: Width) {
        if piece.closer() {
            self.depth = self.depth.saturating_sub(1);
        }
        let start = self
            .previous
            .map_or((piece.depth + self.depth) * 4, |left| {
                self.column + piece.spaces_after(left)
            });
        self.column = if width.multiline {
            width.last
        } else {
            start + width.first
        };
        if piece.opener() {
            self.depth += 1;
        }
        self.previous = Some(piece);
        self.out.push(piece);
    }

    fn newline(&mut self) {
        if self.previous.take().is_some() {
            let mut newline = Piece::new("\n", TokenKind::Newline, 0);
            newline.boundary = Boundary::Wrap;
            self.out.push(newline);
        }
    }
}
