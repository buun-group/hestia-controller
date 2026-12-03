//! Metrics: one number about one resource at one moment. The daemon keeps their history; the UI draws them by unit.

use serde::{Deserialize, Serialize};

use crate::ResourceId;

/// A metric's name within its resource, such as `cpu` or `rx_bytes_per_second`. Stable across polls, so history
/// lines up.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MetricKey(pub String);

/// What a metric's value counts. The UI formats by unit, so an adapter never formats a number itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// 0 to 100.
    Percent,
    /// A size in bytes.
    Bytes,
    /// A rate in bytes a second.
    BytesPerSecond,
    /// A temperature in degrees Celsius.
    Celsius,
    /// A plain count.
    Count,
    /// A duration in seconds.
    Seconds,
}

/// One reading.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    /// The resource it is about.
    pub resource: ResourceId,
    /// Its name within the resource.
    pub key: MetricKey,
    /// The words to show for it, such as `CPU`.
    pub label: String,
    /// The value, in `unit`.
    pub value: f64,
    /// What the value counts.
    pub unit: Unit,
    /// The most the value can be, when there is one (a volume's size, a host's memory), for gauges.
    pub max: Option<f64>,
}
