//! Expand transparent aliases and preserve the identity of distinct scalar types.

use crate::has_syntax_error;
use crate::names::{builtin, declaration_name, import_names, nodes, tokens};
use report::{Diagnostic, Source, Span};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use syntax::{Element, Node, NodeKind, Token, TokenKind};

mod table;
use table::{Delimiter, Form, OptionSpelling, Piece, Table, TypeId};

pub(super) type ValueType = Arc<str>;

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
            table: RefCell::new(Table::default()),
            aliases: HashMap::new(),
            generic_aliases: HashSet::new(),
            failed_names: HashSet::new(),
            distinct: HashMap::new(),
            refinements: HashSet::new(),
            nominals: HashSet::new(),
            enums: HashMap::new(),
            traits: HashSet::new(),
            component_traits: HashMap::new(),
            value_names: declarations
                .iter()
                .filter_map(|&node| {
                    let kind = match node.kind() {
                        NodeKind::Function => "function",
                        NodeKind::Constant => "constant",
                        _ => return None,
                    };
                    let name = declaration_name(node)?;
                    Some((name.text(), (name, kind)))
                })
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
            for (used, dimension) in declaration_type_references(node) {
                if (!builtin(used) && !types.file_names.contains(used))
                    || types.value_name_in_type(used, dimension).is_some()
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
        if self.invalid_type_names(node, false).next().is_some() {
            return None;
        }
        let id = self.lower(node)?;
        Some(self.table.borrow().text(id).clone())
    }

    pub(super) fn invalid_type_names<'n>(
        &self,
        node: Node<'n>,
        dimension: bool,
    ) -> impl Iterator<Item = (Node<'n>, Token<'a>, &'static str)> {
        type_positions(node, dimension).filter_map(|(name, dimension)| {
            let (declared, kind) = self.value_name_in_type(name.text(), dimension)?;
            Some((name, declared, kind))
        })
    }

    fn value_name_in_type(&self, name: &str, dimension: bool) -> Option<(Token<'a>, &'static str)> {
        let &(declared, kind) = self.value_names.get(name)?;
        (!dimension || kind != "constant").then_some((declared, kind))
    }

    pub(super) fn is_declared_type(&self, name: &str) -> bool {
        self.nominals.contains(name)
            || self.distinct.contains_key(name)
            || self.traits.contains(name)
            || self.aliases.contains_key(name)
            || self.generic_aliases.contains(name)
    }

    pub(super) fn first_variant(&self, name: &str) -> Option<&str> {
        self.enums.get(name).copied().flatten()
    }

    pub(super) fn is_enum(&self, name: &str) -> bool {
        self.enums.contains_key(name)
    }

    pub(super) fn is_declared_application(&self, ty: &str) -> bool {
        let table = self.table.borrow();
        match table.id(ty).map(|id| table.form(id)) {
            Some(Form::Apply(base, _)) => self.is_declared_type(table.text(*base)),
            _ => ty
                .split_once('[')
                .is_some_and(|(base, _)| self.is_declared_type(base)),
        }
    }

    /// Read the immediate items even when the tuple's spelling is shortened.
    pub(super) fn tuple_parts(&self, ty: &str) -> Option<Vec<ValueType>> {
        let table = self.table.borrow();
        let parts = table.tuple_parts(ty)?;
        Some(parts.iter().map(|&id| table.text(id).clone()).collect())
    }

    pub(super) fn is_interned_tuple(&self, ty: &str) -> bool {
        self.table.borrow().tuple_parts(ty).is_some()
    }

    /// Reuse the element entry instead of spelling out a growing list chain.
    pub(super) fn list(&self, element: ValueType) -> ValueType {
        self.apply("list", [element])
    }

    pub(super) fn dictionary(&self, key: ValueType, value: ValueType) -> ValueType {
        self.apply("dict", [key, value])
    }

    fn apply(&self, head: &str, parts: impl IntoIterator<Item = ValueType>) -> ValueType {
        let mut table = self.table.borrow_mut();
        let head = table
            .id(head)
            .unwrap_or_else(|| table.intern_spelling(head.into()));
        let parts = parts
            .into_iter()
            .map(|part| table.intern_spelling(part))
            .collect();
        let id = table.intern(Form::Apply(head, parts));
        table.text(id).clone()
    }

    pub(super) fn dictionary_parts(&self, ty: &str) -> Option<(ValueType, ValueType)> {
        let table = self.table.borrow();
        let &[key, value] = table.applied_parts(ty, "dict")? else {
            return None;
        };
        Some((table.text(key).clone(), table.text(value).clone()))
    }

    pub(super) fn positional_callable(
        &self,
        inputs: Vec<ValueType>,
        result: ValueType,
    ) -> ValueType {
        let mut table = self.table.borrow_mut();
        let inputs = inputs
            .into_iter()
            .map(|ty| table.intern_spelling(ty))
            .collect();
        let result = table.intern_spelling(result);
        let id = table.intern(Form::Callable("fn".into(), inputs, result));
        table.text(id).clone()
    }

    pub(super) fn callable_inputs(&self, ty: &str) -> Option<Vec<ValueType>> {
        let table = self.table.borrow();
        let Form::Callable(_, inputs, _) = table.form(table.id(ty)?) else {
            return None;
        };
        Some(
            inputs
                .iter()
                .map(|&input| table.text(input).clone())
                .collect(),
        )
    }

    pub(super) fn callable_result(&self, ty: &str) -> Option<ValueType> {
        let table = self.table.borrow();
        let Form::Callable(_, _, result) = table.form(table.id(ty)?) else {
            return None;
        };
        Some(table.text(*result).clone())
    }

    pub(super) fn list_element(&self, ty: &str) -> Option<ValueType> {
        let table = self.table.borrow();
        if let Some(&[element]) = table.applied_parts(ty, "list") {
            return Some(table.text(element).clone());
        }
        // Some builtins still supply list types directly by spelling.
        Some(ty.strip_prefix("list[")?.strip_suffix(']')?.into())
    }

    /// Read one interned tuple item without copying or expanding the other items.
    pub(super) fn tuple_item(&self, ty: &str, offset: usize, from_end: bool) -> Option<ValueType> {
        let table = self.table.borrow();
        let parts = table.tuple_parts(ty)?;
        let position = if from_end {
            parts.len().checked_sub(offset)?
        } else {
            offset
        };
        Some(table.text(*parts.get(position)?).clone())
    }

    pub(super) fn applied_generic_alias(&self, ty: &str) -> bool {
        let table = self.table.borrow();
        table.id(ty).is_some_and(|id| table.has_generic_alias(id))
    }

    pub(super) fn rule_parts(&self, ty: &str) -> Option<RuleParts> {
        let table = self.table.borrow();
        let id = table.id(ty)?;
        Some(match table.form(id) {
            Form::Option(inner, _) => RuleParts::Option(table.text(*inner).clone()),
            Form::Union(members) => {
                RuleParts::Union(members.iter().map(|&id| table.text(id).clone()).collect())
            }
            Form::Dyn(interface) => RuleParts::Dyn(table.text(*interface).clone()),
            _ => RuleParts::Plain,
        })
    }

    pub(super) fn display(&self, ty: &str) -> Option<ValueType> {
        self.table.borrow().display(ty)
    }

    pub(super) fn mentions(&self, node: Node<'_>, names: &HashSet<&str>) -> bool {
        !names.is_empty() && type_references(node).any(|name| names.contains(name.text()))
    }

    pub(super) fn known_annotation(&self, node: Node<'_>, local: impl Fn(&str) -> bool) -> bool {
        type_references(node).all(|node| {
            let name = node.text();
            builtin(name) || self.file_names.contains(name) || local(name)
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

    pub(super) fn cast_target(&self, name: &str) -> Option<ValueType> {
        if self.failed_names.contains(name) {
            None
        } else if let Some(alias) = self.aliases.get(name) {
            Some(self.table.borrow().text((*alias)?).clone())
        } else if self.distinct.contains_key(name) || scalar_type(name) {
            Some(scalar_name(name).into())
        } else {
            None
        }
    }

    pub(super) fn is_distinct(&self, name: &str) -> bool {
        self.distinct.contains_key(name)
    }

    pub(super) fn distinct_base(&self, name: &str) -> Option<&str> {
        self.distinct.get(name)?.as_deref()
    }

    pub(super) fn refinement_base(&self, name: &str) -> Option<&str> {
        self.refinements
            .contains(name)
            .then(|| self.distinct_base(name))?
    }

    pub(super) fn is_nominal(&self, name: &str) -> bool {
        self.nominals.contains(name)
    }

    /// The module that types a member written after a type's name, such as a
    /// variant, a static method or a trait-qualified call.
    pub(super) fn qualified_module(&self, name: &str) -> Option<&'static str> {
        if self.traits.contains(name) {
            Some("M10")
        } else {
            (self.nominals.contains(name)
                || self.refinements.contains(name)
                || matches!(
                    name,
                    "StatsError"
                        | "ArithmeticError"
                        | "BorrowError"
                        | "ConstraintError"
                        | "ConversionError"
                        | "DeviceError"
                ))
            .then_some("M6")
        }
    }

    pub(super) fn is_component(&self, name: &str) -> bool {
        self.component_traits.contains_key(name)
    }

    pub(super) fn implements(&self, component: &str, name: &str) -> bool {
        self.component_traits
            .get(component)
            .is_some_and(|traits| traits.iter().any(|ty| ty.as_ref() == name))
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
        let (text, piece, group) = match element {
            Element::Node(child) => {
                let &id = parts.next()?;
                let text = table.text(id).as_ref();
                let group = child.kind() == NodeKind::Paren
                    && matches!(
                        node.kind(),
                        NodeKind::Binary
                            | NodeKind::Prefix
                            | NodeKind::Range
                            | NodeKind::Comparison
                    )
                    && !matches!(ungroup(child).kind(), NodeKind::Name | NodeKind::Literal);
                (text, Piece::Part(id), group)
            }
            Element::Token(token) if token.kind() != TokenKind::Newline => {
                (token.text(), Piece::Text(token.text().into()), false)
            }
            Element::Token(_) => continue,
        };
        if !out.is_empty()
            && (matches!(text, "->" | "|" | "+" | "=")
                || matches!(previous, "," | ":" | "->" | "|" | "+" | "=")
                || (previous == "extern" && text.starts_with('"'))
                || (previous.ends_with('"') && text == "fn")
                || (!group && previous.ends_with(word_char) && text.starts_with(word_char)))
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

fn declaration_type_references(node: Node<'_>) -> impl Iterator<Item = (&str, bool)> {
    let body = matches!(node.kind(), NodeKind::Alias | NodeKind::Type)
        .then(|| {
            nodes(node).find(|part| {
                !matches!(
                    part.kind(),
                    NodeKind::Attribute | NodeKind::Generics | NodeKind::Suite
                )
            })
        })
        .flatten();
    let parameters: HashSet<_> = nodes(node)
        .find(|part| part.kind() == NodeKind::Generics)
        .into_iter()
        .flat_map(nodes)
        .filter_map(|parameter| crate::names::words(parameter).next().map(Token::text))
        .collect();
    body.into_iter()
        .flat_map(|node| type_positions(node, false))
        .map(|(name, dimension)| (name.text(), dimension))
        .filter(move |(name, _)| !parameters.contains(name))
}

/// A name in a built-in shape position can refer to a constant rather than a type.
fn type_positions(node: Node<'_>, dimension: bool) -> impl Iterator<Item = (Node<'_>, bool)> {
    let mut work = vec![(node, dimension, None)];
    std::iter::from_fn(move || {
        while let Some((node, dimension, dimensions_from)) = work.pop() {
            if node.kind() == NodeKind::Name {
                return Some((node, dimension));
            }
            if let Some(inner) = write_type_argument(node) {
                work.push((inner, dimension, None));
                continue;
            }
            let mut children = nodes(node).peekable();
            let start = work.len();
            let shape = (node.kind() == NodeKind::Chain)
                .then(|| children.peek().copied())
                .flatten()
                .filter(|base| base.kind() == NodeKind::Name)
                .and_then(|base| dimensions_start(base.text()));
            let mut index = 0;
            while let Some(child) = children.next() {
                let qualified_prefix = node.kind() == NodeKind::Chain
                    && index == 0
                    && children
                        .peek()
                        .is_some_and(|link| link.kind() == NodeKind::Member);
                if !qualified_prefix {
                    work.push((
                        child,
                        dimension || dimensions_from.is_some_and(|first| index >= first),
                        if child.kind() == NodeKind::Brackets {
                            shape
                        } else {
                            None
                        },
                    ));
                }
                index += 1;
            }
            work[start..].reverse();
        }
        None
    })
}

pub(super) fn dimensions_start(base: &str) -> Option<usize> {
    matches!(base, "array" | "vec" | "matrix" | "tensor").then_some(1)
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
