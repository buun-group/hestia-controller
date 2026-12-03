//! The errors a provider returns. Each says what went wrong and, where it can, what to fix.

use thiserror::Error;

use crate::{ActionId, ResourceId};

/// Shorthand for a result whose error is a [`ProviderError`].
pub type Result<T> = std::result::Result<T, ProviderError>;

/// What can go wrong talking to a device.
#[derive(Debug, Error)]
pub enum ProviderError {
    /// The device did not answer.
    #[error("{provider} did not answer: {reason}. Check its address in Connections or config.toml, and that the daemon can reach it.")]
    Unreachable {
        /// The provider id.
        provider: String,
        /// The underlying reason.
        reason: String,
    },
    /// The device refused the credentials.
    #[error("{provider} refused the credentials. Check its key in Connections or config.toml, and the account's permissions.")]
    Unauthorized {
        /// The provider id.
        provider: String,
    },
    /// No such resource.
    #[error("no resource {0}")]
    UnknownResource(ResourceId),
    /// The resource does not offer that action.
    #[error("{resource} has no action {action:?}")]
    UnknownAction {
        /// The resource asked.
        resource: ResourceId,
        /// The action asked for.
        action: ActionId,
    },
    /// The adapter cannot do what was asked.
    #[error("{provider} cannot do {what}. Use a connection whose adapter can, such as Kubernetes.")]
    Unsupported {
        /// The provider id.
        provider: String,
        /// What was asked.
        what: String,
    },
    /// The request itself is wrong, such as a manifest object without a name.
    #[error("{0}")]
    Invalid(String),
    /// The device answered with something the adapter could not read.
    #[error("{provider} sent an answer Hestia could not read: {reason}")]
    Protocol {
        /// The provider id.
        provider: String,
        /// What was wrong with it.
        reason: String,
    },
}
