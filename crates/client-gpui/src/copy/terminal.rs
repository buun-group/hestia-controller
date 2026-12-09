//! The words for SSH logins and the terminal. Part of `copy.rs`, split out to keep each file short.

/// The sidebar group of open terminals.
pub const TERMINALS: &str = "Terminals";
/// The button that opens a terminal on a machine.
pub const OPEN_TERMINAL: &str = "Open terminal";
/// The terminal's button, and its card's title, for installing the reporter on the machine.
pub const INSTALL_MONITORING: &str = "Install monitoring";
/// While the daemon installs.
pub const INSTALLING: &str = "Installing. The download and first report can take a minute.";
/// The card, when terminals are locked.
pub const INSTALL_NEEDS_CODE: &str = "Terminals are locked. Enter your reveal code to install.";
/// What the card says before the install, for machine `machine`.
#[must_use]
pub fn install_monitoring_body(machine: &str) -> String {
    format!(
        "Installs hestia-reporter on {machine} over this login. It downloads the newest release from GitHub, checks it against the release's checksums, and starts it with the user's session. A reporter connection is added with a new key that stays on the daemon. On Windows the login needs to be an administrator."
    )
}
/// After the install, with the new connection's name and the install's last line.
#[must_use]
pub fn monitoring_installed(connection: &str, last: &str) -> String {
    if last.is_empty() {
        format!("Monitoring is on. Its readings show as {connection} within a minute.")
    } else {
        format!("Monitoring is on. Its readings show as {connection} within a minute. The install said: {last}")
    }
}

/// The tooltip on a button that opens a Windows machine's terminal straight into WSL.
pub const OPEN_IN_WSL_HINT: &str = "Opens the distribution's own shell over the machine's SSH login, in place of PowerShell";

/// The button that opens a terminal straight into WSL distribution `distro`.
#[must_use]
pub fn open_in_wsl(distro: &str) -> String {
    format!("Open {distro}")
}

/// A terminal's name when it runs in WSL distribution `distro` on `machine`.
#[must_use]
pub fn wsl_terminal_name(distro: &str, machine: &str) -> String {
    format!("{distro} on {machine}")
}
/// The button that starts saving an SSH login for a machine.
pub const SET_UP_SSH: &str = "Set up SSH";
/// Fills the window with the terminal, or gives the window back.
pub const FULL_SCREEN: &str = "Full screen";
/// Leaves full screen.
pub const EXIT_FULL_SCREEN: &str = "Exit full screen";
/// Closes a terminal.
pub const CLOSE_TERMINAL: &str = "Close terminal";
/// While the daemon logs in.
pub const TERMINAL_OPENING: &str = "Logging in";
/// The stream ended without the daemon saying why.
pub const TERMINAL_LOST: &str = "the connection to controllerd dropped";
/// A terminal needs the daemon over plain HTTP, which today means this machine or a tunnel.
pub const TERMINAL_NEEDS_HTTP: &str =
    "the terminal reaches controllerd over plain HTTP: run it on this machine, or tunnel its port over SSH (docs/security.md).";
/// Shown across a terminal that has ended.
pub const TERMINAL_ENDED: &str = "Session ended";
/// Opens the same login again.
pub const RECONNECT: &str = "Reconnect";
/// Moves a terminal to the panel at the foot of the window.
pub const DOCK_TERMINAL: &str = "Move to the bottom panel";
/// Opens the panel's terminal as a page again.
pub const UNDOCK_TERMINAL: &str = "Open as a page";
/// Folds the panel to its bar.
pub const COLLAPSE_PANEL: &str = "Fold down";
/// Opens a folded panel.
pub const EXPAND_PANEL: &str = "Open the panel";
/// The panel's top edge, which drags.
pub const DRAG_PANEL: &str = "Drag to resize";
/// The quick command menu's button.
pub const QUICK_COMMANDS: &str = "Quick commands";
/// With no quick commands saved.
pub const QUICK_EMPTY: &str = "No quick commands yet. Save a line you type often, and it goes in with one click.";
/// Starts a new quick command.
pub const QUICK_NEW: &str = "New command";
/// The new quick command's name field.
pub const QUICK_NAME: &str = "Name, such as Pods";
/// The new quick command's line field.
pub const QUICK_COMMAND: &str = "Command, such as kubectl get pods -A";
/// Under the quick command form.
pub const QUICK_HINT: &str = "It goes in without Enter, so you read it first. Never put a password or key in one: it is kept as typed.";
/// Keeps the new quick command.
pub const QUICK_SAVE: &str = "Save command";
/// Forgets a quick command.
pub const QUICK_FORGET: &str = "Remove";
/// A locked terminal's heading.
pub const TERMINAL_LOCKED: &str = "Terminal locked";
/// A locked terminal's button.
pub const UNLOCK: &str = "Unlock";
/// Under a locked terminal's field.
pub const UNLOCK_HINT: &str = "Your reveal code opens it. The code is sent once and never kept here; every try is audited.";
/// The terminal lock in Settings.
pub const TERMINAL_LOCK: &str = "Terminal lock";
/// Under its heading.
pub const TERMINAL_LOCK_LEAD: &str = "Ask for your reveal code before any terminal opens, so nobody at this window can open a shell on your machines.";
/// Its state.
pub const TERMINAL_LOCK_ON: &str = "On: terminals ask for the code";
pub const TERMINAL_LOCK_OFF: &str = "Off: terminals open in one click";
/// Its buttons, which need the code.
pub const LOCK_TERMINALS: &str = "Lock terminals";
pub const UNLOCK_TERMINALS: &str = "Turn off the lock";
/// The hint under a terminal's header, for copy and paste.
pub const TERMINAL_KEYS: &str = "Ctrl+Shift+C copies the selection, Ctrl+Shift+V pastes";

/// The SSH logins card on the connections page.
pub const SSH_LOGINS: &str = "SSH logins";
/// Under the SSH logins heading.
pub const SSH_LEAD: &str = "Save a login once, then open a terminal on the machine in one click. The daemon keeps the key; this window never does.";
/// With no logins saved.
pub const SSH_EMPTY: &str = "No SSH logins yet. Open a VM and press Set up SSH, or add one here.";
/// Starts a login for a machine that is not in the inventory.
pub const ADD_SSH: &str = "Add SSH login";
/// The form's heading.
pub const SSH_FORM_TITLE: &str = "SSH login";
/// The machine's address field.
pub const FIELD_HOST: &str = "Address";
/// Example address.
pub const HOST_PLACEHOLDER: &str = "10.0.30.5 or docker-01.lan";
/// The port field.
pub const FIELD_PORT: &str = "Port";
/// The user field.
pub const FIELD_USER: &str = "User";
/// How it logs in.
pub const FIELD_LOGIN: &str = "Log in with";
/// Login choice: a key the daemon makes.
pub const LOGIN_MADE: &str = "New key";
/// A saved login that uses a key.
pub const LOGIN_KEY: &str = "Key";
/// Login choice: a key file on this computer.
pub const LOGIN_FILE: &str = "Key file";
/// Login choice: a password.
pub const LOGIN_PASSWORD: &str = "Password";
/// Makes the key pair.
pub const MAKE_KEY: &str = "Make a key";
/// Explains where the made key's public line goes.
pub const MADE_KEY_HINT: &str = "Add this line to ~/.ssh/authorized_keys for the user on the machine, then test. The private half stays on the daemon.";
/// Testing a made-key login before the key exists.
pub const MAKE_KEY_FIRST: &str = "make the key first, then add its public line to the machine.";
/// Opens the list of common ports.
pub const PORT_PICK: &str = "Common ports";
/// Port 22.
pub const PORT_SSH: &str = "SSH";
/// Port 2222, a common second SSH port.
pub const PORT_SSH_ALT: &str = "SSH, other port";
/// Port 3389.
pub const PORT_RDP: &str = "Remote Desktop (RDP)";
/// Port 5900.
pub const PORT_VNC: &str = "VNC";
/// Port 23.
pub const PORT_TELNET: &str = "Telnet";
/// Port 5985.
pub const PORT_WINRM: &str = "WinRM (Windows)";

/// Under the port when it is a common port that is not SSH.
#[must_use]
pub fn port_not_ssh(name: &str, port: u16) -> String {
    format!(
        "{port} is usually {name}. Hestia's terminal speaks SSH only, so it cannot log in there. For Windows, turn on OpenSSH Server (Settings, Optional features) and use port 22."
    )
}

/// The port is not a number.
pub const PORT_INVALID: &str = "the port must be a number from 1 to 65535.";
/// Copies the public line.
pub const COPY_PUBLIC_KEY: &str = "Copy public key";
/// The key file field.
pub const FIELD_KEY_FILE: &str = "Private key file";
/// Example key file.
pub const KEY_FILE_PLACEHOLDER: &str = "~/.ssh/id_ed25519";
/// Explains what happens to a key file.
pub const KEY_FILE_HINT: &str = "Read once and sent to the daemon, which keeps it. Unencrypted OpenSSH keys only.";
/// The key file could not be read.
pub const KEY_FILE_UNREADABLE: &str = "that key file could not be read";
/// The password field.
pub const FIELD_PASSWORD: &str = "Password";
/// Placeholder for the password.
pub const PASSWORD_PLACEHOLDER: &str = "The user's password";
/// Tests the login.
pub const TEST_LOGIN: &str = "Test login";
/// What a good test shows, before the host key.
pub const LOGIN_WORKED: &str = "Logged in. Compare the host key with the machine's own (ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub):";
/// Trusts the host key and saves the login.
pub const TRUST_SAVE: &str = "Trust and save";
/// While saving.
pub const SAVING: &str = "Saving";
/// A saved login's row: forget it.
pub const FORGET: &str = "Forget";
/// A saved login's row: press again.
pub const FORGET_CONFIRM: &str = "Press again to forget";

/// The connection form: the SSH login to reach the device through.
pub const THROUGH_FIELD: &str = "Reach it through";
/// The choice to connect straight to the address.
pub const THROUGH_DIRECT: &str = "Directly";
/// What going through a login means.
pub const THROUGH_HINT: &str = "Pick an SSH login when only that machine can see the device, such as a k3s inside WSL on a Windows machine. Write the address as that machine sees it, such as https://127.0.0.1:6443.";
/// A connection's row: the login it goes through.
#[must_use]
pub fn through_login(login: &str) -> String {
    format!("through {login}")
}

/// A Windows machine's row: open Remote Desktop to it.
pub const REMOTE_DESKTOP: &str = "Remote Desktop";
/// When the connection's address names no machine.
pub const RDP_NO_HOST: &str = "This connection's address names no machine to open Remote Desktop to.";
/// When no RDP client would start.
#[must_use]
pub fn rdp_failed(error: &str) -> String {
    format!("Could not open Remote Desktop: {error}. On Linux, install Remmina or FreeRDP; on a Mac, Windows App from the App Store.")
}

/// A reporter connection's row, when the daemon has no reporter port and no gateway for reporters.
pub const REPORTER_OFF: &str = "The daemon is not listening for reporters. Add [reporters] bind = \"0.0.0.0:7421\" to config.toml and restart it.";
/// A reporter connection's row, when reporters come through the gateway.
pub const REPORTER_THROUGH_GATEWAY: &str = "Reports through the gateway. To install or update it on a machine, use Add a machine.";
/// A reporter connection's row: what to run on the machine.
pub const REPORTER_INSTALL: &str =
    "Run one line on the machine, with this computer's address and the key you pasted in place. It downloads the reporter, checks it and starts it.";
/// Where the Linux and macOS line runs.
pub const REPORTER_UNIX_SHELL: &str = "Terminal, on a Linux or macOS machine";
/// Where the Windows line runs.
pub const REPORTER_WINDOWS_SHELL: &str = "Admin PowerShell, on a Windows machine";
/// The one line that installs and starts a reporter on Linux or macOS, with this computer's address left to fill in.
#[must_use]
pub fn reporter_unix(port: u16, fingerprint: &str, id: &str) -> String {
    format!(
        "curl -fsSL {}/main/install/reporter.sh | sh -s -- --daemon https://THIS-COMPUTER:{port} --fingerprint {fingerprint} --id {id} --key YOUR-KEY",
        hestia_proto::RAW_FILES
    )
}
/// The one line that installs and starts a reporter on Windows, with this computer's address left to fill in.
#[must_use]
pub fn reporter_windows(port: u16, fingerprint: &str, id: &str) -> String {
    format!(
        "$env:HESTIA_DAEMON='https://THIS-COMPUTER:{port}'; $env:HESTIA_FINGERPRINT='{fingerprint}'; $env:HESTIA_ID='{id}'; $env:HESTIA_REPORTER_KEY='YOUR-KEY'; irm {}/main/install/reporter.ps1 | iex",
        hestia_proto::RAW_FILES
    )
}

/// A login's default name, after the machine it opens.
#[must_use]
pub fn login_name(user: &str, host: &str) -> String {
    format!("{user}@{host}")
}
