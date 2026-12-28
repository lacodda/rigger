# The first minute of a new person on Windows, as the README tells it. Run by
# first-minute.yml on a machine that has no rigger.
$ErrorActionPreference = "Stop"
$here = Split-Path $PSScriptRoot

$line = Select-String -Path (Join-Path $here "README.md") -Pattern "^irm .*install\.ps1" | Select-Object -First 1
Write-Host "> $($line.Line)"
Invoke-Expression $line.Line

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
Say project add .
Say version add sample v0.1.0 --title "First light" --task "read a sheet"
Say plan
Say doctor
if (-not ((& rigger context) -match "read a sheet")) { throw "the packet does not have the task" }
