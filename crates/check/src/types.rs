//! Expand transparent aliases and preserve the identity of distinct scalar types.

use crate::names::{
    builtin, builtin_module, builtin_type_name, declaration_name, import_names, nodes, tokens,
    words,
};
use crate::{has_syntax_error, syntax_error_in};
use report::{Diagnostic, Source, Span};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use syntax::{Element, Node, NodeKind, Token, TokenKind};

mod table;
pub use table::TypeId;
use table::{Delimiter, Form, OptionSpelling, Piece};
pub(super) use table::{Table, builtin_name};

pub(super) type ValueType = TypeId;

pub(super) fn integer_layout(ty: &ValueType) -> Option<(bool, u32)> {
    crate::numbers::integer_type(builtin_name(ty))
}

/// The type forms a placement or operator rule needs to take apart.
pub(super) enum RuleParts {
    Option(ValueType),
    Union(Vec<ValueType>),
    Dyn(ValueType),
    Plain,
}

/// The file's type table and the declarations that give its entries meaning.
pub(super) struct TypeNames<'a> {
    table: RefCell<Table>,
    aliases: HashMap<&'a str, Option<TypeId>>,
    generic_aliases: HashSet<&'a str>,
    generic_nominals: HashSet<&'a str>,
    failed_names: HashSet<&'a str>,
    distinct: HashMap<&'a str, Option<ValueType>>,
    refinements: HashSet<&'a str>,
    nominals: HashSet<&'a str>,
    enums: HashMap<&'a str, Option<&'a str>>,
    traits: HashSet<&'a str>,
    component_traits: HashMap<&'a str, Vec<ValueType>>,
    file_names: HashSet<&'a str>,
    value_names: HashMap<&'a str, (Token<'a>, &'static str)>,
}

/// A transparent declaration and the local aliases referenced in its right side.
struct Alias<'a> {
    name: Token<'a>,
    rhs: Node<'a>,
    dependencies: Vec<(usize, Node<'a>)>,
}

/// The state of an alias in the iterative dependency walk.
#[derive(PartialEq, Eq, Clone, Copy)]
enum State {
    Unseen,
    Active(usize),
    Done,
}

impl<'a> TypeNames<'a> {
    pub(super) fn collect(
        declarations: &[Node<'a>],
        source: &Arc<Source>,
        diagnostics: &mut Vec<Diagnostic>,
        syntax_errors: &[u32],
    ) -> Self {
        let mut types = Self {
            table: RefCell::new(Table::new()),
            aliases: HashMap::new(),
            generic_aliases: HashSet::new(),
            generic_nominals: HashSet::new(),
            failed_names: HashSet::new(),
            distinct: HashMap::new(),
            refinements: HashSet::new(),
            nominals: HashSet::new(),
            enums: HashMap::new(),
            traits: HashSet::new(),
            component_traits: HashMap::new(),
            value_names: declarations
                .iter()
                .copied()
                .flat_map(value_declarations)
                .collect(),
            file_names: declarations
                .iter()
                .flat_map(|&node| {
                    if node.kind() == NodeKind::Import {
                        import_names(node)
                    } else {
                        declaration_name(node).into_iter().collect()
                    }
                })
                .map(Token::text)
                .collect(),
        };
        let mut aliases = Vec::new();
        let mut indices = HashMap::new();
        let mut names_seen = HashSet::new();
        let mut bases = Vec::new();
        let mut type_dependencies = HashMap::<&str, Vec<&str>>::new();
        for &node in declarations {
            let Some(name) = declaration_name(node) else {
                continue;
            };
            if !names_seen.insert(name.text()) {
                continue;
            }
            if has_type_header(node.kind()) && damaged_type_header(node, syntax_errors) {
                types.failed_names.insert(name.text());
            }
            for (used, position) in declaration_type_references(node) {
                if (!builtin(used) && !types.file_names.contains(used))
                    || types.value_name_in_type(used, position).is_some()
                {
                    types.failed_names.insert(name.text());
                } else {
                    type_dependencies.entry(used).or_default().push(name.text());
                }
            }
            match node.kind() {
                NodeKind::Alias => {
                    // Generic parameters have their own identities; do not expand an open alias.
                    if nodes(node).any(|part| part.kind() == NodeKind::Generics) {
                        types.generic_aliases.insert(name.text());
                        continue;
                    }
                    let Some(rhs) = nodes(node)
                        .find(|n| n.kind() != NodeKind::Attribute)
                        .filter(|&rhs| !has_syntax_error(rhs, syntax_errors))
                    else {
                        continue;
                    };
                    indices.insert(name.text(), aliases.len());
                    types.aliases.insert(name.text(), None);
                    aliases.push(Alias {
                        name,
                        rhs,
                        dependencies: Vec::new(),
                    });
                }
                NodeKind::Type => {
                    types.distinct.insert(name.text(), None);
                    if nodes(node).any(|part| part.kind() == NodeKind::Suite) {
                        types.refinements.insert(name.text());
                    } else {
                        types.nominals.insert(name.text());
                    }
                    if let Some(base) = nodes(node)
                        .find(|part| {
                            !matches!(part.kind(), NodeKind::Attribute | NodeKind::Generics)
                        })
                        .filter(|&base| !has_syntax_error(base, syntax_errors))
                    {
                        bases.push((name.text(), base));
                    }
                }
                NodeKind::Record | NodeKind::Component | NodeKind::Enum => {
                    types.nominals.insert(name.text());
                    if nodes(node).any(|part| part.kind() == NodeKind::Generics) {
                        types.generic_nominals.insert(name.text());
                    }
                    if node.kind() == NodeKind::Enum {
                        let first = nodes(node)
                            .find(|part| part.kind() == NodeKind::Suite)
                            .into_iter()
                            .flat_map(nodes)
                            .find(|part| part.kind() == NodeKind::Variant)
                            .and_then(|variant| crate::names::words(variant).next())
                            .map(Token::text);
                        types.enums.insert(name.text(), first);
                    }
                }
                NodeKind::Trait => {
                    types.traits.insert(name.text());
                }
                _ => {}
            }
        }
        let mut poisoned: Vec<_> = types.failed_names.iter().copied().collect();
        while let Some(name) = poisoned.pop() {
            if let Some(dependents) = type_dependencies.remove(name) {
                poisoned.extend(
                    dependents
                        .into_iter()
                        .filter(|&name| types.failed_names.insert(name)),
                );
            }
        }
        for alias in &mut aliases {
            alias.dependencies = type_references(alias.rhs)
                .filter_map(|node| indices.get(node.text()).map(|&id| (id, node)))
                .collect();
        }
        types.expand(&aliases, source, diagnostics);
        for (name, base) in bases {
            let base = types.annotation(base);
            types.distinct.insert(name, base);
        }
        for &component in declarations
            .iter()
            .filter(|node| node.kind() == NodeKind::Component)
        {
            if let Some(name) = declaration_name(component) {
                let traits = nodes(component)
                    .filter(|node| {
                        !matches!(
                            node.kind(),
                            NodeKind::Attribute | NodeKind::Generics | NodeKind::Suite
                        )
                    })
                    .filter_map(|node| types.annotation(node))
                    .collect();
                types.component_traits.entry(name.text()).or_insert(traits);
            }
        }
        types
    }

    fn expand(
        &mut self,
        aliases: &[Alias<'a>],
        source: &Arc<Source>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let mut states = vec![State::Unseen; aliases.len()];
        let mut cycle = vec![false; aliases.len()];
        let limit = syntax::MAX_BYTES;
        for start in 0..aliases.len() {
            if states[start] != State::Unseen {
                continue;
            }
            states[start] = State::Active(0);
            let mut stack = vec![(start, 0)];
            while let Some((id, edge)) = stack.last_mut() {
                let alias = &aliases[*id];
                match alias.dependencies.get(*edge) {
                    Some(&(dependency, use_site)) => {
                        *edge += 1;
                        match states[dependency] {
                            State::Unseen => {
                                states[dependency] = State::Active(stack.len());
                                stack.push((dependency, 0));
                            }
                            State::Active(first) => {
                                // One report per alias keeps overlapping cycles linear.
                                if stack[first..].iter().all(|&(id, _)| !cycle[id]) {
                                    let mut path = String::new();
                                    let mut diagnostic = Diagnostic::error(
                                        "M2004",
                                        format!(
                                            "Alias {} expands to itself",
                                            aliases[dependency].name.text()
                                        ),
                                    )
                                    .at(Span::new(source, use_site.range()));
                                    for &(id, _) in &stack[first..] {
                                        cycle[id] = true;
                                        let name = aliases[id].name;
                                        diagnostic = diagnostic.with_related(
                                            format!("Alias {}", name.text()),
                                            Span::new(source, name.range()),
                                        );
                                        path.push_str(name.text());
                                        path.push_str(" -> ");
                                    }
                                    path.push_str(aliases[dependency].name.text());
                                    diagnostics.push(
                                        diagnostic.with_cause(format!("The expansion is {path}.")),
                                    );
                                }
                            }
                            State::Done => {}
                        }
                    }
                    None => {
                        if !cycle[*id] {
                            let ty = self.lower(alias.rhs);
                            if self.table.get_mut().len() <= limit {
                                self.aliases.insert(alias.name.text(), ty);
                            } else {
                                diagnostics.push(
                                    Diagnostic::error(
                                        "M2004",
                                        format!(
                                            "Expanded alias {} is too large",
                                            alias.name.text()
                                        ),
                                    )
                                    .at(Span::new(source, alias.name.range())),
                                );
                            }
                        }
                        states[*id] = State::Done;
                        stack.pop();
                    }
                }
            }
        }
    }

    pub(super) fn annotation(&self, node: Node<'_>) -> Option<ValueType> {
        if type_positions(node, TypePosition::Type)
            .any(|(name, position)| self.value_name_in_type(name.text(), position).is_some())
        {
            return None;
        }
        self.lower(node)
    }

    pub(super) fn value_name_in_type(
        &self,
        name: &str,
        position: TypePosition,
    ) -> Option<(Option<Token<'a>>, &'static str)> {
        if position == TypePosition::Placement {
            return None;
        }
        let (declared, kind) = if let Some(&(declared, kind)) = self.value_names.get(name) {
            (Some(declared), kind)
        } else if self.file_names.contains(name) || builtin_type_name(name) || !builtin(name) {
            return None;
        } else if builtin_module(name) {
            (None, "module")
        } else {
            (None, "function")
        };
        match (position, kind) {
            (TypePosition::Dimension | TypePosition::DimensionQualifier, "constant")
            | (TypePosition::DimensionCallee, "function")
            | (TypePosition::Qualifier | TypePosition::DimensionQualifier, "module") => None,
            (TypePosition::Qualifier, _) if name == "std" && declared.is_none() => None,
            _ => Some((declared, kind)),
        }
    }

    pub(super) fn is_declared_type(&self, name: &str) -> bool {
        self.nominals.contains(name)
            || self.distinct.contains_key(name)
            || self.traits.contains(name)
            || self.aliases.contains_key(name)
            || self.generic_aliases.contains(name)
    }

    pub(super) fn first_variant(&self, name: &str) -> Option<&str> {
        self.enums.get(name).copied().flatten().or_else(|| {
            Some(match name {
                "StatsError" => "Empty",
                "ArithmeticError" => "Overflow",
                "BorrowError" => "OutOfBounds",
                "ConstraintError" => "Rejected",
                "ConversionError" => "OutOfRange",
                "DeviceError" => "TargetUnavailable",
                _ => return None,
            })
        })
    }

    pub(super) fn is_generic_declaration(&self, name: &str) -> bool {
        self.generic_aliases.contains(name) || self.generic_nominals.contains(name)
    }

    pub(super) fn is_trait_name(&self, name: &str) -> bool {
        self.traits.contains(name)
            || matches!(
                name,
                "Device" | "Numeric" | "Ordered" | "Send" | "Sync" | "Pure" | "Deterministic"
            )
    }

    pub(super) fn is_enum(&self, ty: &ValueType) -> bool {
        self.with_name(ty, |name| self.enums.contains_key(name))
            .unwrap_or(false)
    }

    pub(super) fn is_declared_application(&self, ty: &ValueType) -> bool {
        self.application_head(ty)
            .is_some_and(|base| self.is_declared_type(&base))
    }

    /// An applied record, enum or component has a known nominal declaration.
    pub(super) fn generic_nominal_head(&self, ty: &ValueType) -> Option<Arc<str>> {
        self.application_head(ty)
            .filter(|name| self.generic_nominals.contains(name.as_ref()))
    }

    /// The name of the constructor, not a spelling of the application.
    pub(super) fn application_head(&self, ty: &ValueType) -> Option<Arc<str>> {
        let table = self.table.borrow();
        match table.form(*ty) {
            Form::Apply(base, _) | Form::GenericAlias(base, _) => match table.form(*base) {
                Form::Name(name) => Some(name.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn has_head(&self, ty: &ValueType, head: &str) -> bool {
        self.application_head(ty).as_deref() == Some(head)
    }

    pub(super) fn applied_part(
        &self,
        ty: &ValueType,
        head: &str,
        index: usize,
    ) -> Option<ValueType> {
        self.table
            .borrow()
            .applied_parts(*ty, head)?
            .get(index)
            .copied()
    }

    /// Read the immediate items even when the tuple's spelling is shortened.
    pub(super) fn tuple_parts(&self, ty: &ValueType) -> Option<Vec<ValueType>> {
        Some(self.table.borrow().tuple_parts(*ty)?.to_vec())
    }

    pub(super) fn is_interned_tuple(&self, ty: &ValueType) -> bool {
        self.table.borrow().tuple_parts(*ty).is_some()
    }

    /// A call with an open input pack needs generic expansion first.
    pub(super) fn has_packed_inputs(&self, ty: ValueType) -> bool {
        let table = self.table.borrow();
        matches!(table.form(ty), Form::Callable(_, inputs, _) if inputs
            .iter()
            .any(|&slot| matches!(table.form(slot), Form::Pack(_))))
    }

    /// Tuple positions and a variadic slice's type may depend on pack expansion.
    pub(super) fn has_packed_items(&self, ty: ValueType) -> bool {
        let table = self.table.borrow();
        matches!(table.form(ty), Form::Pack(_))
            || table
                .tuple_parts(ty)
                .or_else(|| table.applied_parts(ty, "slice"))
                .is_some_and(|items| {
                    items
                        .iter()
                        .any(|&item| matches!(table.form(item), Form::Pack(_)))
                })
    }

    /// Reuse the element entry instead of spelling out a growing list chain.
    pub(super) fn list(&self, element: ValueType) -> ValueType {
        self.apply("list", [element])
    }

    pub(super) fn optional(&self, inner: ValueType) -> ValueType {
        self.table
            .borrow_mut()
            .intern(Form::Option(inner, OptionSpelling::Suffix))
    }

    pub(super) fn open_part(&self) -> ValueType {
        self.table.borrow_mut().intern(Form::Open)
    }

    pub(super) fn has_open_part(&self, ty: ValueType) -> bool {
        self.table.borrow().has_open(ty)
    }

    pub(super) fn dictionary(&self, key: ValueType, value: ValueType) -> ValueType {
        self.apply("dict", [key, value])
    }

    pub(super) fn apply(
        &self,
        head: &str,
        parts: impl IntoIterator<Item = ValueType>,
    ) -> ValueType {
        let head = self.named(head);
        self.table
            .borrow_mut()
            .intern(Form::Apply(head, parts.into_iter().collect()))
    }

    pub(super) fn dictionary_parts(&self, ty: &ValueType) -> Option<(ValueType, ValueType)> {
        let table = self.table.borrow();
        let &[key, value] = table.applied_parts(*ty, "dict")? else {
            return None;
        };
        Some((key, value))
    }

    pub(super) fn positional_callable(
        &self,
        inputs: Vec<ValueType>,
        result: ValueType,
    ) -> ValueType {
        self.table
            .borrow_mut()
            .intern(Form::Callable("fn".into(), inputs.into(), result))
    }

    pub(super) fn callable_input(
        &self,
        ty: ValueType,
        before: String,
        after: &'static str,
    ) -> ValueType {
        if before.is_empty() && after.is_empty() {
            return ty;
        }
        let mut table = self.table.borrow_mut();
        if before == "write " && after.is_empty() {
            table.intern(Form::Write(ty))
        } else {
            table.intern(Form::Input(before.into(), ty, after.into()))
        }
    }

    pub(super) fn callable_inputs(&self, ty: &ValueType) -> Option<Vec<ValueType>> {
        let table = self.table.borrow();
        let Form::Callable(_, inputs, _) = table.form(*ty) else {
            return None;
        };
        inputs
            .iter()
            .map(|&input| {
                let input = match table.form(input) {
                    Form::Input(_, ty, _) | Form::Write(ty) => *ty,
                    Form::Pack(_) => return None,
                    _ => input,
                };
                Some(input)
            })
            .collect()
    }

    /// The access word of a positional input, before the type wrapper is stripped.
    pub(super) fn callable_input_access(
        &self,
        callable: ValueType,
        index: usize,
    ) -> Option<&'static str> {
        let table = self.table.borrow();
        let Form::Callable(_, inputs, _) = table.form(callable) else {
            return None;
        };
        match table.form(*inputs.get(index)?) {
            Form::Write(_) => Some("write"),
            Form::Input(before, _, _) => match before.split_whitespace().next() {
                Some("owned") => Some("owned"),
                Some("read") => Some("read"),
                Some("copy") => Some("copy"),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn callable_result(&self, ty: &ValueType) -> Option<ValueType> {
        let table = self.table.borrow();
        let Form::Callable(_, _, result) = table.form(*ty) else {
            return None;
        };
        Some(*result)
    }

    pub(super) fn callable_access(&self, ty: ValueType) -> Option<&'static str> {
        let table = self.table.borrow();
        let Form::Callable(head, _, _) = table.form(ty) else {
            return None;
        };
        match head.split_whitespace().next() {
            Some("owned") => Some("owned"),
            Some("write") => Some("write"),
            _ => None,
        }
    }

    /// `write` before a slice's item says how it may be reached, not what a copy of it is.
    pub(super) fn without_write(&self, ty: ValueType) -> ValueType {
        let table = self.table.borrow();
        match table.form(ty) {
            Form::Write(inner) => *inner,
            _ => ty,
        }
    }

    pub(super) fn list_element(&self, ty: &ValueType) -> Option<ValueType> {
        self.applied_part(ty, "list", 0)
    }

    /// Resolve a tuple index to its position from the start and the item at that position.
    pub(super) fn tuple_item(
        &self,
        ty: &ValueType,
        offset: usize,
        from_end: bool,
    ) -> Option<(usize, ValueType)> {
        let table = self.table.borrow();
        let parts = table.tuple_parts(*ty)?;
        let position = if from_end {
            parts.len().checked_sub(offset)?
        } else {
            offset
        };
        Some((position, *parts.get(position)?))
    }

    pub(super) fn applied_generic_alias(&self, ty: &ValueType) -> bool {
        self.table.borrow().has_generic_alias(*ty)
    }

    pub(super) fn rule_parts(&self, ty: &ValueType) -> RuleParts {
        let table = self.table.borrow();
        match table.form(*ty) {
            Form::Option(inner, _) => RuleParts::Option(*inner),
            Form::Union(members) => RuleParts::Union(members.to_vec()),
            Form::Dyn(interface) => RuleParts::Dyn(*interface),
            _ => RuleParts::Plain,
        }
    }

    pub(super) fn named(&self, name: &str) -> ValueType {
        TypeId::builtin(name)
            .unwrap_or_else(|| self.table.borrow_mut().intern(Form::Name(name.into())))
    }

    pub(super) fn canonical(&self, ty: ValueType) -> TypeId {
        self.table.borrow().canonical(ty)
    }

    pub(super) fn same(&self, left: ValueType, right: ValueType) -> bool {
        left == right || self.canonical(left) == self.canonical(right)
    }

    /// Compare the known parts of two types without treating a hole as evidence.
    pub(super) fn parts_can_match(&self, a: ValueType, b: ValueType) -> bool {
        let table = self.table.borrow();
        let mut work = vec![(a, b)];
        let mut seen = HashSet::new();
        while let Some((a, b)) = work.pop() {
            let (a, b) = (table.canonical(a), table.canonical(b));
            if a == b || !seen.insert((a, b)) {
                continue;
            }
            match (table.form(a), table.form(b)) {
                (Form::Open, _) | (_, Form::Open) => {}
                (Form::Apply(a, aa), Form::Apply(b, bb)) if a == b && aa.len() == bb.len() => {
                    work.extend(aa.iter().copied().zip(bb.iter().copied()));
                }
                (Form::Option(a, _), Form::Option(b, _)) => work.push((*a, *b)),
                _ => return false,
            }
        }
        true
    }

    pub(super) fn with_name<T>(&self, ty: &ValueType, f: impl FnOnce(&str) -> T) -> Option<T> {
        self.table.borrow().name(*ty).map(f)
    }

    pub(super) fn integer_argument(&self, ty: ValueType) -> Option<u128> {
        let table = self.table.borrow();
        let Form::Number(text) = table.form(ty) else {
            return None;
        };
        crate::numbers::Number {
            text,
            negative: false,
        }
        .integer_magnitude()
    }

    /// A qualified path refers to what its first name declares.
    pub(super) fn root_name(&self, ty: &ValueType, application: bool) -> Option<Arc<str>> {
        let table = self.table.borrow();
        let mut ty = *ty;
        if application && let Form::Apply(base, _) | Form::GenericAlias(base, _) = table.form(ty) {
            ty = *base;
        }
        loop {
            match table.form(ty) {
                Form::Name(name) => return Some(name.clone()),
                Form::Qualified(base, _) => ty = *base,
                _ => return None,
            }
        }
    }

    pub(super) fn display(&self, ty: &ValueType) -> Arc<str> {
        self.table.borrow().display(*ty).clone()
    }

    pub(super) fn into_table(self) -> Table {
        self.table.into_inner()
    }

    pub(super) fn mentions(&self, node: Node<'_>, names: &HashSet<&str>) -> bool {
        !names.is_empty() && type_references(node).any(|name| names.contains(name.text()))
    }

    pub(super) fn known_annotation(&self, node: Node<'_>, local: impl Fn(&str) -> bool) -> bool {
        type_positions(node, TypePosition::Type).all(|(node, position)| {
            let name = node.text();
            position == TypePosition::Placement
                || local(name)
                || ((builtin(name) || self.file_names.contains(name))
                    && self.value_name_in_type(name, position).is_none())
        })
    }

    pub(super) fn failed_type_name(&self, name: &str) -> bool {
        self.failed_names.contains(name) || self.aliases.get(name).is_some_and(Option::is_none)
    }

    fn lower(&self, node: Node<'_>) -> Option<TypeId> {
        let mut table = self.table.borrow_mut();
        let mut work = vec![Lower::Visit(node, false)];
        let mut parts = Vec::new();
        while let Some(next) = work.pop() {
            match next {
                Lower::Visit(node, path) => {
                    let node = ungroup(node);
                    if node.kind() == NodeKind::Error {
                        return None;
                    }
                    if node.kind() == NodeKind::Name {
                        let name = node.text();
                        if !path && self.failed_names.contains(name) {
                            return None;
                        }
                        let id = if !path && let Some(alias) = self.aliases.get(name) {
                            (*alias)?
                        } else {
                            let name = if path { name } else { scalar_name(name) };
                            table.intern(Form::Name(name.into()))
                        };
                        parts.push(id);
                        continue;
                    }
                    let start = parts.len();
                    work.push(Lower::Build(node, start));
                    if let Some(inner) = write_type_argument(node) {
                        work.push(Lower::Visit(inner, false));
                        continue;
                    }
                    let children: Vec<_> = nodes(node).collect();
                    let qualified = node.kind() == NodeKind::Chain
                        && children
                            .get(1)
                            .is_some_and(|part| part.kind() == NodeKind::Member);
                    work.extend(
                        children
                            .into_iter()
                            .enumerate()
                            .rev()
                            .map(|(index, child)| Lower::Visit(child, index == 0 && qualified)),
                    );
                }
                Lower::Build(node, start) => {
                    let id = lower_form(&mut table, node, &parts[start..], &self.generic_aliases)?;
                    parts.truncate(start);
                    parts.push(id);
                }
            }
        }
        parts.pop()
    }

    /// Find the type a written name denotes, independently of how it can be used.
    pub(super) fn type_named(&self, name: &str) -> Option<ValueType> {
        if self.failed_names.contains(name) {
            None
        } else if let Some(alias) = self.aliases.get(name) {
            *alias
        } else if self.is_declared_type(name) || builtin_type_name(name) {
            Some(self.named(scalar_name(name)))
        } else {
            None
        }
    }

    pub(super) fn cast_target(&self, name: &str) -> Option<ValueType> {
        self.type_named(name)
            .filter(|ty| scalar_type(builtin_name(ty)) || self.is_distinct(ty))
    }

    pub(super) fn is_alias(&self, name: &str) -> bool {
        self.aliases.contains_key(name)
    }

    pub(super) fn is_distinct(&self, ty: &ValueType) -> bool {
        self.with_name(ty, |name| self.distinct.contains_key(name))
            .unwrap_or(false)
    }

    pub(super) fn distinct_base(&self, ty: &ValueType) -> Option<ValueType> {
        self.with_name(ty, |name| self.distinct.get(name).copied().flatten())?
    }

    pub(super) fn refinement_base(&self, ty: &ValueType) -> Option<ValueType> {
        self.with_name(ty, |name| self.named_refinement_base(name))?
    }

    pub(super) fn named_refinement_base(&self, name: &str) -> Option<ValueType> {
        self.refinements
            .contains(name)
            .then(|| self.distinct.get(name).copied().flatten())?
    }

    pub(super) fn is_nominal(&self, name: &str) -> bool {
        self.nominals.contains(name)
    }

    /// The module that types a member written after a type's name, such as a
    /// variant, a static method or a trait-qualified call.
    pub(super) fn qualified_module(&self, name: &str) -> Option<&'static str> {
        self.with_name(&self.type_named(name)?, |name| {
            if self.is_generic_declaration(name) {
                Some("M7")
            } else if self.is_trait_name(name) {
                Some("M10")
            } else {
                (self.nominals.contains(name)
                    || self.refinements.contains(name)
                    || self.first_variant(name).is_some())
                .then_some("M6")
            }
        })?
    }

    pub(super) fn is_component(&self, ty: &ValueType) -> bool {
        self.root_name(ty, true)
            .is_some_and(|name| self.component_traits.contains_key(name.as_ref()))
    }

    pub(super) fn implements(&self, component: &ValueType, trait_type: &ValueType) -> bool {
        self.root_name(component, true).is_some_and(|name| {
            self.component_traits
                .get(name.as_ref())
                .is_some_and(|traits| traits.iter().any(|&ty| self.same(ty, *trait_type)))
        })
    }
}

/// A stack entry for the postorder walk of an annotation.
enum Lower<'a> {
    Visit(Node<'a>, bool),
    Build(Node<'a>, usize),
}

fn lower_form(
    table: &mut Table,
    node: Node<'_>,
    parts: &[TypeId],
    generic_aliases: &HashSet<&str>,
) -> Option<TypeId> {
    let form = match node.kind() {
        NodeKind::Literal
            if tokens(node)
                .next()
                .is_some_and(|token| token.kind() == TokenKind::Number) =>
        {
            Form::Number(node.text().into())
        }
        NodeKind::Binary if is_union(node) && parts.len() > 1 => {
            if let Form::Write(first) = table.form(parts[0]) {
                let mut members = parts.to_vec();
                members[0] = *first;
                Form::Write(table.intern(Form::Union(members.into())))
            } else {
                Form::Union(parts.into())
            }
        }
        NodeKind::Parameter
            if matches!(parts, [_])
                && tokens(node)
                    .next()
                    .is_some_and(|word| word.text() == "write") =>
        {
            Form::Write(parts[0])
        }
        NodeKind::Parameter if matches!(parts, [_]) => {
            let access = tokens(node).next()?;
            Form::Input(format!("{} ", access.text()).into(), parts[0], "".into())
        }
        NodeKind::Pack => Form::Pack(*parts.first()?),
        NodeKind::Brackets => Form::Delimited(Delimiter::Brackets, parts.into()),
        NodeKind::Parameters => Form::Delimited(Delimiter::Parentheses, parts.into()),
        NodeKind::DynType => Form::Dyn(*parts.first()?),
        NodeKind::FunctionType => {
            let [parameters, result] = parts else {
                return None;
            };
            let Form::Delimited(Delimiter::Parentheses, parameters) = table.form(*parameters)
            else {
                return None;
            };
            let head = tokens(node)
                .filter(|token| token.kind() != TokenKind::Newline)
                .take_while(|token| token.text() != "->")
                .map(Token::text)
                .collect::<Vec<_>>()
                .join(" ");
            Form::Callable(head.into(), parameters.clone(), *result)
        }
        NodeKind::Chain if matches!(parts, [_]) && write_type_argument(node).is_some() => {
            let mut inner = parts[0];
            for token in tokens(node).filter(|token| matches!(token.text(), "?" | "??")) {
                inner = lower_options(table, inner, token.text());
            }
            Form::Write(inner)
        }
        NodeKind::Chain => return lower_chain(table, node, parts, generic_aliases),
        _ => syntax_form(table, node, parts)?,
    };
    Some(table.intern(form))
}

/// The single unnamed, comma-free operand that `write(...)` wraps in a type position.
pub(super) fn write_type_argument(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() != NodeKind::Chain
        || tokens(node)
            .any(|token| !matches!(token.text(), "?" | "??") && token.kind() != TokenKind::Newline)
    {
        return None;
    }
    let mut parts = nodes(node);
    let base = parts.next()?;
    let arguments = parts.next()?;
    if base.kind() != NodeKind::Name
        || base.text() != "write"
        || arguments.kind() != NodeKind::Arguments
        || parts.next().is_some()
        || tokens(arguments).any(|token| token.text() == ",")
    {
        return None;
    }
    let mut values = nodes(arguments);
    let value = values.next()?;
    (values.next().is_none() && !matches!(value.kind(), NodeKind::Argument | NodeKind::Generator))
        .then_some(value)
}

fn lower_chain(
    table: &mut Table,
    node: Node<'_>,
    parts: &[TypeId],
    generic_aliases: &HashSet<&str>,
) -> Option<TypeId> {
    if tokens(node)
        .any(|token| !matches!(token.text(), "?" | "??") && token.kind() != TokenKind::Newline)
    {
        let form = syntax_form(table, node, parts)?;
        return Some(table.intern(form));
    }
    let (&first, parts) = parts.split_first()?;
    let mut base = first;
    let mut parts = parts.iter();
    for element in node.children().skip(1) {
        match element {
            Element::Node(node) => {
                let &part = parts.next()?;
                let form = match table.form(part) {
                    Form::Delimited(Delimiter::Brackets, args)
                        if node.kind() == NodeKind::Brackets =>
                    {
                        match (table.form(base), args.as_ref()) {
                            (Form::Name(name), [inner]) if name.as_ref() == "option" => {
                                Form::Option(*inner, OptionSpelling::Brackets)
                            }
                            (Form::Name(name), _) if generic_aliases.contains(name.as_ref()) => {
                                Form::GenericAlias(base, args.clone())
                            }
                            _ => Form::Apply(base, args.clone()),
                        }
                    }
                    _ if node.kind() == NodeKind::Member => Form::Qualified(base, part),
                    _ => Form::Syntax([Piece::Part(base), Piece::Part(part)].into()),
                };
                base = table.intern(form);
            }
            Element::Token(token) if matches!(token.text(), "?" | "??") => {
                base = lower_options(table, base, token.text());
            }
            Element::Token(_) => {}
        }
    }
    Some(base)
}

fn lower_options(table: &mut Table, mut inner: TypeId, suffix: &str) -> TypeId {
    for _ in suffix.bytes() {
        inner = table.intern(Form::Option(inner, OptionSpelling::Suffix));
    }
    inner
}

fn syntax_form(table: &Table, node: Node<'_>, parts: &[TypeId]) -> Option<Form> {
    let mut out = Vec::new();
    let mut parts = parts.iter();
    let mut previous = "";
    for element in node.children() {
        let (text, first, piece, group) = match element {
            Element::Node(child) => {
                let &id = parts.next()?;
                let text = ungroup(child).text();
                let group = child.kind() == NodeKind::Paren
                    && matches!(
                        node.kind(),
                        NodeKind::Binary
                            | NodeKind::Prefix
                            | NodeKind::Range
                            | NodeKind::Comparison
                    )
                    && !matches!(ungroup(child).kind(), NodeKind::Name | NodeKind::Literal);
                (text, table.first(id), Piece::Part(id), group)
            }
            Element::Token(token) if token.kind() != TokenKind::Newline => (
                token.text(),
                token.text().chars().next(),
                Piece::Text(token.text().into()),
                false,
            ),
            Element::Token(_) => continue,
        };
        if !out.is_empty()
            && (matches!(text, "->" | "|" | "+" | "=")
                || matches!(previous, "," | ":" | "->" | "|" | "+" | "=")
                || (previous == "extern" && first == Some('"'))
                || (previous.ends_with('"') && text == "fn")
                || (!group && previous.ends_with(word_char) && first.is_some_and(word_char)))
        {
            out.push(Piece::Text(" ".into()));
        }
        if group {
            out.extend([Piece::Text("(".into()), piece, Piece::Text(")".into())]);
        } else {
            out.push(piece);
        }
        previous = match element {
            Element::Node(child) => child.text(),
            Element::Token(token) => token.text(),
        };
    }
    (!out.is_empty()).then(|| Form::Syntax(out.into()))
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_union(node: Node<'_>) -> bool {
    tokens(node)
        .filter(|token| token.kind() != TokenKind::Newline)
        .all(|token| token.text() == "|")
}

fn value_declarations(node: Node<'_>) -> impl Iterator<Item = (&str, (Token<'_>, &'static str))> {
    let (names, kind) = match node.kind() {
        NodeKind::Function => (declaration_name(node).into_iter().collect(), "function"),
        NodeKind::Constant => (declaration_name(node).into_iter().collect(), "constant"),
        NodeKind::Import
            if words(node)
                .next()
                .is_some_and(|word| word.text() == "import") =>
        {
            (import_names(node), "module")
        }
        _ => (Vec::new(), ""),
    };
    names
        .into_iter()
        .map(move |name| (name.text(), (name, kind)))
}

fn damaged_type_header(node: Node<'_>, errors: &[u32]) -> bool {
    let range = node.range();
    let end = nodes(node)
        .find(|part| part.kind() == NodeKind::Suite)
        .map_or(range.end, |suite| suite.range().start + 1);
    syntax_error_in(range.start..end, errors)
}

fn has_type_header(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Alias
            | NodeKind::Type
            | NodeKind::Enum
            | NodeKind::Record
            | NodeKind::Component
            | NodeKind::Trait
    )
}

pub(super) fn header_type(parent: NodeKind, child: NodeKind) -> bool {
    (has_type_header(parent) || parent == NodeKind::Impl)
        && !matches!(
            child,
            NodeKind::Attribute
                | NodeKind::Generics
                | NodeKind::Suite
                | NodeKind::Modifier
                | NodeKind::Predicate
        )
}

fn declaration_type_references(node: Node<'_>) -> impl Iterator<Item = (&str, TypePosition)> {
    let parameters: HashSet<_> = nodes(node)
        .find(|part| part.kind() == NodeKind::Generics)
        .into_iter()
        .flat_map(nodes)
        .filter_map(|parameter| crate::names::words(parameter).next().map(Token::text))
        .collect();
    nodes(node)
        .filter(move |part| header_type(node.kind(), part.kind()))
        .flat_map(|node| type_positions(node, TypePosition::Type))
        .filter(|&(_, position)| position != TypePosition::Placement)
        .map(|(name, position)| (name.text(), position))
        .filter(move |(name, _)| !parameters.contains(name))
}

/// How a part of a type is read, including the non-type pieces of a shape.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TypePosition {
    Type,
    Dimension,
    DimensionCallee,
    DimensionQualifier,
    Qualifier,
    Placement,
}

impl TypePosition {
    pub(super) fn is_dimension(self) -> bool {
        matches!(
            self,
            Self::Dimension | Self::DimensionCallee | Self::DimensionQualifier
        )
    }

    pub(super) fn argument(head: Option<&str>, index: usize, node: Node<'_>) -> Self {
        if head == Some("tensor") && crate::availability::tensor_option(node) {
            Self::Placement
        } else if index > 0
            && head.is_some_and(|name| matches!(name, "array" | "vec" | "matrix" | "tensor"))
        {
            Self::Dimension
        } else {
            Self::Type
        }
    }
}

pub(super) fn type_positions(
    node: Node<'_>,
    position: TypePosition,
) -> impl Iterator<Item = (Node<'_>, TypePosition)> {
    use TypePosition::{
        Dimension, DimensionCallee, DimensionQualifier, Placement, Qualifier, Type,
    };
    let mut work = vec![(node, position, None)];
    std::iter::from_fn(move || {
        while let Some((node, position, arguments_of)) = work.pop() {
            if node.kind() == NodeKind::Name || position == Placement {
                return Some((node, position));
            }
            if !position.is_dimension()
                && let Some(inner) = write_type_argument(node)
            {
                work.push((inner, position, None));
                continue;
            }
            let mut children = nodes(node).peekable();
            let start = work.len();
            let head = (node.kind() == NodeKind::Chain)
                .then(|| children.peek().copied())
                .flatten()
                .filter(|base| base.kind() == NodeKind::Name)
                .map(Node::text);
            let mut index = 0;
            while let Some(child) = children.next() {
                let qualified_prefix = node.kind() == NodeKind::Chain
                    && index == 0
                    && children
                        .peek()
                        .is_some_and(|link| link.kind() == NodeKind::Member);
                let position = if position.is_dimension() {
                    match (head, index, child.kind()) {
                        (Some(_), 0, NodeKind::Name) => {
                            match children.peek().copied().map(Node::kind) {
                                Some(NodeKind::Arguments) => DimensionCallee,
                                Some(NodeKind::Member) => DimensionQualifier,
                                _ => Dimension,
                            }
                        }
                        // Layout queries take a type even inside a value calculation.
                        (Some("sizeof" | "alignof"), 1, NodeKind::Arguments) => Type,
                        _ => Dimension,
                    }
                } else {
                    match TypePosition::argument(arguments_of, index, child) {
                        Type if qualified_prefix => Qualifier,
                        argument => argument,
                    }
                };
                work.push((
                    child,
                    position,
                    head.filter(|_| child.kind() == NodeKind::Brackets),
                ));
                index += 1;
            }
            work[start..].reverse();
        }
        None
    })
}

fn type_references(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut root = Some(node);
    let mut levels = Vec::new();
    std::iter::from_fn(move || {
        loop {
            if let Some(node) = root.take() {
                if node.kind() == NodeKind::Name {
                    return Some(node);
                }
                if let Some(inner) = write_type_argument(node) {
                    root = Some(inner);
                    continue;
                }
                levels.push(nodes(node).peekable());
            }
            let children = levels.last_mut()?;
            match children.next() {
                Some(node)
                    if node.kind() == NodeKind::Name
                        && children
                            .peek()
                            .is_some_and(|member| member.kind() == NodeKind::Member) => {}
                Some(node) => root = Some(node),
                None => {
                    levels.pop();
                }
            }
        }
    })
}

fn ungroup(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == NodeKind::Paren {
        let Some(inner) = nodes(node).next() else {
            break;
        };
        node = inner;
    }
    node
}

pub(super) fn scalar_name(name: &str) -> &str {
    match name {
        "int" | "isize" => "i64",
        "usize" => "u64",
        "float" => "f64",
        _ => name,
    }
}

pub(super) fn scalar_type(name: &str) -> bool {
    matches!(
        scalar_name(name),
        "i8" | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "f8e4m3fn"
            | "f8e5m2"
            | "f16"
            | "bf16"
            | "f32"
            | "f64"
            | "char"
    )
}
