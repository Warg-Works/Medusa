//! Simulate a missing checker result at publication in the test build only.

use crate::states::{Failure, States, TypeState};
use syntax::{Node, Token};

/// The binding name and broken state requested by a CLI test.
pub(super) struct Fault {
    name: String,
    state: TypeState,
}

impl Fault {
    pub(super) fn from_environment() -> Option<Self> {
        let fault = std::env::var("MEDUSA_TEST_FAULT").ok()?;
        let (kind, name) = fault.split_once(':')?;
        let state = match kind {
            "no-answer" => TypeState::Missing,
            "no-message" => TypeState::Failed(Failure::Unreported),
            _ => return None,
        };
        Some(Self {
            name: name.into(),
            state,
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

    pub(super) fn apply(&mut self, states: &mut States) {
        let Some(fault) = self.fault else {
            return;
        };
        for value in self.targets.drain(..) {
            states.set(value, fault.state.clone());
        }
    }
}
