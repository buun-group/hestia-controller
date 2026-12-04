//! The setup guides: step by step, for each kind of device the add form takes, what to do on the device before
//! Hestia can read it, with the commands to copy. Shown in the guide dialog from the add form.

/// A command to run, and where.
pub struct Code {
    /// Where to run it, such as `PowerShell (admin)`.
    pub shell: &'static str,
    /// The command, ready to paste.
    pub text: &'static str,
}

/// One step.
pub struct Step {
    /// What the step does, in a few words.
    pub title: &'static str,
    /// How, in plain words.
    pub body: &'static str,
    /// The command, when the step has one.
    pub code: Option<Code>,
}

/// One device's guide.
pub struct Guide {
    /// Its heading.
    pub title: &'static str,
    /// The steps, in order.
    pub steps: &'static [Step],
}

/// The guide dialog: open it from the add form.
pub const GUIDE_OPEN: &str = "Setup guide";
/// The guide dialog: the step counter.
#[must_use]
pub fn guide_step(at: usize, of: usize) -> String {
    format!("Step {at} of {of}")
}
/// The guide dialog: the buttons.
pub const GUIDE_BACK: &str = "Back";
pub const GUIDE_NEXT: &str = "Next";
pub const GUIDE_DONE: &str = "Done";
pub const GUIDE_COPY: &str = "Copy";

const WINDOWS: Guide = Guide {
    title: "Set up a Windows machine",
    steps: &[
        Step {
            title: "Turn on Windows' own SSH server",
            body: "Windows 11 ships OpenSSH Server but leaves it off. On the Windows machine, right-click Start, open Terminal (Admin), and run this. It installs the server, starts it, and starts it with Windows from now on. The installer opens port 22 for private networks.",
            code: Some(Code {
                shell: "PowerShell (admin), on the Windows machine",
                text: "Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0\nStart-Service sshd\nSet-Service sshd -StartupType Automatic",
            }),
        },
        Step {
            title: "Check it is listening",
            body: "Status should say Running, and the second command should show port 22 listening.",
            code: Some(Code { shell: "PowerShell, on the Windows machine", text: "Get-Service sshd\nGet-NetTCPConnection -LocalPort 22 -State Listen" }),
        },
        Step {
            title: "Let your network through the firewall",
            body: "Windows Firewall drops SSH on a network marked Public, so the test waits and then says no answer. This rule lets in port 22 from your own network only, whatever the network is marked.",
            code: Some(Code {
                shell: "PowerShell (admin), on the Windows machine",
                text: "New-NetFirewallRule -Name hestia-sshd -DisplayName 'OpenSSH Server (Hestia)' -Direction Inbound -Protocol TCP -LocalPort 22 -RemoteAddress LocalSubnet -Profile Any -Action Allow",
            }),
        },
        Step {
            title: "Find its address and your user name",
            body: "The address is the IPv4 line for the network Hestia is on, such as 192.168.1.215. The user is the part after the backslash.",
            code: Some(Code { shell: "PowerShell, on the Windows machine", text: "ipconfig | findstr IPv4\nwhoami" }),
        },
        Step {
            title: "Fill in the form and test",
            body: "Address: ssh:// and the address, such as ssh://192.168.1.215. User: your user name. Key or password: that user's Windows password. Press Test connection. Hestia shows the machine's host key: compare it with what this prints on the Windows machine, then press Trust and add.",
            code: Some(Code { shell: "PowerShell, on the Windows machine", text: "ssh-keygen -lf C:\\ProgramData\\ssh\\ssh_host_ed25519_key.pub" }),
        },
        Step {
            title: "A k3s inside its WSL shows by itself",
            body: "Hestia reads it with that WSL's own kubectl, under the distribution it runs in, runner pools and all. Nothing to add. If it does not show, check that kubectl works in that WSL without sudo.",
            code: Some(Code { shell: "WSL, on the Windows machine", text: "kubectl get nodes" }),
        },
    ],
};

const LINUX: Guide = Guide {
    title: "Set up a Linux machine",
    steps: &[
        Step {
            title: "Make a key pair in Hestia",
            body: "Under Connections, SSH logins, press Add SSH login and choose to make a new key. Hestia keeps the private half and shows only the public line. Copy it.",
            code: None,
        },
        Step {
            title: "Let the key in",
            body: "On the Linux machine, as the user Hestia will log in as, add the public line to authorized_keys. Paste your line in place of the example.",
            code: Some(Code {
                shell: "Terminal, on the Linux machine",
                text: "mkdir -p ~/.ssh && chmod 700 ~/.ssh\necho 'ssh-ed25519 AAAA... hestia' >> ~/.ssh/authorized_keys\nchmod 600 ~/.ssh/authorized_keys",
            }),
        },
        Step {
            title: "Let it read Docker",
            body: "For container readings and compute agents, the user must be in the docker group. Log out and in again after this.",
            code: Some(Code { shell: "Terminal, on the Linux machine", text: "sudo usermod -aG docker $USER" }),
        },
        Step {
            title: "Fill in the form and test",
            body: "Address: ssh:// and the machine's name or address, such as ssh://runner.lan. User: that user. Key: the private key, or the user's password. Test, then compare the host key with what this prints on the machine, and add.",
            code: Some(Code { shell: "Terminal, on the Linux machine", text: "ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub" }),
        },
    ],
};

const KUBERNETES: Guide = Guide {
    title: "Set up Kubernetes or k3s",
    steps: &[
        Step {
            title: "Make an account for Hestia",
            body: "This account can watch everything and change nothing: the view role, plus nodes, their readings and GitHub's runner pools. On k3s, write sudo k3s kubectl in place of kubectl.",
            code: Some(Code {
                shell: "Terminal, where kubectl reaches the cluster",
                text: "kubectl -n kube-system create serviceaccount hestia\nkubectl create clusterrolebinding hestia-view --clusterrole=view --serviceaccount=kube-system:hestia\nkubectl create clusterrole hestia-nodes --verb=get,list,watch --resource=nodes,nodes.metrics.k8s.io,pods.metrics.k8s.io,autoscalingrunnersets.actions.github.com,ephemeralrunners.actions.github.com\nkubectl create clusterrolebinding hestia-nodes --clusterrole=hestia-nodes --serviceaccount=kube-system:hestia",
            }),
        },
        Step {
            title: "Make its token",
            body: "This prints a token that lasts a year. Copy it into the form's token field.",
            code: Some(Code { shell: "Terminal, where kubectl reaches the cluster", text: "kubectl create token hestia -n kube-system --duration=8760h" }),
        },
        Step {
            title: "Fill in the form and test",
            body: "Address: the API server, such as https://k3s.lan:6443. For a k3s inside WSL on a Windows machine, write https://127.0.0.1:6443 and pick the Windows machine's login under Reach it through. Test, then compare the certificate with what this prints on the cluster's machine, and add.",
            code: Some(Code {
                shell: "Terminal, on the cluster's machine",
                text: "openssl s_client -connect 127.0.0.1:6443 </dev/null 2>/dev/null | openssl x509 -noout -fingerprint -sha256",
            }),
        },
    ],
};

const PROXMOX: Guide = Guide {
    title: "Set up Proxmox VE",
    steps: &[
        Step {
            title: "Make a user and a token for Hestia",
            body: "On the Proxmox host, this makes a user that can read everything, and a token for it. The last command prints the token's secret once: copy it.",
            code: Some(Code {
                shell: "Shell, on the Proxmox host (as root)",
                text: "pveum user add hestia@pve\npveum acl modify / --users hestia@pve --roles PVEAuditor\npveum user token add hestia@pve controller --privsep 0",
            }),
        },
        Step {
            title: "Optional: let it power VMs on and off",
            body: "Give the user PVEVMUser on each VM Hestia may start and stop, here VM 100.",
            code: Some(Code { shell: "Shell, on the Proxmox host (as root)", text: "pveum acl modify /vms/100 --users hestia@pve --roles PVEVMUser" }),
        },
        Step {
            title: "Fill in the form and test",
            body: "Address: https://pve.lan:8006. Token ID: hestia@pve!controller. Secret: what the token command printed. Test, compare the certificate with what this prints on the host, and add.",
            code: Some(Code { shell: "Shell, on the Proxmox host", text: "openssl x509 -in /etc/pve/local/pve-ssl.pem -noout -fingerprint -sha256" }),
        },
    ],
};

const REPORTER: Guide = Guide {
    title: "Set up hestia-reporter",
    steps: &[
        Step {
            title: "Turn on the daemon's reporter port",
            body: "On the computer the daemon runs on, add this to config.toml and restart the daemon. Open port 7421 in that computer's firewall for your network only.",
            code: Some(Code { shell: "config.toml, on the daemon's computer", text: "[reporters]\nbind = \"0.0.0.0:7421\"" }),
        },
        Step {
            title: "Make a key on the machine",
            body: "This line puts hestia-reporter on a Linux or macOS machine, checked against the release. On Windows the connection's row gives the PowerShell line. Then hestia-reporter key prints a key: copy it into the form's key field. The address field is only a name, such as reporter://win-lab.",
            code: Some(Code {
                shell: "Terminal, on the machine",
                text: "curl -fsSL https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.sh | sh\nhestia-reporter key",
            }),
        },
        Step {
            title: "Add it, then start the reporter",
            body: "Press Test connection, then Trust and add. The connection's row then shows one line for Linux and macOS and one for Windows, with the port and fingerprint filled in. Put this computer's address and the key in place, and run it on the machine.",
            code: None,
        },
    ],
};

const UNIFI: Guide = Guide {
    title: "Set up UniFi",
    steps: &[
        Step {
            title: "Make an API key",
            body: "In the UniFi Network app, open Settings, Control Plane, Integrations and create an API key. It acts as the admin who made it, so make it as a dedicated admin limited to the Network app.",
            code: None,
        },
        Step {
            title: "Fill in the form and test",
            body: "Address: the gateway, such as https://192.168.1.1. Site: leave empty for the first one. Key: the API key. Test, compare the certificate, and add.",
            code: Some(Code {
                shell: "Terminal, on any computer on the network",
                text: "openssl s_client -connect 192.168.1.1:443 </dev/null 2>/dev/null | openssl x509 -noout -fingerprint -sha256",
            }),
        },
    ],
};

/// The guide for adapter `adapter`, when there is one.
#[must_use]
pub fn guide(adapter: &str) -> Option<&'static Guide> {
    match adapter {
        "windows" => Some(&WINDOWS),
        "host" => Some(&LINUX),
        "kubernetes" => Some(&KUBERNETES),
        "proxmox" => Some(&PROXMOX),
        "reporter" => Some(&REPORTER),
        "unifi" => Some(&UNIFI),
        _ => None,
    }
}
