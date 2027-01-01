//! Intern type forms by their parts, without expanding alias references.

use super::ValueType;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

/// A type's index in this file's table.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct TypeId(usize);

/// The immediate parts of a type or of a shape expression in a type.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) enum Form {
    Name(Arc<str>),
    Apply(TypeId, Box<[TypeId]>),
    GenericAlias(TypeId, Box<[TypeId]>),
    Option(TypeId, OptionSpelling),
    Union(Box<[TypeId]>),
    Callable(Arc<str>, Box<[TypeId]>, TypeId),
    Write(TypeId),
    Dyn(TypeId),
    Delimited(Delimiter, Box<[TypeId]>),
    Syntax(Box<[Piece]>),
}

/// A list of type arguments or callable inputs before its parent consumes it.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) enum Delimiter {
    Brackets,
    Parentheses,
}

/// The two spellings of an optional type that the checker exposes today.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) enum OptionSpelling {
    Suffix,
    Brackets,
}

/// A token or a type part in a shape, bound or callable parameter.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) enum Piece {
    Text(Arc<str>),
    Part(TypeId),
}

/// All entries are shallow, including when a type refers to the same alias twice.
#[derive(Default)]
pub(super) struct Table {
    indices: HashMap<Arc<Form>, TypeId>,
    by_text: HashMap<ValueType, TypeId>,
    entries: Vec<Entry>,
}

/// A single form and its short spelling for checker code not yet using the table.
struct Entry {
    form: Arc<Form>,
    text: ValueType,
    has_generic_alias: bool,
    display: OnceLock<ValueType>,
}

const TEXT_LIMIT: usize = 1024;

impl Table {
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn form(&self, id: TypeId) -> &Form {
        &self.entries[id.0].form
    }

    pub(super) fn text(&self, id: TypeId) -> &ValueType {
        &self.entries[id.0].text
    }

    pub(super) fn id(&self, text: &str) -> Option<TypeId> {
        self.by_text.get(text).copied()
    }

    pub(super) fn tuple_parts(&self, ty: &str) -> Option<&[TypeId]> {
        self.applied_parts(ty, "tuple")
    }

    pub(super) fn applied_parts(&self, ty: &str, head: &str) -> Option<&[TypeId]> {
        match self.form(self.id(ty)?) {
            Form::Apply(base, args) if self.text(*base).as_ref() == head => Some(args),
            _ => None,
        }
    }

    /// Keep the existing representation of a part that has no structural entry yet.
    pub(super) fn intern_spelling(&mut self, text: ValueType) -> TypeId {
        self.id(&text)
            .unwrap_or_else(|| self.intern(Form::Name(text)))
    }

    pub(super) fn has_generic_alias(&self, id: TypeId) -> bool {
        self.entries[id.0].has_generic_alias
    }

    pub(super) fn intern(&mut self, form: Form) -> TypeId {
        if let Some(&id) = self.indices.get(&form) {
            return id;
        }
        let id = TypeId(self.entries.len());
        let pieces = self.pieces(&form);
        let has_generic_alias = matches!(form, Form::GenericAlias(..))
            || pieces
                .iter()
                .any(|piece| matches!(piece, Piece::Part(part) if self.has_generic_alias(*part)));
        let size = pieces.iter().fold(0usize, |size, piece| {
            size.saturating_add(match piece {
                Piece::Text(text) => text.len(),
                Piece::Part(part) => self.text(*part).len(),
            })
        });
        let text: ValueType = if size > TEXT_LIMIT && !matches!(form, Form::Name(_)) {
            // Internal text readers must not mistake two shortened types for one.
            format!("\0{}\0", id.0).into()
        } else {
            let mut text = String::with_capacity(size);
            for piece in pieces {
                match piece {
                    Piece::Text(part) => text.push_str(&part),
                    Piece::Part(part) => text.push_str(self.text(part)),
                }
            }
            text.into()
        };
        let form = Arc::new(form);
        self.indices.insert(form.clone(), id);
        self.by_text.insert(text.clone(), id);
        self.entries.push(Entry {
            form,
            text,
            has_generic_alias,
            display: OnceLock::new(),
        });
        id
    }

    fn pieces(&self, form: &Form) -> Vec<Piece> {
        let text = |text: &'static str| Piece::Text(text.into());
        let mut pieces = Vec::new();
        match form {
            Form::Name(name) => pieces.push(Piece::Text(name.clone())),
            Form::Apply(base, args) | Form::GenericAlias(base, args) => {
                self.push_part(&mut pieces, *base, true);
                pieces.push(text("["));
                self.separated(&mut pieces, args, ", ", false);
                pieces.push(text("]"));
            }
            Form::Option(inner, OptionSpelling::Suffix) => {
                self.push_part(&mut pieces, *inner, true);
                pieces.push(text("?"));
            }
            Form::Option(inner, OptionSpelling::Brackets) => {
                pieces.extend([text("option["), Piece::Part(*inner), text("]")]);
            }
            Form::Union(parts) => self.separated(&mut pieces, parts, " | ", true),
            Form::Callable(head, args, result) => {
                pieces.extend([Piece::Text(head.clone()), text("(")]);
                self.separated(&mut pieces, args, ", ", false);
                pieces.extend([text(") -> "), Piece::Part(*result)]);
            }
            Form::Dyn(interface) => pieces.extend([text("dyn "), Piece::Part(*interface)]),
            Form::Write(inner) => pieces.extend([text("write "), Piece::Part(*inner)]),
            Form::Delimited(delimiter, parts) => {
                let (open, close) = match delimiter {
                    Delimiter::Brackets => ("[", "]"),
                    Delimiter::Parentheses => ("(", ")"),
                };
                pieces.push(text(open));
                self.separated(&mut pieces, parts, ", ", false);
                pieces.push(text(close));
            }
            Form::Syntax(parts) => pieces.extend_from_slice(parts),
        }
        pieces
    }

    fn separated(&self, pieces: &mut Vec<Piece>, parts: &[TypeId], separator: &str, group: bool) {
        for (i, &part) in parts.iter().enumerate() {
            if i > 0 {
                pieces.push(Piece::Text(separator.into()));
            }
            self.push_part(pieces, part, group);
        }
    }

    fn push_part(&self, pieces: &mut Vec<Piece>, id: TypeId, group: bool) {
        let group = group && matches!(self.form(id), Form::Union(_) | Form::Callable(..));
        if group {
            pieces.push(Piece::Text("(".into()));
        }
        pieces.push(Piece::Part(id));
        if group {
            pieces.push(Piece::Text(")".into()));
        }
    }

    /// Expand only the ends of a long type; each walk stops at its output limit.
    pub(super) fn display(&self, text: &str) -> Option<ValueType> {
        if !text.contains('\0') {
            return None;
        }
        let mut fields = text.split('\0');
        let mut out = fields.next().unwrap_or_default().to_owned();
        while let Some(id) = fields.next() {
            let Some(tail) = fields.next() else {
                return None;
            };
            let id = TypeId(id.parse().ok()?);
            let entry = self.entries.get(id.0)?;
            let display = entry.display.get_or_init(|| {
                format!(
                    "{}...{}",
                    self.display_end(id, false),
                    self.display_end(id, true),
                )
                .into()
            });
            out.push_str(display);
            out.push_str(tail);
        }
        Some(out.into())
    }

    fn display_end(&self, id: TypeId, reverse: bool) -> String {
        let mut stack = vec![Piece::Part(id)];
        let mut chars = Vec::new();
        const END_LIMIT: usize = 48;
        while let Some(piece) = stack.pop() {
            match piece {
                Piece::Text(text) if reverse => {
                    chars.extend(text.chars().rev().take(END_LIMIT - chars.len()));
                }
                Piece::Text(text) => chars.extend(text.chars().take(END_LIMIT - chars.len())),
                Piece::Part(id) => {
                    let pieces = self.pieces(self.form(id));
                    if reverse {
                        stack.extend(pieces);
                    } else {
                        stack.extend(pieces.into_iter().rev());
                    }
                }
            }
            if chars.len() >= END_LIMIT {
                break;
            }
        }
        if reverse {
            chars.reverse();
        }
        chars.into_iter().collect()
    }
}
