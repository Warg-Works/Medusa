//! Retain numeric literal spelling and sign until a scalar context is selected.

use super::context::{Direct, Expected};
use super::{Body, tokens};
use crate::numbers::{Number, integer_type};
use crate::states::{Site as StateSite, TypeState};
use crate::types::ValueType;
use report::{Diagnostic, Span};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use syntax::{Node, NodeKind, Token, TokenKind};

/// The source number, which may be preceded by a unary sign.
struct Site<'a> {
    token: Token<'a>,
    whole: Range<u32>,
    negative: bool,
    selected: bool,
    held: bool,
}

impl Site<'_> {
    fn number(&self) -> Number<'_> {
        Number {
            text: self.token.text(),
            negative: self.negative,
        }
    }
}

/// Expression nodes may wrap the same literal, but each literal is checked just once.
#[derive(Default)]
pub(super) struct Literals<'a> {
    sites: BTreeMap<u32, Site<'a>>,
    origins: HashMap<usize, u32>,
}

impl Literals<'_> {
    pub(super) fn site(&self, node: Node<'_>) -> Option<StateSite> {
        self.origins
            .get(&node.id())
            .copied()
            .map(StateSite::Literal)
    }

    pub(super) fn number(&self, node: Node<'_>) -> Option<Number<'_>> {
        self.sites
            .get(self.origins.get(&node.id())?)
            .map(Site::number)
    }

    pub(super) fn untyped(&self, node: Node<'_>) -> Option<Number<'_>> {
        let site = self.sites.get(self.origins.get(&node.id())?)?;
        (!site.selected).then(|| site.number())
    }

    pub(super) fn for_conversion(&mut self, argument: Node<'_>) {
        if let Some(site) = self
            .origins
            .get(&argument.id())
            .and_then(|start| self.sites.get_mut(start))
        {
            site.selected = true;
        }
    }

    pub(super) fn hold(&mut self, operand: Node<'_>) {
        if let Some(site) = self
            .origins
            .get(&operand.id())
            .and_then(|start| self.sites.get_mut(start))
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
                if let Some(&start) = self.literals.origins.get(&peer.id()) {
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
        Some(
            match token.kind() {
                TokenKind::Number => {
                    let start = token.range().start;
                    let site = Site {
                        token,
                        whole: token.range(),
                        negative: false,
                        selected: false,
                        held: false,
                    };
                    let default = site.number().default_type();
                    self.literals.origins.insert(node.id(), start);
                    self.literals.sites.insert(start, site);
                    let site = StateSite::Literal(start);
                    self.states
                        .set_site(site, token.range(), TypeState::Known(default.into()));
                    self.states.observe(token.range(), site);
                    default
                }
                TokenKind::String => "str",
                TokenKind::Word if matches!(token.text(), "True" | "False") => "bool",
                _ => return None,
            }
            .into(),
        )
    }

    pub(super) fn wrapped_literal(&mut self, node: Node<'_>, inner: Node<'_>) {
        let Some(&start) = self.literals.origins.get(&inner.id()) else {
            return;
        };
        if node.kind() == NodeKind::Prefix {
            let Some(sign) = tokens(node).next().map(Token::text) else {
                return;
            };
            let site = self
                .literals
                .sites
                .get_mut(&start)
                .expect("registered literal");
            if site.whole.start != start || !matches!(sign, "+" | "-") {
                return;
            }
            site.whole = node.range();
            site.negative = sign == "-";
        }
        self.literals.origins.insert(node.id(), start);
    }

    pub(super) fn literal_context(&mut self, node: Node<'_>, expected: Option<&str>) -> bool {
        self.select_number(node, expected, None)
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
                && (super::members::string_literal(peer).is_none() || ty.as_ref() == "char")
            {
                return Some(ty);
            }
            if fallback.is_none()
                || (ty.as_ref() == "f64"
                    && fallback
                        .as_deref()
                        .is_some_and(|ty| integer_type(ty).is_some()))
            {
                fallback = Some(ty);
            }
        }
        fallback
    }

    pub(super) fn type_with_peer(
        &mut self,
        node: Node<'a>,
        peer: &str,
        allow_wider_integer: bool,
    ) -> Option<ValueType> {
        if let Some(literal) = self.literals.untyped(node) {
            let integers = integer_type(peer).is_some();
            // Integer comparisons use mathematical values, even at different widths.
            let context = if integers
                && (literal.default_type() == "f64"
                    || (allow_wider_integer && literal.fits(peer) == Some(false)))
            {
                None
            } else {
                Some(peer)
            };
            if !self.literal_context(node, context) {
                return None;
            }
        }
        self.type_for_contract(node, peer)
    }

    pub(super) fn select_literal(&mut self, node: Node<'_>, expected: &Expected) {
        match &expected.direct {
            Direct::Operand => {}
            Direct::Append => {
                self.select_number(node, Some(&expected.ty), Some(expected.origin.as_ref()));
            }
            Direct::Compound { count }
                if integer_type(&expected.ty).is_some()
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
        expected: Option<&str>,
        append: Option<Option<&Range<u32>>>,
    ) -> bool {
        let Some(&start) = self.literals.origins.get(&node.id()) else {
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
        let ty = expected.as_deref().unwrap_or(default);
        let member =
            (self.types.is_union(ty) && !self.types.applied_generic_alias(ty)).then(|| {
                self.types
                    .literal_targets(ty)
                    .into_iter()
                    .find(|member| number.fits(member) == Some(true))
            });
        let (ty, fits) = match &member {
            Some(Some(member)) => (member.as_ref(), true),
            Some(None) => (ty, false),
            None => match number.fits(ty) {
                Some(fits) => (ty, fits),
                None => return true,
            },
        };
        site.selected = true;
        let token_range = site.token.range();
        if fits {
            let ty = ValueType::from(ty);
            self.states.set(node, TypeState::Known(ty.clone()));
            self.states
                .set_site(StateSite::Literal(start), token_range, TypeState::Known(ty));
        } else {
            let diagnostic = if let Some(origin) = append {
                let mut error = Diagnostic::error(
                    "M2008",
                    format!("Element has type {default}, expected {ty}"),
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
                literal_error(self.source, site, ty)
            };
            self.checked.diagnostics.push(diagnostic);
            self.mark_failed(node);
            self.states
                .set_site(StateSite::Literal(start), token_range, TypeState::Failed);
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
                self.checked
                    .diagnostics
                    .push(literal_error(self.source, site, ty));
                self.states.set_site(
                    StateSite::Literal(start),
                    site.token.range(),
                    TypeState::Failed,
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
