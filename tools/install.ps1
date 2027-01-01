# rigger installer for Windows:
#   irm https://raw.githubusercontent.com/lacodda/rigger/main/tools/install.ps1 | iex
$ErrorActionPreference = "Stop"

$repo = "lacodda/rigger"
# $env:RIGGER_RELEASES names another place that answers as these pages do.
$releases = if ($env:RIGGER_RELEASES) { $env:RIGGER_RELEASES } else { "https://github.com/$repo/releases" }

# $env:RIGGER_FROM is a rigger.exe that is here already, such as the one the
# window carries: it is put in place, and nothing is asked of the network.
$from = $env:RIGGER_FROM

# The tag comes from the /releases/latest redirect rather than the REST API:
# unauthenticated API calls are capped at 60 per hour per IP, and an installer
# that fails because someone else on the same address ran it is no installer.
# $env:RIGGER_VERSION pins a specific release.
$tag = $env:RIGGER_VERSION
if (-not $tag -and -not $from) {
    $request = [Net.HttpWebRequest]::Create("$releases/latest")
    $request.AllowAutoRedirect = $false
    $request.UserAgent = "rigger-installer"
    try {
        $response = $request.GetResponse()
        $tag = ($response.Headers["Location"] -split "/")[-1]
        $response.Close()
    } catch {
        throw "Cannot resolve the latest release of ${repo}: $($_.Exception.Message)"
    }
}
if (-not $from -and (-not $tag -or $tag -notmatch '^v\d')) {
    throw "Cannot resolve the latest release of $repo - set `$env:RIGGER_VERSION to a tag like vX.Y.Z"
}

$name = "rigger-$tag-x86_64-pc-windows-msvc"
$url = "$releases/download/$tag/$name.zip"
$dir = if ($env:RIGGER_INSTALL_DIR) { $env:RIGGER_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "Programs\rigger" }
$tmp = Join-Path ([IO.Path]::GetTempPath()) "rigger-install-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force $tmp | Out-Null

# A rigger that is running holds its file - most often the MCP server an
# assistant keeps open for the whole session - and Windows will not
# overwrite a running program, but it will rename one. So the old file is
# moved aside under a name of its own, the new one takes its place, and the
# running process carries on from the old bytes until it exits. What was
# moved aside is removed by the next install, once nothing holds it. Three
# releases in a row were installed by renaming the old file by hand.
function Move-Aside([string]$path) {
    if (-not (Test-Path $path)) { return }
    try {
        Remove-Item $path -Force -ErrorAction Stop
    } catch {
        $stem = [IO.Path]::GetFileNameWithoutExtension($path)
        $aside = Join-Path (Split-Path $path) "$stem.$([guid]::NewGuid().ToString('N').Substring(0, 8)).old.exe"
        Move-Item $path $aside -Force
        Write-Host "$stem.exe is in use; the old one is moved aside, and the next install removes it. Restart the assistant to have its MCP server run the new one."
    }
}

function Clear-Aside([string]$dir) {
    Get-ChildItem $dir -Filter "*.old.exe" -ErrorAction SilentlyContinue |
        ForEach-Object { Remove-Item $_.FullName -Force -ErrorAction SilentlyContinue }
}

try {
    if ($from) {
        $exe = Get-Item $from
    } else {
        Write-Host "Downloading $url"
        Invoke-WebRequest $url -OutFile (Join-Path $tmp "rigger.zip")
        # Windows' own tar, by its full path: with Git Bash installed, GNU tar
        # comes first in PATH and chokes on C:\ paths, and Expand-Archive is not
        # found by a Windows PowerShell that was started from PowerShell 7.
        & (Join-Path $env:SystemRoot "System32\tar.exe") -xf (Join-Path $tmp "rigger.zip") -C $tmp
        if ($LASTEXITCODE -ne 0) { throw "tar could not unpack rigger.zip" }
        $exe = Get-ChildItem $tmp -Recurse -Filter "rigger.exe" | Select-Object -First 1
        if (-not $exe) { throw "rigger.exe not found in the downloaded archive" }
    }
    New-Item -ItemType Directory -Force $dir | Out-Null
    Clear-Aside $dir
    # Started once before it takes the place of the one that is there: a program
    # that does not run on this machine changes nothing on it.
    $new = Join-Path $dir "rigger.new.exe"
    Copy-Item $exe.FullName $new -Force
    $starts = $false
    try { & $new --version | Out-Null; $starts = $LASTEXITCODE -eq 0 } catch { Write-Host $_.Exception.Message }
    if (-not $starts) {
        Remove-Item $new -Force
        throw "rigger $tag does not start on this system, so nothing was changed; build it here instead: cargo install rigger"
    }
    Move-Aside (Join-Path $dir "rigger.exe")
    Move-Item $new (Join-Path $dir "rigger.exe") -Force
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

# Short alias `rgr` as a hard link, not a copy: a copy doubles the install for
# no new code and goes stale the moment an update replaces the binary. A
# symlink would need elevation on Windows; a hard link does not, as long as
# both names are on one volume - and they are, since the alias lands beside
# the binary. Skipped when another `rgr` already answers in PATH;
# $env:RIGGER_NO_ALIAS=1 opts out.
$alias = Join-Path $dir "rgr.exe"
if (-not $env:RIGGER_NO_ALIAS) {
    $existing = Get-Command rgr -ErrorAction SilentlyContinue
    if (-not $existing -or $existing.Source -eq $alias) {
        # A link cannot be created over an existing name, and a running `rgr`
        # holds its name the way a running `rigger` does.
        Move-Aside $alias
        try {
            New-Item -ItemType HardLink -Path $alias -Target (Join-Path $dir "rigger.exe") -ErrorAction Stop | Out-Null
            Write-Host "Alias rgr -> rigger"
        } catch {
            # A different volume, or a filesystem without hard links: a copy
            # still works, it just has to be refreshed by the installer.
            Copy-Item (Join-Path $dir "rigger.exe") $alias -Force
            Write-Host "Alias rgr -> rigger (copied - this filesystem has no hard links)"
        }
    } else {
        Write-Host "Note: 'rgr' already resolves to $($existing.Source) - alias skipped."
    }
}

# $env:RIGGER_NO_PATH leaves everything outside the install directory alone: an
# install into a scratch directory, such as `furca release verify --install`,
# must not add itself to the PATH or register itself with an assistant.
if ($env:RIGGER_NO_PATH) {
    Write-Host "Installed rigger $tag to $dir\rigger.exe"
    return
}

# Add the directory to the user PATH in the registry, keeping the value's
# type. PATH is almost always REG_EXPAND_SZ, with entries like %JAVA_HOME%\bin
# stored unexpanded; the .NET environment API rewrites it as a plain string
# and silently breaks every such entry (found on this very installer). So: read the raw value, compare case-insensitively
# without a trailing slash, write it back as an expandable string, and tell
# running shells about it. A PATH failure must not fail the install.
try {
    $key = Get-Item "HKCU:\Environment"
    $raw = [string]$key.GetValue("Path", "", "DoNotExpandEnvironmentNames")
    $entries = @($raw -split ";" | Where-Object { $_ })
    $wanted = $dir.TrimEnd("\")
    $present = $entries | Where-Object { $_.TrimEnd("\") -ieq $wanted }
    if (-not $present) {
        $value = if ($entries.Count -gt 0) { ($entries + $wanted) -join ";" } else { $wanted }
        Set-ItemProperty -Path "HKCU:\Environment" -Name Path -Value $value -Type ExpandString
        if (-not ("RiggerInstall.Env" -as [type])) {
            Add-Type -Namespace RiggerInstall -Name Env -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll", SetLastError = true, CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
'@
        }
        $result = [System.UIntPtr]::Zero
        # HWND_BROADCAST = 0xffff, WM_SETTINGCHANGE = 0x1A, SMTO_ABORTIFHUNG = 0x2
        [RiggerInstall.Env]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, "Environment", 0x2, 5000, [ref]$result) | Out-Null
        Write-Host "Added $dir to your user PATH - open a new terminal to pick it up."
    }
} catch {
    Write-Host "Note: could not update the user PATH ($($_.Exception.Message)); add $dir to it yourself."
}
Write-Host "Installed rigger $tag to $dir\rigger.exe"

# Connect the assistant: the record, the MCP server it reads and writes it
# through, the skill that says how, and the hook that closes a sitting. The
# program does it, so that every way of installing has the same one step.
#
# Never fatal: an install that works is worth more than a connection that is
# tidy. $env:RIGGER_NO_REGISTER=1 opts out.
if ($env:RIGGER_NO_REGISTER) {
    Write-Host "Next: run 'rigger init', and 'rigger connect' for your coding assistant"
    return
}
Write-Host ""
try { & (Join-Path $dir "rigger.exe") connect } catch { $LASTEXITCODE = 1 }
if ($LASTEXITCODE -ne 0) {
    Write-Host "Note: the assistant was not connected; run 'rigger init', then 'rigger connect'."
}
