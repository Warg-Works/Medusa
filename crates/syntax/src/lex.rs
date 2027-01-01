//! Split UTF-8 into lossless raw tokens and name malformed characters and numbers.

use crate::MAX_NEST;
use crate::tree::{RawToken, TokenKind};
use report::{Diagnostic, Source, Span};
use std::{ops::Range, sync::Arc};

/// The byte cursor and its output for one file.
struct Lexer<'a> {
    source: &'a Arc<Source>,
    offset: usize,
    line_end: usize,
    tokens: Vec<RawToken>,
    diagnostics: Vec<Diagnostic>,
}

/// The spelling and mode of a string's opening delimiter.
struct Quote<'a> {
    delimiter: &'a str,
    prefix: usize,
    raw: bool,
    interpolated: bool,
}

/// A string that could not be tokenized as a whole.
enum BadString {
    Open(Range<usize>),
    Deep(usize),
}

pub(crate) fn lex(source: &Arc<Source>) -> (Vec<RawToken>, Vec<Diagnostic>) {
    let mut lexer = Lexer {
        source,
        offset: 0,
        line_end: 0,
        tokens: Vec::new(),
        diagnostics: Vec::new(),
    };
    let end = source.text().len();
    while lexer.offset < end {
        let start = lexer.offset;
        let tokens = lexer.tokens.len();
        let diagnostics = lexer.diagnostics.len();
        if let Err(error) = lexer.token(end, 0) {
            lexer.tokens.truncate(tokens);
            lexer.diagnostics.truncate(diagnostics);
            match error {
                BadString::Open(range) => lexer.error("M1007", range, "String is not closed"),
                BadString::Deep(at) => {
                    lexer.offset = lexer.end_of_line();
                    lexer.error(
                        "M1013",
                        at..at + 1,
                        "Syntax nests more than 128 levels deep",
                    );
                }
            }
            lexer.emit(TokenKind::BrokenString, start..lexer.offset);
        }
    }
    (lexer.tokens, lexer.diagnostics)
}

impl Lexer<'_> {
    fn token(&mut self, limit: usize, depth: usize) -> Result<(), BadString> {
        use TokenKind::*;

        let text = self.source.text();
        let start = self.offset;
        let rest = &text[start..limit];
        if let Some(quote) = Quote::opening(rest) {
            return self.string(quote, limit, depth);
        }
        let first = rest.chars().next().unwrap();
        let (len, kind) = match first {
            ' ' | '\t' => (prefix(rest, |ch| matches!(ch, ' ' | '\t')), Space),
            '\n' => (1, Newline),
            '\r' if rest.starts_with("\r\n") => (2, Newline),
            '#' if rest.starts_with("#[") => {
                let (len, closed) = block_comment(rest);
                if !closed {
                    self.error("M1009", start..start + 2, "Block comment is not closed");
                }
                self.comment_controls(rest, start, len);
                (len, BlockComment)
            }
            '#' => (rest.find(['\r', '\n']).unwrap_or(rest.len()), Comment),
            '$' if rest.starts_with("$[") => {
                let (len, kind) = match documentation(rest) {
                    Some(len) => (len, Doc),
                    None => {
                        self.error("M1009", start..start + 2, "Documentation is not closed");
                        (rest.len(), BlockComment)
                    }
                };
                self.comment_controls(rest, start, len);
                (len, kind)
            }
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
        self.emit(kind, start..self.offset);
        if kind == BlockComment && rest[..len].contains('\n') {
            // A physical break inside trivia still separates statements outside brackets.
            self.emit(Newline, self.offset..self.offset);
        }
        Ok(())
    }

    fn comment_controls(&mut self, rest: &str, start: usize, len: usize) {
        for (relative, _) in rest[..len].match_indices('\r') {
            if rest.as_bytes().get(relative + 1) != Some(&b'\n') {
                let at = start + relative;
                self.error("M1003", at..at + 1, "Unexpected character U+000D");
            }
        }
    }

    fn emit(&mut self, kind: TokenKind, range: Range<usize>) {
        self.tokens.push(RawToken {
            kind,
            start: range.start as u32,
            end: range.end as u32,
        });
    }

    fn take(&mut self, kind: TokenKind, len: usize) {
        let start = self.offset;
        self.offset += len;
        self.emit(kind, start..self.offset);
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

    fn end_of_line(&mut self) -> usize {
        let text = self.source.text();
        if self.offset >= self.line_end {
            self.line_end = text[self.offset..]
                .find('\n')
                .map_or(text.len(), |index| self.offset + index);
        }
        if self.line_end < text.len()
            && self.line_end > self.offset
            && text.as_bytes()[self.line_end - 1] == b'\r'
        {
            self.line_end - 1
        } else {
            self.line_end
        }
    }

    fn string(&mut self, quote: Quote<'_>, limit: usize, depth: usize) -> Result<(), BadString> {
        use TokenKind::*;

        let start = self.offset;
        if depth >= MAX_NEST {
            return Err(BadString::Deep(start));
        }
        let text = self.source.text();
        let limit = if quote.delimiter.len() == 1 {
            limit.min(self.end_of_line())
        } else {
            limit
        };
        let opening = start..start + quote.prefix + quote.delimiter.len();
        self.offset = opening.end;
        if quote.interpolated {
            self.emit(StringOpen, opening.clone());
        }
        let mut segment = self.offset;
        while self.offset < limit {
            let rest = &text[self.offset..limit];
            if rest.starts_with(quote.delimiter) {
                if quote.interpolated {
                    self.string_text(segment);
                    self.take(StringClose, quote.delimiter.len());
                } else {
                    self.offset += quote.delimiter.len();
                    self.emit(String, start..self.offset);
                }
                return Ok(());
            }
            match rest.as_bytes()[0] {
                b'\\' if !quote.raw => self.escape(limit),
                b'{' | b'}' if quote.interpolated => {
                    if rest.as_bytes().get(1) == rest.as_bytes().first() {
                        self.offset += 2;
                    } else if rest.starts_with('{') {
                        self.string_text(segment);
                        self.take(FieldOpen, 1);
                        if !self.field(quote.delimiter, limit, depth + 1)? {
                            break;
                        }
                        segment = self.offset;
                    } else {
                        self.error("M1020", self.offset..self.offset + 1, "Unpaired brace '}'");
                        self.offset += 1;
                    }
                }
                b'\r' if !rest.starts_with("\r\n") => {
                    self.bad_carriage_return();
                    self.offset += 1;
                }
                _ => self.offset += rest.chars().next().unwrap().len_utf8(),
            }
        }
        if depth == 0 {
            self.offset = limit;
        }
        Err(BadString::Open(opening))
    }

    fn string_text(&mut self, start: usize) {
        if start < self.offset {
            self.emit(TokenKind::StringText, start..self.offset);
        }
    }

    fn bad_carriage_return(&mut self) {
        self.error(
            "M1003",
            self.offset..self.offset + 1,
            "Unexpected character U+000D",
        );
    }

    fn field(&mut self, delimiter: &str, limit: usize, depth: usize) -> Result<bool, BadString> {
        let text = self.source.text();
        let mut brackets = Vec::new();
        let mut braces = 0usize;
        while self.offset < limit {
            match text.as_bytes()[self.offset] {
                b'}' if braces == 0 => {
                    self.take(TokenKind::FieldClose, 1);
                    return Ok(true);
                }
                b':' if brackets.is_empty() => {
                    return Ok(self.format_suffix(delimiter, limit));
                }
                b'(' => brackets.push(b')'),
                b'[' => brackets.push(b']'),
                b'{' => {
                    brackets.push(b'}');
                    braces += 1;
                }
                b'}' => {
                    while let Some(close) = brackets.pop() {
                        if close == b'}' {
                            break;
                        }
                    }
                    braces -= 1;
                }
                ch @ (b')' | b']') if brackets.last() == Some(&ch) => {
                    brackets.pop();
                }
                _ => {}
            }
            match self.token(limit, depth) {
                Err(BadString::Open(_)) => return Ok(false),
                other => other?,
            }
        }
        Ok(false)
    }

    fn format_suffix(&mut self, delimiter: &str, limit: usize) -> bool {
        let text = self.source.text();
        let start = self.offset;
        let mut braces = 0usize;
        let mut reported = false;
        self.offset += 1;
        while self.offset < limit {
            let rest = &text[self.offset..limit];
            if rest.starts_with(delimiter) {
                break;
            }
            match rest.as_bytes()[0] {
                b'}' if braces == 0 => {
                    self.emit(TokenKind::FieldFormat, start..self.offset);
                    self.take(TokenKind::FieldClose, 1);
                    return true;
                }
                b'{' => {
                    if !reported {
                        self.error(
                            "M1012",
                            self.offset..self.offset + 1,
                            "Expected a format suffix, found '{'",
                        );
                        reported = true;
                    }
                    braces += 1;
                }
                b'}' => braces -= 1,
                b'\r' if !rest.starts_with("\r\n") => self.bad_carriage_return(),
                _ => {}
            }
            self.offset += rest.chars().next().unwrap().len_utf8();
        }
        false
    }

    fn escape(&mut self, limit: usize) {
        let start = self.offset;
        let text = self.source.text();
        let rest = &text[start + 1..limit];
        let (len, valid) = if let Some(hex) = rest.strip_prefix("u{") {
            unicode_escape(hex)
        } else {
            match rest.chars().next() {
                Some(ch @ ('\\' | '\'' | '"' | 'n' | 'r' | 't')) => (1 + ch.len_utf8(), true),
                Some(ch) if !matches!(ch, '\r' | '\n') => (1 + ch.len_utf8(), false),
                _ => (1, false),
            }
        };
        self.offset += len;
        if !valid {
            let escape = &text[start..self.offset];
            // Keep a diagnostic on a long malformed escape small, while retaining its full span.
            let shown = &escape[..escape.floor_char_boundary(escape.len().min(32))];
            let suffix = if shown.len() == escape.len() {
                ""
            } else {
                "…"
            };
            self.error(
                "M1008",
                start..self.offset,
                format!("Invalid escape {shown:?}{suffix}"),
            );
        }
    }

    fn error(&mut self, code: &'static str, range: Range<usize>, message: impl Into<String>) {
        let span = Span::new(self.source, range.start as u32..range.end as u32);
        self.diagnostics
            .push(Diagnostic::error(code, message).at(span));
    }
}

impl<'a> Quote<'a> {
    fn opening(text: &'a str) -> Option<Self> {
        let prefix = usize::from(text.starts_with(['r', '$']));
        let tail = text.get(prefix..)?.as_bytes();
        let quote = *tail.first()?;
        if !matches!(quote, b'\'' | b'"') {
            return None;
        }
        let count = if tail.get(1..3) == Some(&[quote; 2]) {
            3
        } else {
            1
        };
        Some(Self {
            delimiter: &text[prefix..prefix + count],
            prefix,
            raw: text.starts_with('r'),
            interpolated: text.starts_with('$'),
        })
    }
}

fn unicode_escape(text: &str) -> (usize, bool) {
    let end = text
        .find(['}', '"', '\'', '\\', '{', '\r', '\n'])
        .unwrap_or(text.len());
    if text.as_bytes().get(end) != Some(&b'}') {
        return (3 + prefix(&text[..end], |ch| ch.is_ascii_hexdigit()), false);
    }
    let digits = &text[..end];
    let scalar = digits
        .chars()
        .try_fold(0u32, |value, ch| {
            value.checked_mul(16)?.checked_add(ch.to_digit(16)?)
        })
        .and_then(char::from_u32);
    (4 + end, !digits.is_empty() && scalar.is_some())
}

fn block_comment(text: &str) -> (usize, bool) {
    let bytes = text.as_bytes();
    let mut depth = 1usize;
    let mut pos = 2;
    while pos + 1 < bytes.len() {
        match &bytes[pos..pos + 2] {
            b"#[" => {
                depth += 1;
                pos += 2;
            }
            b"]#" => {
                depth -= 1;
                pos += 2;
                if depth == 0 {
                    return (pos, true);
                }
            }
            _ => pos += 1,
        }
    }
    (bytes.len(), false)
}

fn documentation(text: &str) -> Option<usize> {
    for (relative, _) in text[2..].match_indices("]$") {
        let at = 2 + relative;
        if !text[..at].ends_with(char::is_whitespace) {
            continue;
        }
        let after = text[at + 2..].trim_start_matches([' ', '\t']);
        if after.is_empty() || after.starts_with('\n') || after.starts_with("\r\n") {
            return Some(at + 2);
        }
    }
    None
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
