//! Index significant tokens, physical indentation and bracket pairs before parsing.

use crate::tree::{RawToken, TokenKind};
use report::{Diagnostic, Source, Span};
use std::{collections::BTreeMap, ops::Range, sync::Arc};

/// A token that participates in parsing and the leading whitespace of its line.
pub(crate) struct Significant {
    pub raw: usize,
    pub line: usize,
    pub indent: Range<u32>,
    pub tabbed: bool,
    pub blank: bool,
}

/// The tokens the parser reads, paired delimiter positions, and layout diagnostics.
pub(crate) struct Layout {
    pub significant: Vec<Significant>,
    pub closes: Vec<usize>,
    pub diagnostics: Vec<Diagnostic>,
}

pub(crate) fn layout(source: &Arc<Source>, tokens: &[RawToken]) -> Layout {
    let mut significant = Vec::new();
    let mut diagnostics = Vec::new();
    let mut line = 0;
    let mut leading = true;
    let mut content = false;
    let mut indent = 0..0;
    let mut tabs = None;
    let mut tab_reported = false;
    for (raw, token) in tokens.iter().enumerate() {
        let text = token.text(source.text());
        if leading && token.kind == TokenKind::Space {
            indent = token.range();
            tabs = tab_span(text, token.start);
        }
        let newline = token.kind == TokenKind::Newline;
        let previous_content = content;
        content |= !matches!(token.kind, TokenKind::Space | TokenKind::Newline);
        if !token.kind.trivia() || newline {
            if !newline
                && !tab_reported
                && let Some(range) = tabs.clone()
            {
                diagnostics.push(
                    Diagnostic::error("M1004", "A tab cannot indent a line")
                        .at(Span::new(source, range)),
                );
                tab_reported = true;
            }
            significant.push(Significant {
                raw,
                line,
                indent: indent.clone(),
                tabbed: tabs.is_some(),
                blank: newline && !previous_content && text != ";",
            });
        }
        leading = (newline && text != ";")
            || (token.kind == TokenKind::Continuation && text.ends_with('\n'));
        if leading {
            line += 1;
            content = false;
            indent = token.end..token.end;
            tabs = None;
            tab_reported = false;
            if newline && text.is_empty() && raw > 0 {
                // This zero-width newline comes from inside a block comment.
                let comment = tokens[raw - 1].text(source.text());
                if let Some((_, fragment)) = comment.rsplit_once('\n') {
                    let start = token.end - fragment.len() as u32;
                    let spaces = fragment
                        .find(|ch| !matches!(ch, ' ' | '\t'))
                        .unwrap_or(fragment.len());
                    indent = start..start + spaces as u32;
                    leading = false;
                    content = true;
                    tabs = tab_span(&fragment[..spaces], start);
                }
            }
        }
    }
    let (closes, broken) = brackets(source, tokens, &significant);
    diagnostics.extend(broken);
    diagnostics.sort_by_key(|diagnostic| diagnostic.span.as_ref().map(|span| span.start));
    Layout {
        significant,
        closes,
        diagnostics,
    }
}

fn tab_span(text: &str, start: u32) -> Option<Range<u32>> {
    let first = text.find('\t')? as u32;
    let last = text.rfind('\t')? as u32;
    Some(start + first..start + last + 1)
}

/// The delimiter kinds, including the boundary of a string's embedded field.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Bracket {
    Paren,
    Square,
    Brace,
    Field,
}

/// An opening delimiter and the previous opening delimiter of the same kind.
struct Open {
    kind: Bracket,
    index: usize,
    previous: Option<usize>,
}

/// The first delimiter error of a line; an unclosed opener can absorb its continuation.
struct BracketProblem {
    diagnostic: Diagnostic,
    unclosed: bool,
}

fn brackets(
    source: &Arc<Source>,
    tokens: &[RawToken],
    significant: &[Significant],
) -> (Vec<usize>, Vec<Diagnostic>) {
    use Bracket::*;
    let mut paired = vec![0; significant.len()];
    let mut stack: Vec<Open> = Vec::new();
    let mut last = [None; 4];
    let mut problems = BTreeMap::new();
    for (index, item) in significant.iter().enumerate() {
        let token = token_at(tokens, item);
        let (kind, opening) = match (token.kind, token.text(source.text())) {
            (TokenKind::FieldOpen, _) => (Field, true),
            (TokenKind::FieldClose, _) => (Field, false),
            (TokenKind::Punctuation, "(") => (Paren, true),
            (TokenKind::Punctuation, ")") => (Paren, false),
            (TokenKind::Punctuation, "[") => (Square, true),
            (TokenKind::Punctuation, "]") => (Square, false),
            (TokenKind::Punctuation, "{") => (Brace, true),
            (TokenKind::Punctuation, "}") => (Brace, false),
            _ => continue,
        };
        let slot = kind as usize;
        if opening {
            let previous = last[slot].replace(stack.len());
            stack.push(Open {
                kind,
                index,
                previous,
            });
            continue;
        }
        let floor = last[Field as usize].map_or(0, |at| at + 1);
        let matched = last[slot].filter(|&at| kind == Field || at >= floor);
        if let Some(at) = matched {
            if let Some(inner) = stack.get(at + 1) {
                let inside = &significant[inner.index];
                problems
                    .entry(inside.line)
                    .or_insert_with(|| unclosed(source, token_at(tokens, inside), false));
            }
            while stack.len() > at + 1 {
                pop(&mut stack, &mut last);
            }
            let open = pop(&mut stack, &mut last);
            paired[open.index] = index;
        } else if stack.len() > floor {
            let open = pop(&mut stack, &mut last);
            paired[open.index] = index;
            problems.entry(item.line).or_insert_with(|| {
                let opened = token_at(tokens, &significant[open.index]);
                let diagnostic = Diagnostic::error(
                    "M1011",
                    format!(
                        "Bracket {:?} does not close {:?}",
                        token.text(source.text()),
                        opened.text(source.text())
                    ),
                )
                .at(Span::new(source, token.range()))
                .with_related("opened here", Span::new(source, opened.range()));
                BracketProblem {
                    diagnostic,
                    unclosed: false,
                }
            });
        } else {
            problems.entry(item.line).or_insert_with(|| {
                let diagnostic = Diagnostic::error(
                    "M1011",
                    format!("Unexpected closing bracket {:?}", token.text(source.text())),
                )
                .at(Span::new(source, token.range()));
                BracketProblem {
                    diagnostic,
                    unclosed: false,
                }
            });
        }
    }
    for open in stack {
        let item = &significant[open.index];
        problems
            .entry(item.line)
            .or_insert_with(|| unclosed(source, token_at(tokens, item), true));
    }
    let mut diagnostics = Vec::new();
    if problems.is_empty() {
        return (paired, diagnostics);
    }
    let mut problems = problems.into_iter().peekable();
    let mut recovering = None;
    let mut last_line = None;
    for item in significant {
        if token_at(tokens, item).kind == TokenKind::Newline || last_line == Some(item.line) {
            continue;
        }
        last_line = Some(item.line);
        let indent = item.indent.end - item.indent.start;
        if recovering.is_some_and(|start| indent <= start) {
            recovering = None;
        }
        if let Some((_, problem)) = problems.next_if(|(line, _)| *line == item.line)
            && recovering.is_none()
        {
            if problem.unclosed {
                recovering = Some(indent);
            }
            diagnostics.push(problem.diagnostic);
        }
    }
    (paired, diagnostics)
}

fn pop(stack: &mut Vec<Open>, last: &mut [Option<usize>; 4]) -> Open {
    let open = stack.pop().expect("one opening delimiter to close");
    last[open.kind as usize] = open.previous;
    open
}

fn unclosed(source: &Arc<Source>, token: &RawToken, unclosed: bool) -> BracketProblem {
    let diagnostic = Diagnostic::error(
        "M1011",
        format!("Bracket {:?} is not closed", token.text(source.text())),
    )
    .at(Span::new(source, token.range()));
    BracketProblem {
        diagnostic,
        unclosed,
    }
}

fn token_at<'a>(tokens: &'a [RawToken], item: &Significant) -> &'a RawToken {
    &tokens[item.raw]
}
