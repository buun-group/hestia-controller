//! Remote access through the Hestia Gateway: the Settings section on the daemon's machine, and the connect form on
//! another computer.

/// The settings section's name.
pub const SECTION_REMOTE: &str = "Remote access";
/// The section's lead.
pub const REMOTE_LEAD: &str = "Your own Hestia Gateway on Cloudflare lets machines on other networks send their readings here, and lets you drive this Hestia from another computer. Nothing on this network opens a port. To monitor a machine, open its terminal under Connections, SSH logins, and choose Install monitoring: nothing else to install.";
/// The gateway link's state, when it is up.
pub const GATEWAY_CONNECTED: &str = "Connected";
/// The gateway link's state, when it is down.
pub const GATEWAY_DISCONNECTED: &str = "Not connected";
/// The gateway link's state, when none is set up.
pub const GATEWAY_OFF: &str = "Off";
/// The heading over the gateway's state.
pub const GATEWAY: &str = "Gateway";
/// What to do when no gateway is set up.
pub const GATEWAY_SETUP_HINT: &str =
    "In infra/gateway, run pnpm run setup. It deploys the gateway to your Cloudflare account and prints the three values below. docs/gateway.md has the steps.";
/// The set up form's daemon token field.
pub const GATEWAY_DAEMON_TOKEN: &str = "Daemon token";
/// The daemon token field's hint.
pub const GATEWAY_DAEMON_TOKEN_PLACEHOLDER: &str = "The gateway's DAEMON_TOKEN";
/// The set up form's client token hint: it is optional.
pub const GATEWAY_CLIENT_TOKEN_OPTIONAL: &str = "Client token, for monitoring installs (optional)";
/// The button that sets the gateway up.
pub const GATEWAY_CONNECT: &str = "Connect";
/// While the daemon checks the gateway.
pub const GATEWAY_CHECKING: &str = "Checking";
/// The set up form left without an address or daemon token.
pub const FILL_ADDRESS_AND_TOKEN: &str = "Enter the gateway address and its daemon token.";
/// The button that turns a gateway set up in the app off.
pub const GATEWAY_TURN_OFF: &str = "Turn off";
/// Under a gateway `config.toml` sets.
pub const GATEWAY_FROM_CONFIG: &str = "Set in config.toml. Change it there and restart the daemon.";
/// Under a gateway with no client token.
pub const GATEWAY_NO_REPORTERS: &str = "No client token, so monitoring installs report to this machine's port instead of the gateway.";
/// The heading over pairing.
pub const PAIR_DEVICE: &str = "Drive Hestia from another computer (optional)";
/// Pairing's lead.
pub const PAIR_DEVICE_LEAD: &str = "Only to sit at a different computer and use this Hestia from there. Not for monitoring. That computer needs the Hestia app and this one-time code, made with your reveal code. It works once, for 10 minutes.";
/// The button that makes a pairing code.
pub const MAKE_PAIR_CODE: &str = "Make a code";
/// The heading over a code just made.
pub const PAIR_CODE_READY: &str = "Type this code on the other computer";
/// The steps beside a code just made.
pub const PAIR_CODE_STEPS: &str =
    "On the other computer, open Hestia, choose Connect through a gateway, and enter the gateway address, the client token and this code.";
/// The heading over the paired computers.
pub const PAIRED_DEVICES: &str = "Paired computers";
/// No computer is paired yet.
pub const NO_PAIRED_DEVICES: &str = "None yet.";
/// The button that unpairs a computer.
pub const UNPAIR: &str = "Unpair";
/// The connect form's heading, on the offline card.
pub const CONNECT_GATEWAY: &str = "Connect through a gateway";
/// The connect form's lead.
pub const CONNECT_GATEWAY_LEAD: &str = "Is Hestia's daemon on another machine? Pair this computer with it through your Hestia Gateway.";
/// The gateway address field.
pub const GATEWAY_URL: &str = "Gateway address";
/// The gateway address field's example.
pub const GATEWAY_URL_PLACEHOLDER: &str = "wss://hestia-gateway.you.workers.dev";
/// The client token field.
pub const GATEWAY_TOKEN: &str = "Client token";
/// The client token field's hint.
pub const GATEWAY_TOKEN_PLACEHOLDER: &str = "The gateway's CLIENT_TOKEN";
/// The pairing code field.
pub const PAIR_CODE: &str = "Pairing code";
/// The pairing code field's example.
pub const PAIR_CODE_PLACEHOLDER: &str = "K7QF-3MZD-9WXR";
/// The button that pairs.
pub const PAIR: &str = "Pair";
/// While pairing.
pub const PAIRING: &str = "Pairing";
/// A field left empty.
pub const FILL_ALL_THREE: &str = "Fill in all three.";
/// The banner while this window works through a gateway.
pub const THROUGH_GATEWAY: &str = "This window reaches its daemon through";
/// The button that stops using the gateway on this computer.
pub const FORGET_GATEWAY: &str = "Forget this gateway";
/// The gateway is reached but the daemon is not connected to it.
pub const GATEWAY_DAEMON_AWAY: &str =
    "The gateway answers, but the daemon is not connected to it. Is the daemon running, with the gateway set up in Settings, Remote access?";
/// Reaching the gateway.
pub const GATEWAY_CONNECTING: &str = "Reaching the gateway.";
/// No user folder to keep the pairing in.
pub const NO_SETTINGS_FOLDER: &str = "cannot find this user's settings folder: set APPDATA on Windows, HOME elsewhere.";
/// The name this computer pairs as, when it has none.
pub const THIS_COMPUTER: &str = "A computer";
/// The Add a machine card's title, on Connections.
pub const ADD_MACHINE: &str = "Add a machine";
/// What Add a machine does.
pub const ADD_MACHINE_LEAD: &str = "Monitor a computer anywhere: paste one line on it. It installs the Hestia reporter as a service that starts with the machine and reports through your gateway. Nothing else to set up.";
/// The button that makes the install lines.
pub const MAKE_INSTALL_LINE: &str = "Make install line";
/// The same button once a line is showing.
pub const NEW_INSTALL_LINE: &str = "New line";
/// While the daemon makes the code.
pub const MAKING_LINE: &str = "Making";
/// Over the Linux and macOS line.
pub const LINE_UNIX: &str = "Linux or macOS: paste in a terminal";
/// Over the Windows line.
pub const LINE_WINDOWS: &str = "Windows: paste in PowerShell, run as administrator";
/// Under the lines.
pub const LINE_NOTE: &str =
    "Works once, for 30 minutes; make a new line for each machine. The machine shows up in Connections a minute after the line finishes.";
