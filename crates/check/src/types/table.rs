//! Intern type forms by their parts, without expanding alias references.

use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

/// An interned type identity. Compare it only with IDs from the same checked file.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TypeId(usize);

macro_rules! builtin_names {
    ($($id:ident = $variant:ident => $name:literal),+ $(,)?) => {
        enum Builtin { $($variant),+ }

        impl TypeId {
            $(pub(crate) const $id: Self = Self(Builtin::$variant as usize);)+

            pub(super) fn builtin(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$id),)+
                    _ => None,
                }
            }
        }

        const BUILTIN_NAMES: &[&str] = &[$($name),+];
    };
}

builtin_names! {
    I8 = I8 => "i8", I16 = I16 => "i16", I32 = I32 => "i32", I64 = I64 => "i64", I128 = I128 => "i128",
    U8 = U8 => "u8", U16 = U16 => "u16", U32 = U32 => "u32", U64 = U64 => "u64", U128 = U128 => "u128",
    F8E4M3FN = F8e4m3fn => "f8e4m3fn", F8E5M2 = F8e5m2 => "f8e5m2", F16 = F16 => "f16", BF16 = Bf16 => "bf16",
    F32 = F32 => "f32", F64 = F64 => "f64", BOOL = Bool => "bool", CHAR = Char => "char", STR = Str => "str",
    BYTES = Bytes => "bytes", UNIT = Unit => "unit", NONE = None => "None", NEVER = Never => "never",
}

/// The name of a built-in scalar for the scalar evaluator, not a type spelling.
pub(crate) fn builtin_name(ty: &TypeId) -> &'static str {
    BUILTIN_NAMES.get(ty.0).copied().unwrap_or("")
}

/// The immediate parts of a type or of a shape expression in a type.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) enum Form {
    Name(Arc<str>),
    Number(Arc<str>),
    Open,
    Apply(TypeId, Box<[TypeId]>),
    GenericAlias(TypeId, Box<[TypeId]>),
    Option(TypeId, OptionSpelling),
    Union(Box<[TypeId]>),
    Callable(Arc<str>, Box<[TypeId]>, TypeId),
    Input(Arc<str>, TypeId, Arc<str>),
    Pack(TypeId),
    Write(TypeId),
    Dyn(TypeId),
    Qualified(TypeId, TypeId),
    Delimited(Delimiter, Box<[TypeId]>),
    Syntax(Box<[Piece]>),
}

impl Form {
    fn canonicalize(&mut self, part: impl Fn(&mut TypeId)) {
        match self {
            Self::Name(_) | Self::Number(_) | Self::Open => {}
            Self::Option(inner, spelling) => {
                part(inner);
                *spelling = OptionSpelling::Suffix;
            }
            Self::Input(_, ty, _) | Self::Pack(ty) | Self::Write(ty) | Self::Dyn(ty) => part(ty),
            Self::Qualified(root, member) => {
                part(root);
                part(member);
            }
            Self::Apply(base, args)
            | Self::GenericAlias(base, args)
            | Self::Callable(_, args, base) => {
                part(base);
                args.iter_mut().for_each(part);
            }
            Self::Union(parts) | Self::Delimited(_, parts) => parts.iter_mut().for_each(part),
            Self::Syntax(pieces) => {
                for piece in pieces {
                    if let Piece::Part(ty) = piece {
                        part(ty);
                    }
                }
            }
        }
    }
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
pub(crate) struct Table {
    indices: HashMap<Arc<Form>, TypeId>,
    entries: Vec<Entry>,
}

/// A form and its lazily rendered text; only output consumers read the text.
struct Entry {
    form: Arc<Form>,
    canonical: TypeId,
    bytes: usize,
    first: Option<char>,
    has_generic_alias: bool,
    has_open: bool,
    display: OnceLock<Arc<str>>,
}

const DISPLAY_BYTES: usize = 1024;

impl Table {
    pub(super) fn new() -> Self {
        let mut table = Self::default();
        for name in BUILTIN_NAMES {
            table.intern(Form::Name((*name).into()));
        }
        table
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn form(&self, id: TypeId) -> &Form {
        &self.entries[id.0].form
    }

    pub(super) fn name(&self, id: TypeId) -> Option<&str> {
        match self.form(id) {
            Form::Name(name) => Some(name),
            _ => None,
        }
    }

    pub(super) fn tuple_parts(&self, ty: TypeId) -> Option<&[TypeId]> {
        self.applied_parts(ty, "tuple")
    }

    pub(super) fn applied_parts(&self, ty: TypeId, head: &str) -> Option<&[TypeId]> {
        match self.form(ty) {
            Form::Apply(base, args) if self.name(*base) == Some(head) => Some(args),
            _ => None,
        }
    }

    pub(super) fn has_generic_alias(&self, id: TypeId) -> bool {
        self.entries[id.0].has_generic_alias
    }

    pub(super) fn first(&self, id: TypeId) -> Option<char> {
        self.entries[id.0].first
    }

    pub(super) fn has_open(&self, id: TypeId) -> bool {
        self.entries[id.0].has_open
    }

    pub(crate) fn canonical(&self, id: TypeId) -> TypeId {
        self.entries[id.0].canonical
    }

    pub(super) fn intern(&mut self, form: Form) -> TypeId {
        if let Some(&id) = self.indices.get(&form) {
            return id;
        }
        let pieces = self.pieces(&form);
        let canonical = if matches!(form, Form::Option(_, OptionSpelling::Brackets))
            || pieces
                .iter()
                .any(|piece| matches!(piece, Piece::Part(ty) if self.canonical(*ty) != *ty))
        {
            // Every child already has its canonical entry, even in a deep alias.
            let mut normalized = form.clone();
            normalized.canonicalize(|ty| *ty = self.canonical(*ty));
            Some(if let Some(&id) = self.indices.get(&normalized) {
                id
            } else {
                let parts = self.pieces(&normalized);
                self.insert(normalized, parts, None)
            })
        } else {
            None
        };
        self.insert(form, pieces, canonical)
    }

    fn insert(&mut self, form: Form, pieces: Vec<Piece>, canonical: Option<TypeId>) -> TypeId {
        let id = TypeId(self.entries.len());
        let has_generic_alias = matches!(form, Form::GenericAlias(..))
            || pieces
                .iter()
                .any(|piece| matches!(piece, Piece::Part(part) if self.has_generic_alias(*part)));
        let has_open = matches!(form, Form::Open)
            || pieces
                .iter()
                .any(|piece| matches!(piece, Piece::Part(part) if self.has_open(*part)));
        let first = pieces.iter().find_map(|piece| match piece {
            Piece::Text(text) => text.chars().next(),
            Piece::Part(part) => self.first(*part),
        });
        let bytes = pieces.iter().fold(0usize, |size, piece| {
            size.saturating_add(match piece {
                Piece::Text(text) => text.len(),
                Piece::Part(part) => self.entries[part.0].bytes,
            })
        });
        let form = Arc::new(form);
        self.indices.insert(form.clone(), id);
        self.entries.push(Entry {
            form,
            canonical: canonical.unwrap_or(id),
            bytes,
            first,
            has_generic_alias,
            has_open,
            display: OnceLock::new(),
        });
        id
    }

    fn pieces(&self, form: &Form) -> Vec<Piece> {
        let text = |text: &'static str| Piece::Text(text.into());
        let mut pieces = Vec::new();
        match form {
            Form::Name(name) | Form::Number(name) => pieces.push(Piece::Text(name.clone())),
            Form::Open => pieces.push(text("?")),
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
            Form::Input(before, ty, after) => pieces.extend([
                Piece::Text(before.clone()),
                Piece::Part(*ty),
                Piece::Text(after.clone()),
            ]),
            Form::Pack(ty) => pieces.extend([text("*"), Piece::Part(*ty)]),
            Form::Dyn(interface) => pieces.extend([text("dyn "), Piece::Part(*interface)]),
            Form::Write(inner) => pieces.extend([text("write "), Piece::Part(*inner)]),
            Form::Qualified(root, member) => {
                pieces.extend([Piece::Part(*root), Piece::Part(*member)]);
            }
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
    pub(crate) fn display(&self, id: TypeId) -> &Arc<str> {
        let entry = &self.entries[id.0];
        entry.display.get_or_init(|| {
            if let Form::Name(name) = self.form(id) {
                name.clone()
            } else if entry.bytes > DISPLAY_BYTES {
                format!(
                    "{}...{}",
                    self.display_end(id, false, 48),
                    self.display_end(id, true, 48),
                )
                .into()
            } else {
                self.display_end(id, false, entry.bytes).into()
            }
        })
    }

    fn display_end(&self, id: TypeId, reverse: bool, limit: usize) -> String {
        let mut stack = vec![Piece::Part(id)];
        let mut chars = Vec::new();
        while let Some(piece) = stack.pop() {
            match piece {
                Piece::Text(text) if reverse => {
                    chars.extend(text.chars().rev().take(limit - chars.len()));
                }
                Piece::Text(text) => chars.extend(text.chars().take(limit - chars.len())),
                Piece::Part(id) => {
                    let pieces = self.pieces(self.form(id));
                    if reverse {
                        stack.extend(pieces);
                    } else {
                        stack.extend(pieces.into_iter().rev());
                    }
                }
            }
            if chars.len() >= limit {
                break;
            }
        }
        if reverse {
            chars.reverse();
        }
        chars.into_iter().collect()
    }
}
