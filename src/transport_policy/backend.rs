//! The seam between the policy and the transports.

use crate::transport_policy::link::Snapshot;
use crate::transport_policy::{Action, Policy};

/// What a transport did with an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The transport accepted a report, or carried out a control action.
    Done,
    /// The transport is busy; the same report can be offered again later.
    Busy,
    /// The action named a session that has ended, so the transport ignored it.
    Stale,
}

/// The hardware side of the policy.
///
/// The policy itself never calls this trait.
/// It reads a [`Snapshot`] and returns actions,
/// and [`drive`] moves those actions across this boundary.
/// Implementors are used through static dispatch, so there is no `dyn` and no allocation.
pub trait TransportBackend {
    fn snapshot(&mut self) -> Snapshot;

    fn submit(&mut self, action: Action) -> Outcome;
}

/// Runs one policy step against `backend`.
///
/// A report counts as delivered only when the backend returns [`Outcome::Done`].
pub fn drive<B: TransportBackend>(
    policy: &mut Policy,
    backend: &mut B,
) -> crate::transport_policy::Actions {
    let snapshot = backend.snapshot();
    let actions = policy.poll(&snapshot);
    for action in actions.iter() {
        let outcome = backend.submit(action);
        if matches!(action, Action::SendReport { .. }) && outcome == Outcome::Done {
            policy.accepted(action);
        }
    }
    actions
}
