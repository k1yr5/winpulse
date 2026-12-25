<#
.SYNOPSIS
    Agent-friendly CPU triage built on `winpulse list --json`.

.DESCRIPTION
    Takes one snapshot, keeps processes at or above -CpuThreshold, and prints a
    single compact JSON report on stdout. Errors go to stderr. Nothing is killed.

.PARAMETER CpuThreshold
    Minimum cpu_percent (100 = one logical core) for a process to be reported.

.PARAMETER Filter
    Optional case-insensitive substring filter passed to winpulse (name, PID,
    user, exe, cmdline, status).

.PARAMETER Limit
    How many rows to inspect before thresholding (default 60; 0 = all).

.PARAMETER Winpulse
    Path to winpulse.exe. Defaults to $env:WINPULSE_BIN or `winpulse` on PATH.

.EXAMPLE
    .\examples\triage.ps1 -CpuThreshold 25 | ConvertFrom-Json

.EXAMPLE
    .\examples\triage.ps1 -CpuThreshold 10 -Filter python -Limit 20
#>
[CmdletBinding()]
param(
    [double]$CpuThreshold = 25,
    [string]$Filter = "",
    [int]$Limit = 60,
    [string]$Winpulse = $(if ($env:WINPULSE_BIN) { $env:WINPULSE_BIN } else { "winpulse" })
)

$ErrorActionPreference = "Stop"

$listArgs = @("list", "--json", "--limit", "$Limit")
if ($Filter) {
    $listArgs += @("--filter", $Filter)
}

$previousEncoding = [Console]::OutputEncoding
try {
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
    $raw = & $Winpulse @listArgs
    $exitCode = $LASTEXITCODE
} catch {
    [Console]::Error.WriteLine("triage.ps1: could not run '$Winpulse': $($_.Exception.Message)")
    exit 1
} finally {
    [Console]::OutputEncoding = $previousEncoding
}

if ($exitCode -ne 0) {
    [Console]::Error.WriteLine("triage.ps1: winpulse list exited with code $exitCode")
    exit $exitCode
}

$snapshot = ($raw -join "`n") | ConvertFrom-Json

$hot = @(
    $snapshot.processes |
        Where-Object { [double]$_.cpu_percent -ge $CpuThreshold } |
        ForEach-Object {
            [pscustomobject]@{
                pid          = $_.pid
                ppid         = $_.ppid
                name         = $_.name
                cpu_percent  = $_.cpu_percent
                memory_bytes = $_.memory_bytes
                user         = $_.user
                exe          = $_.exe
                cmdline      = @($_.cmdline)
            }
        }
)

$report = [pscustomobject]@{
    ts                    = $snapshot.ts
    threshold_cpu_percent = $CpuThreshold
    filter                = $(if ($Filter) { $Filter } else { $null })
    scanned_processes     = $snapshot.total_processes
    matched_processes     = $snapshot.matched
    hot_count             = $hot.Count
    system                = $snapshot.system
    hot                   = $hot
}

$report | ConvertTo-Json -Depth 8
