//! Retain numeric literal spelling and sign until a scalar context is selected.

use super::context::{Direct, Expected};
use super::{Body, nodes, tokens, words};
use crate::numbers::{Number, integer_type};
use crate::scalar::Known;
use crate::states::{CheckResult, Site as StateSite, TypeState};
use crate::types::{ValueType, builtin_name};
use report::{Diagnostic, Span};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use syntax::{Node, NodeKind, Token, TokenKind};

/// The source number, which may be preceded by a unary sign.
struct Site<'a> {
    token: Token<'a>,
    whole: Range<u32>,
    negative: bool,
    last_minus: Option<(Token<'a>, bool)>,
    wrappers: Vec<Node<'a>>,
    selected: bool,
    defaulted: bool,
    held: bool,
}

impl<'a> Site<'a> {
    fn number(&self) -> Number<'_> {
        Number {
            text: self.token.text(),
            negative: self.negative,
        }
    }

    fn negation_overflow(&self, ty: &str) -> Option<(Token<'a>, bool, String)> {
        let (minus, reachable) = self.last_minus?;
        if self.negative || integer_type(ty).is_none() {
            return None;
        }
        let negative = Number {
            negative: true,
            ..self.number()
        };
        let message = Known::number(negative, ty)?.negate(ty).err()?;
        Some((minus, reachable, message))
    }
}

/// Expression nodes may wrap the same literal, but each literal is checked just once.
#[derive(Default)]
pub(super) struct Literals<'a> {
    sites: BTreeMap<u32, Site<'a>>,
    origins: HashMap<usize, SignedUse>,
    list_defaults: HashMap<usize, Node<'a>>,
    binding_defaults: HashMap<u32, BindingDefault<'a>>,
    default_help: Vec<DefaultAdvice>,
}

/// Each wrapper shares the source number but keeps its own sign.
#[derive(Clone, Copy)]
struct SignedUse {
    start: u32,
    negative: bool,
}

/// Where a type was chosen without a written type or a typed peer.
#[derive(Clone, Copy)]
enum DefaultSource<'a> {
    Scalar(Node<'a>),
    List(Node<'a>, Node<'a>),
    Range(Node<'a>, Node<'a>),
}

/// An annotation can change every use of this binding, not only the one in the error.
struct BindingDefault<'a> {
    source: DefaultSource<'a>,
    reads: usize,
    appends: Vec<Node<'a>>,
}

/// Check the rest of the binding's uses before adding an annotation to the message.
struct DefaultAdvice {
    error: Diagnostic,
    binding: u32,
    scalar: String,
    text: String,
}

impl Literals<'_> {
    pub(super) fn site(&self, node: Node<'_>) -> Option<StateSite> {
        self.origins
            .get(&node.id())
            .map(|site| StateSite::Literal(site.start))
    }

    pub(super) fn number(&self, node: Node<'_>) -> Option<Number<'_>> {
        let &SignedUse { start, negative } = self.origins.get(&node.id())?;
        Some(Number {
            negative,
            ..self.sites.get(&start)?.number()
        })
    }

    pub(super) fn untyped(&self, node: Node<'_>) -> Option<Number<'_>> {
        let site = self.number_site(node)?;
        if site.selected {
            None
        } else {
            self.number(node)
        }
    }

    fn number_site(&self, node: Node<'_>) -> Option<&Site<'_>> {
        self.sites.get(&self.origins.get(&node.id())?.start)
    }

    pub(super) fn for_conversion(&mut self, argument: Node<'_>) {
        if let Some(site) = self
            .origins
            .get(&argument.id())
            .and_then(|site| self.sites.get_mut(&site.start))
        {
            site.selected = true;
        }
    }

    pub(super) fn hold(&mut self, operand: Node<'_>) {
        if let Some(site) = self
            .origins
            .get(&operand.id())
            .and_then(|site| self.sites.get_mut(&site.start))
        {
            site.held = true;
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn hold_peer_literals(
        &mut self,
        peers: impl IntoIterator<Item = Node<'a>>,
        module: &'static str,
    ) {
        for peer in peers {
            if self.literals.untyped(peer).is_some() {
                self.literals.hold(peer);
                if let Some(&SignedUse { start, .. }) = self.literals.origins.get(&peer.id()) {
                    self.states.set_site(
                        StateSite::Literal(start),
                        self.literals.sites[&start].token.range(),
                        TypeState::Later(module),
                    );
                }
                self.leave_to(peer, module);
            }
        }
    }

    pub(super) fn literal(&mut self, node: Node<'a>) -> Option<ValueType> {
        let token = tokens(node).next()?;
        Some(match token.kind() {
            TokenKind::Number => {
                let start = token.range().start;
                let site = Site {
                    token,
                    whole: token.range(),
                    negative: false,
                    last_minus: None,
                    wrappers: Vec::new(),
                    selected: false,
                    defaulted: false,
                    held: false,
                };
                let default = self.types.named(site.number().default_type());
                self.literals.origins.insert(
                    node.id(),
                    SignedUse {
                        start,
                        negative: false,
                    },
                );
                self.literals.sites.insert(start, site);
                let site = StateSite::Literal(start);
                self.states
                    .set_site(site, token.range(), TypeState::Known(default));
                self.states.observe(token.range(), site);
                default
            }
            TokenKind::String => ValueType::STR,
            TokenKind::Word if matches!(token.text(), "True" | "False") => ValueType::BOOL,
            _ => return None,
        })
    }

    pub(super) fn wrapped_literal(&mut self, node: Node<'a>, inner: Node<'_>) {
        let Some(&SignedUse {
            start,
            mut negative,
        }) = self.literals.origins.get(&inner.id())
        else {
            return;
        };
        let site = self
            .literals
            .sites
            .get_mut(&start)
            .expect("registered literal");
        if node.kind() == NodeKind::Prefix {
            let Some(sign) = tokens(node).next() else {
                return;
            };
            if !matches!(sign.text(), "+" | "-") {
                return;
            }
            site.whole = node.range();
            if sign.text() == "-" {
                negative = !negative;
                site.last_minus = Some((sign, self.graph.reachable(self.block)));
            }
        }
        site.negative = negative;
        site.wrappers.push(node);
        self.literals
            .origins
            .insert(node.id(), SignedUse { start, negative });
    }

    pub(super) fn literal_context(&mut self, node: Node<'_>, expected: Option<&ValueType>) -> bool {
        self.select_number(node, expected, None)
    }

    pub(super) fn remember_list_default(&mut self, list: Node<'a>, item: Node<'a>, ty: &ValueType) {
        if list.kind() == NodeKind::List
            && self
                .literals
                .untyped(item)
                .is_some_and(|number| number.default_type() == builtin_name(ty))
            && self.literal_context(item, None)
        {
            self.literals.list_defaults.insert(list.id(), item);
        }
    }

    pub(super) fn remember_binding_default(&mut self, name: Token<'a>, value: Node<'a>) {
        let source = if let Some(&item) = self.literals.list_defaults.get(&value.id()) {
            Some(DefaultSource::List(value, item))
        } else {
            self.literals
                .number_site(value)
                .filter(|site| site.defaulted)
                .map(|_| DefaultSource::Scalar(value))
        };
        if let Some(source) = source {
            self.save_default_source(name, source);
        }
    }

    pub(super) fn remember_range_default(&mut self, pattern: Node<'a>, range: Node<'a>) {
        let mut bounds = nodes(range);
        let Some((lower, upper)) = bounds.next().zip(bounds.next()) else {
            return;
        };
        if range.kind() == NodeKind::Range
            && pattern.kind() == NodeKind::Name
            && [lower, upper].iter().all(|&bound| {
                self.literals.number_site(bound).is_some_and(|site| {
                    (!site.selected || site.defaulted) && site.number().default_type() == "i64"
                })
            })
            && let Some(name) = words(pattern).next()
        {
            self.save_default_source(name, DefaultSource::Range(lower, range));
        }
    }

    fn save_default_source(&mut self, name: Token<'a>, source: DefaultSource<'a>) {
        self.literals.binding_defaults.insert(
            name.range().start,
            BindingDefault {
                source,
                reads: 0,
                appends: Vec::new(),
            },
        );
    }

    pub(super) fn forget_default_source(&mut self, origin: Token<'_>) {
        // Even a same-type write can replace the literal's value on another path.
        self.literals.binding_defaults.remove(&origin.range().start);
    }

    pub(super) fn use_default_source(&mut self, origin: Token<'_>, parent: Option<Node<'a>>) {
        let Some(binding) = self
            .literals
            .binding_defaults
            .get_mut(&origin.range().start)
        else {
            return;
        };
        if matches!(binding.source, DefaultSource::List(..))
            && let Some(chain) = parent.filter(|node| node.kind() == NodeKind::Chain)
        {
            let mut parts = nodes(chain).skip(1);
            if let (Some(member), Some(args), None) = (parts.next(), parts.next(), parts.next())
                && member.kind() == NodeKind::Member
                && words(member)
                    .next()
                    .is_some_and(|name| name.text() == "append")
                && args.kind() == NodeKind::Arguments
                && let Some(value) = super::builtins::append_argument(args)
            {
                binding.appends.push(value);
                return;
            }
        }
        binding.reads += 1;
    }

    pub(super) fn report_with_default(
        &mut self,
        mut error: Diagnostic,
        value: Option<Node<'_>>,
        actual: &ValueType,
        expected: &str,
        scalar: &str,
    ) {
        if let Some((name, literal, source)) =
            value.and_then(|value| self.default_origin(value, actual))
        {
            let number = self.literals.number(literal).expect("defaulted literal");
            let default = if number.fractional() { "float" } else { "int" };
            error = error.with_related(
                format!("{} has the default type {default}", literal.text()),
                Span::new(self.source, literal.range()),
            );
            if let Some(text) = self.default_replacement(name, source, expected, scalar) {
                self.literals.default_help.push(DefaultAdvice {
                    error,
                    binding: name.range().start,
                    scalar: scalar.to_owned(),
                    text,
                });
                return;
            }
        }
        self.checked.diagnostics.push(error);
    }

    fn default_origin(
        &self,
        value: Node<'_>,
        actual: &ValueType,
    ) -> Option<(Token<'a>, Node<'a>, DefaultSource<'a>)> {
        let (base, indexed) = if value.kind() == NodeKind::Chain {
            let mut parts = nodes(value);
            match (parts.next(), parts.next(), parts.next()) {
                (Some(base), Some(index), None) if index.kind() == NodeKind::Brackets => {
                    (base, true)
                }
                _ => return None,
            }
        } else {
            (value, false)
        };
        let name = self.origins.get(&base.id())?;
        let start = name.range().start;
        let binding = self.literals.binding_defaults.get(&start)?;
        let literal = match binding.source {
            DefaultSource::List(_, item) if indexed => item,
            DefaultSource::Scalar(item) | DefaultSource::Range(item, _) if !indexed => item,
            _ => return None,
        };
        (builtin_name(actual) == self.literals.number(literal)?.default_type()
            && literal.text().len() <= 60)
            .then_some((*name, literal, binding.source))
    }

    fn default_replacement(
        &self,
        name: Token<'a>,
        source: DefaultSource<'a>,
        expected: &str,
        scalar: &str,
    ) -> Option<String> {
        let fits = |value| self.literal_fits(value, scalar);
        match source {
            DefaultSource::Scalar(literal) if fits(literal) => {
                Some(format!("Write the type: {}: {expected} = ...", name.text()))
            }
            DefaultSource::List(list, _) if nodes(list).all(fits) => Some(format!(
                "Write the type: {}: list[{expected}] = ...",
                name.text()
            )),
            DefaultSource::Range(literal, range)
                if integer_type(scalar).is_some() && nodes(range).take(2).all(fits) =>
            {
                let rest = (literal.range().end - range.range().start) as usize;
                let suffix = &range.text()[rest..];
                (suffix.len() <= 60 && !suffix.contains('\n'))
                    .then(|| format!("Write {expected}({}){suffix}", literal.text()))
            }
            _ => None,
        }
    }

    fn literal_fits(&self, value: Node<'_>, scalar: &str) -> bool {
        self.literals
            .number(value)
            .is_some_and(|number| number.fits(scalar) == Some(true))
    }

    pub(super) fn finish_default_help(&mut self) {
        for DefaultAdvice {
            mut error,
            binding,
            scalar,
            text,
        } in std::mem::take(&mut self.literals.default_help)
        {
            if self
                .literals
                .binding_defaults
                .get(&binding)
                .is_some_and(|binding| {
                    binding.reads == 1
                        && binding
                            .appends
                            .iter()
                            .all(|&value| self.literal_fits(value, &scalar))
                })
            {
                error = error.with_help(text);
            }
            self.checked.diagnostics.push(error);
        }
    }

    /// Prefer a typed peer; two untyped numbers use the floating type if either is floating.
    pub(super) fn peer_type<'n>(
        &self,
        peers: impl IntoIterator<Item = Node<'n>>,
    ) -> Option<ValueType> {
        let mut fallback: Option<ValueType> = None;
        for peer in peers {
            let TypeState::Known(ty) = self.type_state(peer) else {
                continue;
            };
            if self.literals.untyped(peer).is_none()
                && (super::members::string_literal(peer).is_none() || ty == ValueType::CHAR)
            {
                return Some(ty);
            }
            if fallback.is_none()
                || (ty == ValueType::F64
                    && fallback
                        .as_ref()
                        .is_some_and(|ty| integer_type(builtin_name(ty)).is_some()))
            {
                fallback = Some(ty);
            }
        }
        fallback
    }

    pub(super) fn type_with_peer(
        &mut self,
        node: Node<'a>,
        peer: &ValueType,
        allow_wider_integer: bool,
    ) -> Option<ValueType> {
        self.type_with_optional_peer(node, Some(peer), allow_wider_integer)
            .ok()
    }

    pub(super) fn type_with_optional_peer(
        &mut self,
        node: Node<'a>,
        peer: Option<&ValueType>,
        allow_wider_integer: bool,
    ) -> CheckResult {
        let Some(peer) = peer else {
            return self.type_with_contract(node, None);
        };
        if let Some(literal) = self.literals.untyped(node) {
            let integers = integer_type(builtin_name(peer)).is_some();
            // Integer comparisons use mathematical values, even at different widths.
            let context = if integers
                && (literal.default_type() == "f64"
                    || (allow_wider_integer && literal.fits(builtin_name(peer)) == Some(false)))
            {
                None
            } else {
                Some(peer)
            };
            if !self.literal_context(node, context) {
                return self.type_state(node).answer();
            }
        }
        self.type_with_expected(node, Some(peer), super::context::ExpectedFrom::Peer)
    }

    pub(super) fn select_literal(&mut self, node: Node<'_>, expected: &Expected) {
        match &expected.direct {
            Direct::Operand => {}
            Direct::Append => {
                self.select_number(node, Some(&expected.ty), Some(expected.origin.as_ref()));
            }
            Direct::Compound { count }
                if integer_type(builtin_name(&expected.ty)).is_some()
                    && self.literals.number(node).is_some_and(|number| {
                        number.default_type() == "f64" || (*count && number.negative)
                    }) => {}
            Direct::Literal | Direct::Compound { .. } => {
                self.literal_context(node, Some(&expected.ty));
            }
        }
    }

    fn select_number(
        &mut self,
        node: Node<'_>,
        expected: Option<&ValueType>,
        append: Option<Option<&Range<u32>>>,
    ) -> bool {
        let Some(&SignedUse { start, .. }) = self.literals.origins.get(&node.id()) else {
            return true;
        };
        if matches!(self.type_state(node), TypeState::Later(_)) {
            return false;
        }
        let expected = expected.map(|ty| super::rules::literal_base(self.types, ty));
        let site = self
            .literals
            .sites
            .get_mut(&start)
            .expect("registered literal");
        if site.selected {
            return !self.has_failure(node);
        }
        let number = site.number();
        let default = number.default_type();
        let defaulted = expected.is_none();
        let ty = expected.unwrap_or_else(|| self.types.named(default));
        let member =
            (self.types.is_union(&ty) && !self.types.applied_generic_alias(&ty)).then(|| {
                self.types
                    .literal_targets(&ty)
                    .into_iter()
                    .find(|member| number.fits(builtin_name(member)) == Some(true))
            });
        let (ty, mut fits) = match member {
            Some(Some(member)) => (member, true),
            Some(None) => (ty, false),
            None => match number.fits(builtin_name(&ty)) {
                Some(fits) => (ty, fits),
                None => return true,
            },
        };
        let overflow = (!fits)
            .then(|| site.negation_overflow(builtin_name(&ty)))
            .flatten();
        if matches!(overflow, Some((_, false, _))) {
            fits = true;
        }
        site.selected = true;
        site.defaulted = defaulted && fits;
        let token_range = site.token.range();
        if fits {
            for &wrapper in &site.wrappers {
                if !matches!(
                    self.states.at(wrapper),
                    TypeState::Failed(_) | TypeState::Later(_) | TypeState::Never
                ) {
                    self.states.set(wrapper, TypeState::Known(ty));
                }
            }
            self.states.set(node, TypeState::Known(ty));
            self.states
                .set_site(StateSite::Literal(start), token_range, TypeState::Known(ty));
        } else {
            let diagnostic = if let Some((operator, _, message)) = overflow {
                Diagnostic::error("M2012", message).at(Span::new(self.source, operator.range()))
            } else if let Some(origin) = append {
                let mut error = Diagnostic::error(
                    "M2008",
                    format!(
                        "Element has type {default}, expected {}",
                        self.types.display(&ty)
                    ),
                )
                .at(Span::new(self.source, site.whole.clone()));
                if let Some(origin) = origin {
                    error = error.with_related(
                        "List element type set here",
                        Span::new(self.source, origin.clone()),
                    );
                }
                error
            } else {
                literal_error(self.source, site, &self.types.display(&ty))
            };
            let cause = self.report_error(diagnostic);
            self.mark_failed(node, cause);
            self.states.set_site(
                StateSite::Literal(start),
                token_range,
                TypeState::Failed(cause),
            );
        }
        fits
    }

    pub(super) fn finish_literals(&mut self) {
        for (&start, site) in &self.literals.sites {
            if site.selected || site.held {
                continue;
            }
            let number = site.number();
            let ty = number.default_type();
            if number.fits(ty) == Some(false) {
                let diagnostic = match site.negation_overflow(ty) {
                    Some((_, false, _)) => continue,
                    Some((operator, true, message)) => Diagnostic::error("M2012", message)
                        .at(Span::new(self.source, operator.range())),
                    None => literal_error(self.source, site, ty),
                };
                let cause = crate::states::report_error(self.checked, diagnostic);
                self.states.set_site(
                    StateSite::Literal(start),
                    site.token.range(),
                    TypeState::Failed(cause),
                );
            }
        }
    }
}

fn literal_error(source: &std::sync::Arc<report::Source>, site: &Site<'_>, ty: &str) -> Diagnostic {
    // The source line supplies the full spelling without copying an arbitrarily large token into the message.
    Diagnostic::error("M2010", format!("Literal does not fit {ty}"))
        .at(Span::new(source, site.whole.clone()))
}
