# The first minute of a new person on Windows, as the README tells it. Run by
# first-minute.yml on a machine that has no rigger.
$ErrorActionPreference = "Stop"
$here = Split-Path $PSScriptRoot

# Types the line of the README that begins so.
function Typed([string]$begins) {
    $line = (Select-String -Path (Join-Path $here "README.md") -Pattern "^$begins" | Select-Object -First 1).Line
    Write-Host "`n> $line"
    $global:LASTEXITCODE = 0
    Invoke-Expression $line
    if ($LASTEXITCODE -ne 0) { throw "$line left with $LASTEXITCODE" }
}
# GitHub answers 503 now and then, and that is not what is looked at here.
foreach ($try in 1..3) {
    try { Typed "irm .*install\.ps1"; break } catch {
        if ($try -eq 3) { throw }
        Write-Host $_.Exception.Message
        Start-Sleep 20
    }
}

# What a new terminal has.
$env:Path = [Environment]::GetEnvironmentVariable("Path", "User") + ";" + [Environment]::GetEnvironmentVariable("Path", "Machine")
function Say {
    Write-Host "`n> rigger $args"
    & rigger @args
    if ($LASTEXITCODE -ne 0) { throw "rigger $args left with $LASTEXITCODE" }
}
$sample = Join-Path $env:RUNNER_TEMP "dev\sample"
New-Item -ItemType Directory -Force $sample | Out-Null
Set-Location $sample
git init -q
Say --version
Typed "rigger project add"
Typed "rigger version add"
Say plan
Say doctor
if (-not ((& rigger context) -match "read a sheet")) { throw "the packet does not have the task" }
