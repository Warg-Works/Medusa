//! Expand transparent aliases and preserve the identity of distinct scalar types.

use crate::has_syntax_error;
use crate::names::{builtin, declaration_name, import_names, nodes, words};
use report::{Diagnostic, Source, Span};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use syntax::{Element, Node, NodeKind, Token, TokenKind};

pub(super) type ValueType = Arc<str>;

/// Canonical spellings of resolved aliases and names of types that do not expand.
pub(super) struct TypeNames<'a> {
    aliases: HashMap<&'a str, Option<ValueType>>,
    distinct: HashMap<&'a str, Option<ValueType>>,
    refinements: HashSet<&'a str>,
    nominals: HashSet<&'a str>,
    enums: HashSet<&'a str>,
    traits: HashSet<&'a str>,
    component_traits: HashMap<&'a str, Vec<ValueType>>,
    file_names: HashSet<&'a str>,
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
            aliases: HashMap::new(),
            distinct: HashMap::new(),
            refinements: HashSet::new(),
            nominals: HashSet::new(),
            enums: HashSet::new(),
            traits: HashSet::new(),
            component_traits: HashMap::new(),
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
        for &node in declarations {
            let Some(name) = declaration_name(node) else {
                continue;
            };
            if !names_seen.insert(name.text()) {
                continue;
            }
            match node.kind() {
                NodeKind::Alias => {
                    // Generic parameters have their own identities; do not expand an open alias.
                    let Some(rhs) = nodes(node)
                        .find(|n| n.kind() != NodeKind::Attribute)
                        .filter(|&rhs| {
                            rhs.kind() != NodeKind::Generics
                                && !has_syntax_error(rhs, syntax_errors)
                        })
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
                        types.enums.insert(name.text());
                    }
                }
                NodeKind::Trait => {
                    types.traits.insert(name.text());
                }
                _ => {}
            }
        }
        for alias in &mut aliases {
            alias.dependencies = type_parts(alias.rhs)
                .filter_map(|part| match part {
                    TypePart::Name(node) => indices.get(node.text()).map(|&id| (id, node)),
                    TypePart::Token(_) => None,
                })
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
        // Share expanded aliases. Bound the total materialized spelling so a chain such
        // as A = tuple[B, B] cannot multiply allocations at every step.
        let mut budget = syntax::MAX_BYTES;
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
                            let ty = self.render(alias.rhs, &mut budget);
                            match ty {
                                Ok(ty) => {
                                    self.aliases.insert(alias.name.text(), ty);
                                }
                                Err(()) => diagnostics.push(
                                    Diagnostic::error(
                                        "M2004",
                                        format!(
                                            "Expanded alias {} is too large",
                                            alias.name.text()
                                        ),
                                    )
                                    .at(Span::new(source, alias.name.range())),
                                ),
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
        let mut budget = syntax::MAX_BYTES;
        self.render(node, &mut budget).ok().flatten()
    }

    pub(super) fn mentions(&self, node: Node<'_>, names: &HashSet<&str>) -> bool {
        !names.is_empty()
            && type_parts(node)
                .any(|part| matches!(part, TypePart::Name(name) if names.contains(name.text())))
    }

    pub(super) fn known_annotation(&self, node: Node<'_>, local: impl Fn(&str) -> bool) -> bool {
        type_parts(node).all(|part| match part {
            TypePart::Name(node) => {
                let name = node.text();
                builtin(name) || self.file_names.contains(name) || local(name)
            }
            TypePart::Token(_) => true,
        })
    }

    fn render(&self, node: Node<'_>, budget: &mut usize) -> Result<Option<ValueType>, ()> {
        let node = ungroup(node);
        if node.kind() == NodeKind::Name {
            return Ok(self.spelling(node.text()));
        }
        let mut output = String::new();
        let mut previous = "";
        for part in type_parts(node) {
            let canon;
            let text = match part {
                TypePart::Name(node) => {
                    let Some(ty) = self.spelling(node.text()) else {
                        return Ok(None);
                    };
                    canon = ty;
                    canon.as_ref()
                }
                TypePart::Token(token) => token.text(),
            };
            let space = !output.is_empty()
                && (matches!(text, "->" | "|" | "+" | "=")
                    || matches!(previous, "," | ":" | "->" | "|" | "+" | "=")
                    || (previous == "extern" && text.starts_with('"'))
                    || (previous.ends_with('"') && text == "fn")
                    || (previous.ends_with(|c: char| c.is_alphanumeric() || c == '_')
                        && text.starts_with(|c: char| c.is_alphanumeric() || c == '_')));
            let added = text.len() + usize::from(space);
            *budget = budget.checked_sub(added).ok_or(())?;
            if space {
                output.push(' ');
            }
            output.push_str(text);
            previous = match part {
                TypePart::Token(token) => token.text(),
                TypePart::Name(node) => node.text(),
            };
        }
        Ok((!output.is_empty()).then(|| output.into()))
    }

    fn spelling(&self, name: &str) -> Option<ValueType> {
        self.aliases
            .get(name)
            .cloned()
            .unwrap_or_else(|| Some(scalar_name(name).into()))
    }

    pub(super) fn cast_target(&self, name: &str) -> Option<ValueType> {
        if let Some(alias) = self.aliases.get(name) {
            alias.clone()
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
            (self.nominals.contains(name) || self.refinements.contains(name)).then_some("M6")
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

/// A simple type name to expand, or a token that remains as written.
#[derive(Clone, Copy)]
enum TypePart<'a> {
    Name(Node<'a>),
    Token(Token<'a>),
}

fn type_parts(node: Node<'_>) -> impl Iterator<Item = TypePart<'_>> {
    let mut root = Some((node, false));
    let mut levels = Vec::new();
    std::iter::from_fn(move || {
        loop {
            if let Some((mut node, binds)) = root.take() {
                if node.kind() == NodeKind::Paren {
                    let inner = ungroup(node);
                    if !binds || matches!(inner.kind(), NodeKind::Name | NodeKind::Literal) {
                        node = inner;
                    }
                }
                if node.kind() == NodeKind::Name {
                    return Some(TypePart::Name(node));
                }
                levels.push((node.kind(), node.children().peekable()));
            }
            let (kind, children) = levels.last_mut()?;
            match children.next() {
                Some(Element::Node(node))
                    if node.kind() == NodeKind::Name
                        && matches!(children.peek(), Some(Element::Node(member)) if member.kind() == NodeKind::Member) =>
                {
                    if let Some(word) = words(node).next() {
                        return Some(TypePart::Token(word));
                    }
                }
                Some(Element::Node(node)) => {
                    let binds = matches!(
                        kind,
                        NodeKind::Chain
                            | NodeKind::Binary
                            | NodeKind::Prefix
                            | NodeKind::Comparison
                            | NodeKind::Range
                    );
                    root = Some((node, binds));
                }
                Some(Element::Token(token))
                    if token.text() == ","
                        && matches!(kind, NodeKind::Brackets | NodeKind::Parameters)
                        && matches!(children.peek(), Some(Element::Token(end)) if matches!(end.text(), "]" | ")")) =>
                    {}
                Some(Element::Token(token)) if token.kind() != TokenKind::Newline => {
                    return Some(TypePart::Token(token));
                }
                Some(Element::Token(_)) => {}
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
