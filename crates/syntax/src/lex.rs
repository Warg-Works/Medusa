//! Split UTF-8 into lossless raw tokens and name malformed characters and numbers.

use crate::tree::{RawToken, TokenKind};
use report::{Diagnostic, Source, Span};
use std::{ops::Range, sync::Arc};

/// The byte cursor and its output for one file.
struct Lexer<'a> {
    source: &'a Arc<Source>,
    offset: usize,
    tokens: Vec<RawToken>,
    diagnostics: Vec<Diagnostic>,
}

pub(crate) fn lex(source: &Arc<Source>) -> (Vec<RawToken>, Vec<Diagnostic>) {
    let mut lexer = Lexer {
        source,
        offset: 0,
        tokens: Vec::new(),
        diagnostics: Vec::new(),
    };
    while lexer.offset < source.text().len() {
        lexer.token();
    }
    (lexer.tokens, lexer.diagnostics)
}

impl Lexer<'_> {
    fn token(&mut self) {
        use TokenKind::*;

        let text = self.source.text();
        let start = self.offset;
        let rest = &text[start..];
        let first = rest.chars().next().unwrap();
        let (len, kind) = match first {
            ' ' | '\t' => (prefix(rest, |ch| matches!(ch, ' ' | '\t')), Space),
            '\n' => (1, Newline),
            '\r' if rest.starts_with("\r\n") => (2, Newline),
            '#' => (rest.find(['\r', '\n']).unwrap_or(rest.len()), Comment),
            '\'' | '"' => (self.quoted(rest), String),
            '0'..='9' => {
                let (len, valid) = number(rest);
                if !valid {
                    self.error(
                        "M1010",
                        start..start + len,
                        format!("Invalid number {:?}", &rest[..len]),
                    );
                }
                (len, Number)
            }
            ch if word_start(ch) => {
                let len = prefix(rest, word_part);
                let word = &rest[..len];
                if !word.is_ascii() {
                    self.error(
                        "M1003",
                        start..start + len,
                        format!("Name {word:?} must use ASCII letters"),
                    );
                }
                if word == "to"
                    && rest.as_bytes().get(len) == Some(&b'+')
                    && !self.after_member_dot()
                {
                    (len + 1, Word)
                } else {
                    (len, Word)
                }
            }
            ';' => {
                self.error(
                    "M1003",
                    start..start + 1,
                    "Semicolon U+003B cannot separate statements",
                );
                (1, Newline)
            }
            '\\' => {
                self.error(
                    "M1003",
                    start..start + 1,
                    "Backslash U+005C cannot continue a line",
                );
                let tail = &rest[1..];
                let spaces = prefix(tail, |ch| matches!(ch, ' ' | '\t'));
                let end = &tail[spaces..];
                let newline = if end.starts_with("\r\n") {
                    2
                } else {
                    usize::from(end.starts_with('\n'))
                };
                (1 + spaces + newline, Continuation)
            }
            ch => match punctuation(rest) {
                Some(len) => (len, Punctuation),
                None => {
                    let len = ch.len_utf8();
                    let message = if ch == '\u{feff}' {
                        "A byte order mark U+FEFF is not allowed".to_string()
                    } else {
                        format!("Unexpected character U+{:04X}", u32::from(ch))
                    };
                    self.error("M1003", start..start + len, message);
                    (len, Invalid)
                }
            },
        };
        self.offset += len;
        self.tokens.push(RawToken {
            kind,
            start: start as u32,
            end: self.offset as u32,
        });
    }

    fn after_member_dot(&self) -> bool {
        self.tokens
            .iter()
            .rev()
            .find(|token| !token.kind.trivia())
            .is_some_and(|token| {
                let text = self.source.text();
                matches!(&text[token.start as usize..token.end as usize], "." | "?.")
            })
    }

    fn quoted(&mut self, rest: &str) -> usize {
        let quote = rest.as_bytes()[0];
        let delimiter = if rest.as_bytes().get(1..3) == Some(&[quote; 2]) {
            &rest[..3]
        } else {
            &rest[..1]
        };
        let mut cursor = delimiter.len();
        while cursor < rest.len() {
            let tail = &rest[cursor..];
            if tail.starts_with(delimiter) {
                return cursor + delimiter.len();
            }
            let next = tail.chars().next().unwrap();
            if delimiter.len() == 1 && matches!(next, '\n' | '\r') {
                break;
            }
            cursor += next.len_utf8();
            if next == '\\'
                && let Some(next) = rest[cursor..].chars().next()
                && !matches!(next, '\n' | '\r')
            {
                cursor += next.len_utf8();
            }
        }
        self.error(
            "M1007",
            self.offset..self.offset + delimiter.len(),
            "String is not closed",
        );
        cursor
    }

    fn error(&mut self, code: &'static str, range: Range<usize>, message: impl Into<String>) {
        let span = Span::new(self.source, range.start as u32..range.end as u32);
        self.diagnostics
            .push(Diagnostic::error(code, message).at(span));
    }
}

fn prefix(text: &str, test: impl Fn(char) -> bool) -> usize {
    text.find(|ch| !test(ch)).unwrap_or(text.len())
}

fn word_start(ch: char) -> bool {
    ch == '_' || ch.is_alphabetic()
}

fn word_part(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

fn punctuation(rest: &str) -> Option<usize> {
    const WIDE: &[&str] = &[
        "**=", "//=", "<<=", ">>=", "?.", "??", "**", "//", "<<", ">>", "==", "!=", "<=", ">=",
        "=>", "->", "+=", "-=", "*=", "/=", "%=", "@=", "&=", "|=", "^=",
    ];
    WIDE.iter()
        .find(|&&punct| rest.starts_with(punct))
        .map(|punct| punct.len())
        .or_else(|| {
            b"()[]{}:,.?=+-*/%@&|^~<>"
                .contains(&rest.as_bytes()[0])
                .then_some(1)
        })
}

fn number(text: &str) -> (usize, bool) {
    let radix = match text.as_bytes().get(..2) {
        Some(b"0x") => 16,
        Some(b"0o") => 8,
        Some(b"0b") => 2,
        _ => 10,
    };
    if radix != 10 {
        let len = 2 + prefix(&text[2..], word_part);
        return (len, valid_digits(&text[2..len], radix));
    }
    let digit_end = |text: &str| prefix(text, |ch| ch == '_' || ch.is_ascii_digit());
    let mut len = digit_end(text);
    let mut valid = valid_digits(&text[..len], radix);
    if text.as_bytes().get(len) == Some(&b'.')
        && text.as_bytes().get(len + 1).is_some_and(u8::is_ascii_digit)
    {
        let start = len + 1;
        len = start + digit_end(&text[start..]);
        valid &= valid_digits(&text[start..len], radix);
    }
    if matches!(text.as_bytes().get(len), Some(b'e' | b'E')) {
        len += 1;
        if matches!(text.as_bytes().get(len), Some(b'+' | b'-')) {
            len += 1;
        }
        let end = len + digit_end(&text[len..]);
        valid &= valid_digits(&text[len..end], radix);
        len = end;
    }
    let suffix = prefix(&text[len..], word_part);
    (len + suffix, valid && suffix == 0)
}

fn valid_digits(text: &str, radix: u32) -> bool {
    let mut digits = text.split('_');
    digits.all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_digit(radix)))
}
