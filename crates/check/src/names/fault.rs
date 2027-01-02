//! Simulate a missing checker result at publication in the test build only.

use crate::{
    inference::Inference,
    states::{Failure, States, TypeState},
};
use syntax::{Node, Token};

/// The binding name and broken state requested by a CLI test.
pub(super) struct Fault {
    name: String,
    kind: Kind,
}

/// The kind of missing result to simulate.
#[derive(Clone, Copy)]
enum Kind {
    NoAnswer,
    NoMessage,
    LeftOpen,
}

impl Fault {
    pub(super) fn from_environment() -> Option<Self> {
        let fault = std::env::var("MEDUSA_TEST_FAULT").ok()?;
        let (kind, name) = fault.split_once(':')?;
        let kind = match kind {
            "no-answer" => Kind::NoAnswer,
            "no-message" => Kind::NoMessage,
            "left-open" => Kind::LeftOpen,
            _ => return None,
        };
        Some(Self {
            name: name.into(),
            kind,
        })
    }
}

/// The initializers to damage after checking, so their readers add no errors of their own.
pub(super) struct InBody<'a, 'b> {
    fault: Option<&'b Fault>,
    targets: Vec<Node<'a>>,
}

impl<'a, 'b> InBody<'a, 'b> {
    pub(super) fn new(fault: Option<&'b Fault>) -> Self {
        Self {
            fault,
            targets: Vec::new(),
        }
    }

    pub(super) fn record(&mut self, name: Token<'_>, value: Node<'a>) {
        if self.fault.is_some_and(|fault| fault.name == name.text()) {
            self.targets.push(value);
        }
    }

    pub(super) fn apply(&mut self, states: &mut States, inference: &mut Inference<'a, '_>) {
        let Some(fault) = self.fault else {
            return;
        };
        for value in self.targets.drain(..) {
            let state = match fault.kind {
                Kind::NoAnswer => TypeState::Missing,
                Kind::NoMessage => TypeState::Failed(Failure::Unreported),
                Kind::LeftOpen => TypeState::Open(inference.operation()),
            };
            states.set(value, state);
        }
    }
}
