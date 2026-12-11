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
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationFramework
[xml]$layout = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'Operator.xaml'))
$window = [Windows.Markup.XamlReader]::Load((New-Object Xml.XmlNodeReader $layout))
$c = @{}
foreach ($element in $layout.SelectNodes('//*[@Name]')) {
    $name = $element.GetAttribute('Name')
    $c[$name] = $window.FindName($name)
}
# Quote according to the Windows argv convention, including trailing backslashes.
function Quote-Argument([string]$value) { '"' + (($value -replace '(\\*)"', '$1$1\"') -replace '(\\+)$','$1$1') + '"' }
$info = New-Object Diagnostics.ProcessStartInfo
$info.FileName = Join-Path $PSScriptRoot 'sunshine-host.exe'
$arguments = @([IO.Path]::GetFullPath($Profile), [string]$BasePort)
if ($Program) { $arguments += $Program; $arguments += $ProgramArgs }
$info.Arguments = ($arguments | ForEach-Object {Quote-Argument $_}) -join ' '
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.RedirectStandardInput = $info.RedirectStandardOutput = $info.RedirectStandardError = $true
$info.EnvironmentVariables.Remove('SUNSHINE_SSH_FIXTURE')
$info.EnvironmentVariables['SUNSHINE_FFMPEG'] = Join-Path $PSScriptRoot 'ffmpeg.exe'
$child = [Diagnostics.Process]::Start($info)
function Send-Command([string]$line) {
    if ($line -match '[\x00-\x1f]' -or $child.HasExited) { return }
    $child.StandardInput.WriteLine($line)
    $child.StandardInput.Flush()
}
$c.Requests.Add_SelectionChanged({$c.Pin.Clear()})
$c.Verify.Add_Click({
    if ($c.Requests.SelectedItem -match '^pending (\d+) ' -and $c.Pin.Password -cmatch '^[0-9]{4}$') {
        $id = ($c.Requests.SelectedItem -split ' ')[1]
        Send-Command "pin $id $($c.Pin.Password)"
        $c.Pin.Clear()
    } else { $c.PairResult.Text = 'Select a pending device and enter its four-digit PIN.' }
})
$c.Decline.Add_Click({if ($c.Requests.SelectedItem -match '^pending (\d+) ') {Send-Command "cancel $($Matches[1])"}})
$c.Inspect.Add_Click({Send-Command 'diagnostics'})
$c.Refresh.Add_Click({Send-Command 'sessions'})
$c.Grant.Add_Click({
    if ($c.Sessions.SelectedItem -match '^session ([0-9a-f]{64}) .*playing=true' -and $c.Scope.SelectedItem -and $c.GrantPath.Text) {
        Send-Command "$($c.Scope.SelectedItem.Tag) $($Matches[1]) $($c.GrantPath.Text)"
    } else { $c.GrantResult.Text = 'Select a playing session, access direction and local path.' }
})
$c.Save.Add_Click({Send-Command "hostname $($c.Hostname.Text)"})
$c.Undo.Add_Click({Send-Command 'rollback-hostname'})
$c.Restart.Add_Click({Send-Command 'restart'})
$c.Preview.Add_Click({
    try {
        $dir = $c.LegacyPath.Text
        $names = @(Get-Content -LiteralPath (Join-Path $dir 'sunshine.conf') | Where-Object {$_ -match '^\s*sunshine_name\s*='} | ForEach-Object {($_ -split '=',2)[1].Trim()})
        if ($names.Count -ne 1 -or $names[0] -cnotmatch '^[A-Za-z0-9 ._-]{1,63}$') { throw 'Expected one supported sunshine_name.' }
        $summary = @("Proposed hostname: $($names[0])")
        $apps = Join-Path $dir 'apps.json'
        if (Test-Path -LiteralPath $apps) {
            foreach ($app in (Get-Content -Raw -LiteralPath $apps | ConvertFrom-Json).apps) { $summary += "App (configure locally): $($app.name)" }
        }
        $state = Join-Path $dir 'sunshine_state.json'
        if (Test-Path -LiteralPath $state) {
            foreach ($device in (Get-Content -Raw -LiteralPath $state | ConvertFrom-Json).root.named_devices) {
                $summary += "Device (requires fresh pairing): $($device.name) enabled=$($device.enabled)"
            }
        }
        $c.Summary.Text = $summary -join [Environment]::NewLine
        $c.Hostname.Text = $names[0]
        $c.SettingsResult.Text = 'Review and save the proposed hostname to import it.'
    } catch { $c.Summary.Text = ''; $c.SettingsResult.Text = "Preview failed: $_" }
})
function Receive-Line([string]$line) {
    if ($c.Log.Text.Length -gt 20000) { $c.Log.Text = $c.Log.Text.Substring(10000) }
    $c.Log.AppendText($line + [Environment]::NewLine)
    $c.Log.ScrollToEnd()
    if ($line -match '^pending \d+ ') { [void]$c.Requests.Items.Add($line) }
    if ($line -match '^decision .*request=(\d+)|^pair (\d+) ') {
        $id = if ($Matches[1]) { $Matches[1] } else { $Matches[2] }
        foreach ($item in @($c.Requests.Items)) { if ($item -like "pending $id *") { $c.Requests.Items.Remove($item) } }
        $c.PairResult.Text = $line
    }
    if ($line -like 'sessions *') { $c.Sessions.Items.Clear() }
    if ($line -like 'session *') { [void]$c.Sessions.Items.Add($line) }
    if ($line -like 'transfer-grant *') { $c.GrantResult.Text = $line }
    if ($line -like 'settings *') { $c.SettingsResult.Text = $line }
    if ($line -like 'restart requested*') { $c.Health.Text = $line; $c.Sessions.Items.Clear(); $c.Requests.Items.Clear() }
    if ($line -match '^ready (\S+).* host="([^"]+)"') {
        $c.Health.Text = "$($Matches[2])   $($Matches[1])"
        $c.Hostname.Text = $Matches[2]
        $c.SettingsResult.Text = 'Host listeners ready and saved profile loaded.'
    }
}
$streams = @($child.StandardOutput,$child.StandardError)
$reads = @($streams[0].ReadLineAsync(),$streams[1].ReadLineAsync())
$timer = New-Object Windows.Threading.DispatcherTimer
$timer.Interval = [TimeSpan]::FromMilliseconds(100)
$timer.Add_Tick({
    for ($i=0; $i -lt 2; $i++) {
        while ($null -ne $reads[$i] -and $reads[$i].IsCompleted) {
            $line = $reads[$i].Result
            if ($null -eq $line) { $reads[$i] = $null; break }
            Receive-Line $line
            $reads[$i] = $streams[$i].ReadLineAsync()
        }
    }
    if ($child.HasExited) { $timer.Stop(); $c.Health.Text = "Host stopped (exit $($child.ExitCode)). See Diagnostics." }
})
try { $timer.Start(); [void]$window.ShowDialog() }
finally {
    $timer.Stop()
    if (!$child.HasExited) { $child.StandardInput.Close(); if (!$child.WaitForExit(8000)) { $child.Kill() } }
    $child.Dispose()
}
