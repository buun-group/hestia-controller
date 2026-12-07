//! The icons the UI names, and where each one's file is. Part of `assets.rs`.

/// Every icon the UI draws. The UI names an icon here, never a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// An open group.
    CaretDown,
    /// Done, healthy.
    CheckCircle,
    /// Recent activity.
    History,
    /// Restore the window.
    Restore,
    /// A template.
    Template,
    /// A VM.
    Vm,
    /// A volume.
    Volume,
    /// A host.
    Host,
    /// A client device.
    Device,
    /// A share.
    Share,
    /// Settings.
    Settings,
    /// Dashboards.
    Dashboard,
    /// Earlier, as a move.
    CaretLeft,
    /// Later, as a move.
    CaretRight,
    /// A dashboard's number widget.
    Stat,
    /// A dashboard's gauge widget.
    Gauge,
    /// A dashboard's chart widget.
    LineChart,
    /// A dashboard's table widget.
    Table,
    /// A dashboard's health widget.
    HealthGrid,
    /// A dashboard's text widget.
    Words,
    /// A gateway.
    Gateway,
    /// A disk.
    Disk,
    /// A NAS.
    Nas,
    /// The overview.
    Home,
    /// Minimise.
    Minimise,
    /// Dark theme.
    Moon,
    /// A switch.
    Switch,
    /// A container.
    Container,
    /// A port.
    Port,
    /// A network.
    Network,
    /// The sidebar.
    Sidebar,
    /// Maximise.
    Maximise,
    /// Light theme.
    Sun,
    /// Something needs a look.
    Warning,
    /// An access point.
    AccessPoint,
    /// Close.
    Close,
    /// Follow the system's theme.
    Desktop,
    /// Refresh now.
    Refresh,
    /// Help: the project's page.
    Help,
    /// A newer release is out.
    Update,
    /// An AI agent.
    Agent,
    /// An approval.
    Approval,
    /// Copy to the clipboard.
    Copy,
    /// Done, copied.
    Check,
    /// A connection to a device.
    Connection,
    /// Add something.
    Add,
    /// A Kubernetes cluster, and the Services family.
    Cluster,
    /// A Kubernetes workload.
    Workload,
    /// A pod.
    Pod,
    /// A Kubernetes namespace.
    Namespace,
    /// A group of runners.
    Pool,
    /// A CI runner.
    Runner,
    /// Import a file.
    Import,
    /// A terminal on a machine.
    Terminal,
    /// Fill the screen.
    FullScreen,
    /// Leave full screen.
    ExitFullScreen,
    /// The cloud, for a chosen icon.
    Cloud,
    /// A processor, for a chosen icon.
    Cpu,
    /// Code, for a chosen icon.
    Code,
    /// Show a secret.
    Reveal,
    /// Hide a secret.
    Conceal,
    /// Search, for the command palette.
    Search,
    /// Alerts.
    Bell,
    /// An action to run.
    Action,
    /// Enter, to run the chosen palette row.
    Enter,
    /// Slack, for a notification channel (Simple Icons has no Slack logo).
    Slack,
    /// A webhook, for a notification channel.
    Webhook,
    /// A graphics card, for GPU readings.
    Gpu,
    /// A thermometer, for temperature readings.
    Temperature,
    /// A timer, for how long a job has run.
    Timer,
    /// A memory stick, for memory readings.
    Memory,
    /// A pin, to keep the sidebar open.
    Pin,
    /// Arrows meeting, to fold every group shut.
    FoldAll,
    /// Arrows parting, to unfold every group.
    UnfoldAll,
    /// A git branch.
    Branch,
    /// A Windows machine: Phosphor's glyph, since Simple Icons has no Windows logo.
    Windows,
    /// A machine that reports in by itself (hestia-reporter).
    Broadcast,
    /// A key, for secret variables.
    Key,
    /// Start something running.
    Start,
    /// Stop something running.
    Stop,
    /// A closed group, or raise a panel.
    CaretUp,
    /// Locked behind a code.
    Lock,
    /// Send to a panel at the bottom.
    Dock,
}

impl Icon {
    /// Its asset path.
    #[must_use]
    pub fn path(self) -> &'static str {
        match self {
            Self::CaretDown => "icons/caret-down.svg",
            Self::CheckCircle => "icons/check-circle.svg",
            Self::History => "icons/clock-counter-clockwise.svg",
            Self::Restore => "icons/copy.svg",
            Self::Template => "icons/cube-transparent.svg",
            Self::Vm => "icons/cube.svg",
            Self::Volume => "icons/database.svg",
            Self::Host => "icons/desktop-tower.svg",
            Self::Device => "icons/device-mobile.svg",
            Self::Share => "icons/folder-simple.svg",
            Self::Settings => "icons/gear-six.svg",
            Self::Dashboard => "icons/squares-four.svg",
            Self::CaretLeft => "icons/caret-left.svg",
            Self::CaretRight => "icons/caret-right.svg",
            Self::Stat => "icons/hash.svg",
            Self::Gauge => "icons/gauge.svg",
            Self::LineChart => "icons/chart-line.svg",
            Self::Table => "icons/table.svg",
            Self::HealthGrid => "icons/circles-four.svg",
            Self::Words => "icons/text-t.svg",
            Self::Gateway => "icons/globe-simple.svg",
            Self::Disk => "icons/hard-drive.svg",
            Self::Nas => "icons/hard-drives.svg",
            Self::Home => "icons/house.svg",
            Self::Minimise => "icons/minus.svg",
            Self::Moon => "icons/moon.svg",
            Self::Switch => "icons/network.svg",
            Self::Container => "icons/package.svg",
            Self::Port => "icons/plug.svg",
            Self::Network => "icons/share-network.svg",
            Self::Sidebar => "icons/sidebar-simple.svg",
            Self::Maximise => "icons/square.svg",
            Self::Sun => "icons/sun.svg",
            Self::Warning => "icons/warning.svg",
            Self::AccessPoint => "icons/wifi-high.svg",
            Self::Close => "icons/x.svg",
            Self::Desktop => "icons/desktop.svg",
            Self::Refresh => "icons/arrow-clockwise.svg",
            Self::Help => "icons/question.svg",
            Self::Update => "icons/download-simple.svg",
            Self::Agent => "icons/robot.svg",
            Self::Approval => "icons/shield-check.svg",
            Self::Copy => "icons/copy-simple.svg",
            Self::Check => "icons/check.svg",
            Self::Connection => "icons/plugs-connected.svg",
            Self::Add => "icons/plus.svg",
            Self::Cluster => "icons/hexagon.svg",
            Self::Workload => "icons/stack.svg",
            Self::Pod => "icons/cube-focus.svg",
            Self::Namespace => "icons/folders.svg",
            Self::Pool => "icons/users-three.svg",
            Self::Runner => "icons/person-simple-run.svg",
            Self::Import => "icons/upload-simple.svg",
            Self::Terminal => "icons/terminal-window.svg",
            Self::FullScreen => "icons/arrows-out.svg",
            Self::ExitFullScreen => "icons/arrows-in.svg",
            Self::Cloud => "icons/cloud.svg",
            Self::Cpu => "icons/cpu.svg",
            Self::Code => "icons/code.svg",
            Self::Reveal => "icons/eye.svg",
            Self::Conceal => "icons/eye-slash.svg",
            Self::Search => "icons/magnifying-glass.svg",
            Self::Bell => "icons/bell-simple.svg",
            Self::Action => "icons/lightning.svg",
            Self::Enter => "icons/arrow-elbow-down-left.svg",
            Self::Slack => "icons/slack-logo.svg",
            Self::Webhook => "icons/webhooks-logo.svg",
            Self::Gpu => "icons/graphics-card.svg",
            Self::Temperature => "icons/thermometer-simple.svg",
            Self::Timer => "icons/timer.svg",
            Self::Memory => "icons/memory.svg",
            Self::Pin => "icons/push-pin.svg",
            Self::FoldAll => "icons/arrows-in-line-vertical.svg",
            Self::UnfoldAll => "icons/arrows-out-line-vertical.svg",
            Self::Branch => "icons/git-branch.svg",
            Self::Windows => "icons/windows-logo.svg",
            Self::Broadcast => "icons/broadcast.svg",
            Self::Key => "icons/key.svg",
            Self::Start => "icons/play.svg",
            Self::Stop => "icons/stop.svg",
            Self::CaretUp => "icons/caret-up.svg",
            Self::Lock => "icons/lock-simple.svg",
            Self::Dock => "icons/square-half-bottom.svg",
        }
    }
}
