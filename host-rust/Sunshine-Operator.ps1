<#
.SYNOPSIS
Operate a single private Rust host child over its standard streams.
.PARAMETER Profile
Isolated host directory, created on first use.
.PARAMETER BasePort
Loopback HTTP port. TLS uses BasePort-5 and RTSP uses BasePort+21.
.PARAMETER Program
Optional locally selected streaming application.
#>
param([Parameter(Mandatory)][string]$Profile, [Parameter(Mandatory)][ValidateRange(1029,65514)][int]$BasePort,
      [string]$Program, [string[]]$ProgramArgs = @())
# Compatibility entry point for existing callers of the script.
$arguments = @($Profile, "$BasePort")
if ($Program) { $arguments += $Program; $arguments += $ProgramArgs }
& (Join-Path $PSScriptRoot 'Sunshine-Operator.exe') @arguments | Out-Null
exit $LASTEXITCODE
