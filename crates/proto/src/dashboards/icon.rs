//! The glyphs a dashboard widget may show beside its title.

use serde::{Deserialize, Serialize};

/// A glyph a widget shows beside its title, from a fixed set so a dashboard file can only name one the app has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetIcon {
    /// A server or machine.
    Server,
    /// A desktop.
    Desktop,
    /// A processor.
    Cpu,
    /// Memory.
    Memory,
    /// A disk.
    Disk,
    /// A graphics card.
    Gpu,
    /// A temperature.
    Temperature,
    /// A network.
    Network,
    /// A cluster.
    Cluster,
    /// A pod.
    Pod,
    /// A workload.
    Workload,
    /// A container.
    Container,
    /// A runner.
    Runner,
    /// A pool of runners.
    Pool,
    /// The cloud.
    Cloud,
    /// A warning.
    Warning,
    /// An alert bell.
    Bell,
    /// All well.
    Check,
    /// Time.
    Timer,
    /// Power or an action.
    Lightning,
    /// Safety.
    Shield,
    /// The internet.
    Globe,
}

impl WidgetIcon {
    /// Every glyph, in the order the editor offers them.
    pub const ALL: [Self; 22] = [
        Self::Server,
        Self::Desktop,
        Self::Cpu,
        Self::Memory,
        Self::Disk,
        Self::Gpu,
        Self::Temperature,
        Self::Network,
        Self::Cluster,
        Self::Pod,
        Self::Workload,
        Self::Container,
        Self::Runner,
        Self::Pool,
        Self::Cloud,
        Self::Warning,
        Self::Bell,
        Self::Check,
        Self::Timer,
        Self::Lightning,
        Self::Shield,
        Self::Globe,
    ];
}
