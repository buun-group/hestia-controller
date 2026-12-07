# Installs hestia-reporter on Windows, from this repository's GitHub releases, in one line of PowerShell:
#
#   irm https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.ps1 | iex
#
# With the connection's settings from Hestia, it also starts the reporter with this user's session:
#
#   $env:HESTIA_DAEMON='https://hestia.lan:7421'; $env:HESTIA_FINGERPRINT='AB:CD:...'; $env:HESTIA_ID='my-pc'; $env:HESTIA_REPORTER_KEY='<key>'; irm .../install/reporter.ps1 | iex
#
# Through a Hestia Gateway, HESTIA_DAEMON is the gateway's wss:// address and HESTIA_GATEWAY_CLIENT_TOKEN takes the
# fingerprint's place.
#
# Easiest: Hestia's Add a machine gives a line that fetches this script from your Hestia Gateway, which sets
# $HestiaGateway to its own address, with a one-time code that sets everything else up:
#
#   $env:HESTIA_ENROLL='K7QF-3MZD-9WXR'; irm 'https://hestia-gateway.you.workers.dev/install.ps1?v=0.3.0' | iex
#
# It picks the newest release that carries a reporter for this machine (a stable one before a beta), or the tag in
# HESTIA_VERSION, such as v0.3.0-beta.19. The download must match the release's SHA256SUMS. The program goes in
# %LOCALAPPDATA%\Programs\hestia-reporter, which joins this user's PATH. Running it again updates the reporter in place.
# Run it in an admin PowerShell, which registering a task at startup needs; the reporter itself runs as you, so it sees
# your WSL distributions and Docker Desktop.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# Windows PowerShell 5.1 offers TLS 1.0 first; GitHub takes 1.2 and up.
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$repo = 'buun-group/hestia-controller'
$name = 'hestia-reporter'
$folder = Join-Path $env:LOCALAPPDATA "Programs\$name"
$exe = Join-Path $folder "$name.exe"
# The scheduled task hestia-reporter install registers (crates/reporter/src/service.rs).
$taskName = 'Hestia Reporter'

# A 32-bit or emulated PowerShell reports its own architecture; PROCESSOR_ARCHITEW6432 holds the machine's.
$machine = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
$arch = switch ($machine) {
    'AMD64' { 'x86_64' }
    'ARM64' { 'aarch64' }
    default { throw "hestia-reporter install: no reporter is built for $machine" }
}
$target = "$arch-pc-windows-msvc"

$releases = if ($env:HESTIA_VERSION) {
    @(Invoke-RestMethod "https://api.github.com/repos/$repo/releases/tags/$($env:HESTIA_VERSION)")
} else {
    @(Invoke-RestMethod "https://api.github.com/repos/$repo/releases?per_page=30")
}
$assets = @($releases | ForEach-Object { $_.assets } | Where-Object { $_.name -like "$name-*-$target.exe" })
$asset = @($assets | Where-Object { $_.name -notlike '*-beta.*' }) + $assets | Select-Object -First 1
if (-not $asset) { throw "hestia-reporter install: no release carries a reporter for $target" }

$url = $asset.browser_download_url
$base = $url.Substring(0, $url.LastIndexOf('/'))
$work = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    Write-Host "Downloading $($asset.name)"
    $download = Join-Path $work $asset.name
    Invoke-WebRequest $url -OutFile $download -UseBasicParsing
    $sums = (Invoke-WebRequest "$base/SHA256SUMS" -UseBasicParsing).Content
    if ($sums -is [byte[]]) { $sums = [Text.Encoding]::UTF8.GetString($sums) }
    $line = $sums -split "`n" | Where-Object { $_ -match "^([0-9a-f]{64}) +\*?$([regex]::Escape($asset.name))\s*$" } | Select-Object -First 1
    if (-not $line) { throw "hestia-reporter install: $($asset.name) is not in the release's SHA256SUMS" }
    $want = ($line -split ' ')[0]
    $got = (Get-FileHash $download -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($got -ne $want) { throw "hestia-reporter install: $($asset.name) does not match its checksum; nothing was installed" }

    # A running reporter holds its program open: stop it, swap the file, and the task starts the new one below.
    $task = Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
    if ($task) { Stop-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue }
    Get-Process -Name $name -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Path $folder -Force | Out-Null
    Move-Item $download $exe -Force
    Write-Host "Installed $exe"
} finally {
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}

$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($path -split ';') -notcontains $folder) {
    [Environment]::SetEnvironmentVariable('Path', ((@($path, $folder) | Where-Object { $_ }) -join ';'), 'User')
    $env:Path = "$env:Path;$folder"
    Write-Host "Added $folder to your PATH; new terminals find $name by name."
}

if ($env:HESTIA_ENROLL -and $HestiaGateway) {
    # Served by a Hestia Gateway, whose /install.ps1 sets $HestiaGateway: the code from Add a machine does the rest.
    $code = $env:HESTIA_ENROLL
    Remove-Item Env:HESTIA_ENROLL
    & $exe install --daemon $HestiaGateway --enroll $code
} elseif ($env:HESTIA_DAEMON -and $env:HESTIA_GATEWAY_CLIENT_TOKEN -and $env:HESTIA_ID -and $env:HESTIA_REPORTER_KEY) {
    # Through a Hestia Gateway: no fingerprint, and the token reaches install through HESTIA_GATEWAY_CLIENT_TOKEN.
    & $exe install --daemon $env:HESTIA_DAEMON --id $env:HESTIA_ID
} elseif ($env:HESTIA_DAEMON -and $env:HESTIA_FINGERPRINT -and $env:HESTIA_ID -and $env:HESTIA_REPORTER_KEY) {
    # Not exit: under irm | iex that would close the window. The key reaches install through HESTIA_REPORTER_KEY.
    & $exe install --daemon $env:HESTIA_DAEMON --fingerprint $env:HESTIA_FINGERPRINT --id $env:HESTIA_ID
} elseif ($task) {
    Start-ScheduledTask -TaskName $taskName
    Write-Host 'The reporter was already set up; it runs the new version now.'
} else {
    Write-Host ''
    Write-Host 'Next: make a key, add a hestia-reporter connection in Hestia with it, then run the install line Hestia gives:'
    Write-Host "  $name key"
}
