//! What the adapter runs on the machine: one POSIX shell script that prints each source under a `@@name` line, so one
//! login (or one local process) reads everything. It only reads: files under `/proc` and `/sys`, `df`, and, when they
//! are there, `nvidia-smi` and `docker stats`. A missing tool prints nothing and the section stays empty.

/// The script. `timeout` keeps a stuck Docker from holding the poll.
pub const SCRIPT: &str = r#"
echo @@host; hostname; (. /etc/os-release 2>/dev/null; echo "$PRETTY_NAME"); uname -r; (. /etc/os-release 2>/dev/null; echo "$ID")
echo @@cpus; nproc 2>/dev/null || getconf _NPROCESSORS_ONLN
echo @@model; grep -m1 -E '^(model name|Model)' /proc/cpuinfo | cut -d: -f2-
echo @@stat; head -n 1 /proc/stat
echo @@mem; cat /proc/meminfo
echo @@load; cat /proc/loadavg
echo @@uptime; cat /proc/uptime
echo @@df; df -P -B1 -x tmpfs -x devtmpfs -x overlay -x squashfs -x efivarfs 2>/dev/null
echo @@net; cat /proc/net/dev
echo @@ip; hostname -I 2>/dev/null
echo @@temp; cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null
echo @@gpu; nvidia-smi --query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu --format=csv,noheader,nounits 2>/dev/null
echo @@docker; timeout 8 docker stats --no-stream --format '{{json .}}' 2>/dev/null
echo @@started; ids=$(timeout 8 docker ps -q 2>/dev/null); [ -n "$ids" ] && timeout 8 docker inspect --format '{{.Name}} {{.State.StartedAt}}' $ids 2>/dev/null
echo @@end
"#;

/// The command that reads [`WINDOWS_SCRIPT`] from standard input on Windows, through OpenSSH's default shell.
pub const WINDOWS_COMMAND: &str = "powershell -NoProfile -NonInteractive -Command -";

/// The same readings on Windows, from Windows PowerShell 5.1 (built in), printed in the Linux script's shapes so one
/// parser reads both: the CPU line carries idle and total 100 ns ticks, memory comes as `/proc/meminfo` lines, drives
/// as `df` rows, adapters as `/proc/net/dev` rows. `@@wsl` lists the WSL distributions. Each statement sits on one line
/// and the script ends with a blank line, which `-Command -` needs to run the last one.
pub const WINDOWS_SCRIPT: &str = r#"$ErrorActionPreference = 'SilentlyContinue'; $ProgressPreference = 'SilentlyContinue'; $os = Get-CimInstance Win32_OperatingSystem; $nt = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'; Add-Type -AssemblyName Microsoft.VisualBasic; $ci = New-Object Microsoft.VisualBasic.Devices.ComputerInfo; $nics = [Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces() | Where-Object { $_.NetworkInterfaceType -ne 'Loopback' }
'@@host'; $env:COMPUTERNAME; if ($os.Caption) { $os.Caption } elseif ($ci.OSFullName) { $ci.OSFullName } elseif ($nt.ProductName) { $nt.ProductName } else { 'Windows' }; [Environment]::OSVersion.Version.ToString(); 'windows'
'@@cpus'; $env:NUMBER_OF_PROCESSORS
'@@model'; (Get-ItemProperty 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0').ProcessorNameString
'@@stat'; $p = Get-CimInstance Win32_PerfRawData_PerfOS_Processor | Where-Object Name -eq '_Total'; if ($p) { 'cpu {0} 0 0 {1} 0 0 0 0' -f ($p.Timestamp_Sys100NS - $p.PercentProcessorTime), $p.PercentProcessorTime } else { Add-Type -Name Times -Namespace Hestia -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool GetSystemTimes(out long idle, out long kernel, out long user);'; $i = 0L; $k = 0L; $u = 0L; if ([Hestia.Times]::GetSystemTimes([ref]$i, [ref]$k, [ref]$u)) { 'cpu {0} 0 0 {1} 0 0 0 0' -f ($k + $u - $i), $i } }
'@@mem'; if ($os) { 'MemTotal: {0} kB' -f $os.TotalVisibleMemorySize; 'MemAvailable: {0} kB' -f $os.FreePhysicalMemory; 'SwapTotal: {0} kB' -f $os.SizeStoredInPagingFiles; 'SwapFree: {0} kB' -f $os.FreeSpaceInPagingFiles } else { 'MemTotal: {0} kB' -f [int64]($ci.TotalPhysicalMemory / 1KB); 'MemAvailable: {0} kB' -f [int64]($ci.AvailablePhysicalMemory / 1KB) }
'@@uptime'; if ($os.LastBootUpTime) { [int]((Get-Date) - $os.LastBootUpTime).TotalSeconds } else { [int64]([Diagnostics.Stopwatch]::GetTimestamp() / [Diagnostics.Stopwatch]::Frequency) }
'@@df'; 'Filesystem 1-blocks Used Available Capacity Mounted'; [IO.DriveInfo]::GetDrives() | Where-Object { $_.DriveType -eq 'Fixed' -and $_.IsReady } | ForEach-Object { '{0} {1} {2} {3} 0% {4}' -f $_.Name.TrimEnd('\'), $_.TotalSize, ($_.TotalSize - $_.TotalFreeSpace), $_.AvailableFreeSpace, $_.Name }
'@@net'; 'Inter-|'; ' face |'; $nics | ForEach-Object { $s = $_.GetIPStatistics(); '{0}: {1} 0 0 0 0 0 0 0 {2} 0 0 0 0 0 0 0' -f $_.Name, $s.BytesReceived, $s.BytesSent }
'@@ip'; $nics | Where-Object { $_.OperationalStatus -eq 'Up' -and $_.Name -notlike 'vEthernet*' } | ForEach-Object { $_.GetIPProperties().UnicastAddresses } | Where-Object { $_.Address.AddressFamily -eq 'InterNetwork' } | ForEach-Object { $_.Address.ToString() }
'@@gpu'; if (Get-Command nvidia-smi) { nvidia-smi --query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu --format=csv,noheader,nounits }
'@@docker'; $w = $null; $d = $null; if (Get-Command docker) { $d = docker stats --no-stream --format '{{json .}}'; if ($LASTEXITCODE -ne 0) { $d = $null } }; if (-not $d -and (Get-Command wsl.exe)) { $running = wsl.exe --list --running --quiet | ForEach-Object { $_.Replace([string][char]0, '').Replace([string][char]0xFEFF, '').Trim() } | Where-Object { $_ -and $_ -notlike 'docker-desktop*' }; foreach ($n in $running) { $o = wsl.exe -d $n -e docker stats --no-stream --format '{{json .}}'; if ($LASTEXITCODE -eq 0 -and $o) { $w = $n; $d = $o; break } } }; $d
'@@started'; if ($w) { $ids = wsl.exe -d $w -e docker ps -q; if ($ids) { wsl.exe -d $w -e docker inspect --format '{{.Name}} {{.State.StartedAt}}' $ids } } elseif (Get-Command docker) { $ids = docker ps -q; if ($ids) { docker inspect --format '{{.Name}} {{.State.StartedAt}}' $ids } }
'@@wsl'; if (Get-Command wsl.exe) { $env:WSL_UTF8 = '1'; wsl.exe --list --verbose }
'@@end'

"#;

/// What runs a POSIX command on a Windows machine: its default WSL distribution, where Docker Desktop (or Docker
/// itself) answers. Sandboxes on Windows run this way.
pub const WSL: &str = "wsl.exe -e";

/// How long the Windows script may run: PowerShell starts slowly and `docker stats` waits a moment.
pub const WINDOWS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(40);

/// The most the script's output may be, in bytes: a machine with hundreds of containers still fits.
pub const OUTPUT_LIMIT: usize = 512 * 1024;
