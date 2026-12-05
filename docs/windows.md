# Windows machines and k3s in WSL

Hestia watches a Windows machine over the OpenSSH server Windows ships with. Nothing else is installed on it. The same SSH login then carries a Kubernetes connection to a k3s running inside WSL on that machine, which nothing else on the network can see.

## Contents

- [Set up the Windows machine](#set-up-the-windows-machine)
- [Add the Windows machine](#add-the-windows-machine)
- [Watch a k3s inside WSL](#watch-a-k3s-inside-wsl)
- [What it reads](#what-it-reads)
- [Lend it to compute agents](#lend-it-to-compute-agents)
- [Remote Desktop](#remote-desktop)
- [Or let it report](#or-let-it-report)
- [When it goes wrong](#when-it-goes-wrong)

## Set up the Windows machine

In an admin PowerShell on the Windows machine:

```powershell
Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0
Start-Service sshd
Set-Service sshd -StartupType Automatic
```

The installer opens port 22 in Windows Firewall for private networks. Check the rule with `Get-NetFirewallRule -Name *OpenSSH*`.

A login with a key works best. In Hestia, open Connections, SSH, and make a key pair. Put its public line on the Windows machine:

| The Windows user is | Put the public line in |
|---|---|
| A standard user | `C:\Users\<user>\.ssh\authorized_keys` |
| An administrator | `C:\ProgramData\ssh\administrators_authorized_keys`, then `icacls C:\ProgramData\ssh\administrators_authorized_keys /inheritance:r /grant "Administrators:F" /grant "SYSTEM:F"` |

A password login also works. The daemon keeps it sealed, like every key.

Then save the SSH login in Connections, SSH, with the machine's address, port 22 and the user. Compare the host key it shows with `ssh-keygen -lf C:\ProgramData\ssh\ssh_host_ed25519_key.pub` on the Windows machine before you trust it.

## Add the Windows machine

In Connections, pick **Windows machine**. Write the address as `ssh://192.168.1.215`, the user, and the same key or password. Test it, compare the host key, then add it.

The default shell can stay `cmd.exe`: Hestia runs `powershell -NoProfile -NonInteractive -Command -` and sends its script on standard input, so nothing is left on the machine.

## Watch a k3s inside WSL

WSL 2 forwards a port opened inside a distribution to the Windows machine's `127.0.0.1`. So the k3s API, on port 6443 inside WSL, answers at `https://127.0.0.1:6443` on the Windows machine itself. Hestia reaches it with a tunnel through the SSH login. The k3s port never opens to the network.

1. Inside WSL, make a watch-only token, as in [security.md](security.md): the `view` role plus nodes.
2. In Connections, pick **Kubernetes**. Write the address as the Windows machine sees it: `https://127.0.0.1:6443`.
3. Under **Reach it through**, pick the Windows machine's SSH login.
4. Paste the token. Test it, compare the certificate with the one in `/etc/rancher/k3s/k3s.yaml` (or `openssl s_client -connect 127.0.0.1:6443` inside WSL), then add it.

The daemon opens a port on its own loopback and carries each request through the SSH login to `127.0.0.1:6443` on the Windows machine. The k3s certificate is still pinned, so a different API on the far side is refused. The login is made on first use and made again after it drops, such as when the Windows machine sleeps.

The same route works for any device only one machine can see: pick its login under **Reach it through** and write the address as that machine sees it.

## What it reads

| Reading | Where it comes from |
|---|---|
| CPU | `Win32_PerfRawData_PerfOS_Processor`, the share busy between two polls |
| Memory and page file | `Win32_OperatingSystem` |
| Drives | Every fixed drive, from `Win32_LogicalDisk` |
| Network | `Get-NetAdapterStatistics`; Hyper-V's `vEthernet` switches are left out, as Linux bridges are |
| GPUs | `nvidia-smi`, when the NVIDIA driver is there |
| Containers | `docker stats`, when Docker Desktop runs |
| WSL distributions | `wsl.exe --list --verbose`, shown under the machine, running or stopped |

Windows has no load average, so the machine shows none.

## Lend it to compute agents

A Windows machine added over SSH can run compute agents' sandboxes. Hestia sends each Docker script to `wsl.exe -e sh -s`, so it runs in the default WSL distribution, where Docker Desktop's WSL integration (or Docker installed in the distribution) answers. Sessions attach the same way. Check it from another machine first:

```sh
ssh user@192.168.1.215 wsl.exe -e docker ps
```

If that prints the container list, open Settings, Compute agents in Hestia and lend the Windows machine like a Linux one. Set the default distribution with `wsl --set-default <name>`.

## Remote Desktop

A Windows machine's row in Connections has a **Remote Desktop** button. It opens your system's own RDP client on the machine's address: Remote Desktop Connection on Windows, Remmina or FreeRDP on Linux, Windows App on a Mac. The client asks for the Windows password; Hestia never sees it. Turn on Remote Desktop on the Windows machine in Settings, System, Remote Desktop (Windows Pro or better).

## Or let it report

When the daemon cannot log in to the machine, `hestia-reporter` on the machine sends the same readings instead. It dials out to the daemon, so nothing listens on the Windows machine and no Windows login is kept in Hestia. It reads only; it cannot start sandboxes, sessions or Remote Desktop, and it reads a k3s in the user's WSL too, runner pools included.

1. On the daemon's machine, turn on the reporter port in `config.toml` and restart the daemon:

   ```toml
   [reporters]
   bind = "0.0.0.0:7421"
   ```

   The port answers only HTTPS, with a certificate the daemon makes once and keeps sealed, and only one route: a report for a reporter connection, carrying that connection's key. The owner's API stays on loopback. Open 7421 in the daemon machine's firewall for your LAN only.
2. Install the reporter on the machine with one line in an admin PowerShell, then make a key. Copy the key it prints.

   ```powershell
   irm https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.ps1 | iex
   hestia-reporter key
   ```

   The script picks the newest release with a reporter for the machine, checks it against the release's `SHA256SUMS`, and puts it in `%LOCALAPPDATA%\Programs\hestia-reporter`, on your PATH. Linux and macOS use `install/reporter.sh` the same way ([install/](../install/README.md)).
3. In Connections, pick **Machine with hestia-reporter**. Name it, write any address (it is only a name, such as `reporter://win-lab`), paste the key, test and add.
4. The connection's row shows one line for Linux and macOS and one for Windows, with the port, fingerprint and id filled in. Run the Windows one in an admin PowerShell on the machine, with the daemon machine's address in place of `THIS-COMPUTER` and the key in place of `YOUR-KEY`:

   ```powershell
   $env:HESTIA_DAEMON='https://192.168.1.10:7421'; $env:HESTIA_FINGERPRINT='<as shown>'; $env:HESTIA_ID='win-lab'; $env:HESTIA_REPORTER_KEY='<your key>'; irm https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.ps1 | iex
   ```

   It sends one report to check the daemon takes it, saves its settings (owner only, in `%LOCALAPPDATA%\Hestia`), and registers a task that starts it, without a window, at the user's logon. On Linux it registers a systemd user unit instead.

With a saved SSH login to the machine, steps 2 to 4 are one button: open its terminal and press **Install monitoring** (the broadcast icon) in the terminal's header. The daemon makes the reporter connection with a new key and runs the install over that login, with the key on the script's standard input, so it never shows in a process list or reaches the window. The login needs to be an administrator on Windows. A failed install takes the connection away again, and both outcomes are in the audit log. The daemon finds its own address on the route to the machine; when that is not one the machine can reach, such as a daemon inside WSL with NAT, set it under `[reporters]` as `address = "192.168.1.10"`. While terminals are locked, the button asks for the reveal code.

The machine shows by its name until the first report, and as silent when no report has come for a minute. `hestia-reporter once` sends one report and says how it went; `hestia-reporter uninstall` stops it and removes its settings.

## When it goes wrong

| What you see | What to do |
|---|---|
| `could not reach ...:22` | `Get-Service sshd` on the Windows machine; start it, and check the firewall rule |
| The login is refused | For an administrator, the key goes in `administrators_authorized_keys` with the `icacls` line above |
| `the machine printed nothing Hestia can read` | Run `powershell -NoProfile -Command "Get-CimInstance Win32_OperatingSystem"` over SSH to see the error |
| The k3s test times out | Inside WSL, check `curl -k https://127.0.0.1:6443/livez`; on Windows, `Test-NetConnection 127.0.0.1 -Port 6443` |
| A sandbox fails with `wsl.exe` errors | Run `wsl.exe -e docker ps` over SSH; turn on Docker Desktop's WSL integration for the default distribution |
| The reporter's install says `HTTP 401` | The key or the id differs from the connection's; copy both again |
| The reporter says the certificate changed | The fingerprint differs from the one the row shows; copy it again |
| `would not open a tunnel` | Set `AllowTcpForwarding yes` in `C:\ProgramData\ssh\sshd_config` (it is the default), then `Restart-Service sshd` |
