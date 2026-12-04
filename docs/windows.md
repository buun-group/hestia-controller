# Windows machines and k3s in WSL

Hestia watches a Windows machine over the OpenSSH server Windows ships with. Nothing else is installed on it. The same SSH login then carries a Kubernetes connection to a k3s running inside WSL on that machine, which nothing else on the network can see.

## Contents

- [Set up the Windows machine](#set-up-the-windows-machine)
- [Add the Windows machine](#add-the-windows-machine)
- [Watch a k3s inside WSL](#watch-a-k3s-inside-wsl)
- [What it reads](#what-it-reads)
- [Lend it to compute agents](#lend-it-to-compute-agents)
- [Remote Desktop](#remote-desktop)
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

## When it goes wrong

| What you see | What to do |
|---|---|
| `could not reach ...:22` | `Get-Service sshd` on the Windows machine; start it, and check the firewall rule |
| The login is refused | For an administrator, the key goes in `administrators_authorized_keys` with the `icacls` line above |
| `the machine printed nothing Hestia can read` | Run `powershell -NoProfile -Command "Get-CimInstance Win32_OperatingSystem"` over SSH to see the error |
| The k3s test times out | Inside WSL, check `curl -k https://127.0.0.1:6443/livez`; on Windows, `Test-NetConnection 127.0.0.1 -Port 6443` |
| A sandbox fails with `wsl.exe` errors | Run `wsl.exe -e docker ps` over SSH; turn on Docker Desktop's WSL integration for the default distribution |
| `would not open a tunnel` | Set `AllowTcpForwarding yes` in `C:\ProgramData\ssh\sshd_config` (it is the default), then `Restart-Service sshd` |
