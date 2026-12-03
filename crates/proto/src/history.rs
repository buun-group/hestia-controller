//! A resource's metric history, for the charts on its page: every reading it has, over the last hour, day or week.

use hestia_core::ResourceId;
use serde::{Deserialize, Serialize};

/// The longest history the daemon keeps and answers, in hours (seven days).
pub const HISTORY_MAX_HOURS: u64 = 168;

/// The body of [`crate::routes::HISTORY`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRequest {
    /// The resource whose readings to answer.
    pub resource: ResourceId,
    /// How far back, in hours, up to [`HISTORY_MAX_HOURS`].
    pub hours: u64,
}

/// One reading's samples over time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// The reading's key, as its [`hestia_core::Metric`] has it.
    pub key: String,
    /// `(Unix milliseconds, value)`, oldest first, evenly thinned to a chart's worth.
    pub samples: Vec<(u64, f64)>,
}

/// The answer to [`crate::routes::HISTORY`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HistoryResponse {
    /// One series for each reading the resource has now.
    pub series: Vec<Series>,
}
