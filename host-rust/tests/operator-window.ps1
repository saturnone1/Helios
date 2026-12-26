# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
<# .SYNOPSIS
Exercise the shipped operator controls against its real child host in a disposable test profile.
#>
param([Parameter(Mandatory)]$Payload, [Parameter(Mandatory)]$Workspace, [Parameter(Mandatory)][int]$Port)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationFramework
$probe = New-Object Windows.Threading.DispatcherTimer
$probe.Interval = [TimeSpan]::FromMilliseconds(150)
$script:step = 0
$deadline = [DateTime]::UtcNow.AddSeconds(80)
function Click-Control($name) {
    $tab = $c[$name]
    while ($tab -and $tab -isnot [Windows.Controls.TabItem]) { $tab = $tab.Parent }
    if ($tab) { $tab.IsSelected = $true; $window.UpdateLayout() }
    $c[$name].RaiseEvent((New-Object Windows.RoutedEventArgs ([Windows.Controls.Button]::ClickEvent)))
}
function Save-WindowImage($name) {
    if (!$env:SUNSHINE_WINDOW_EVIDENCE) { return }
    $window.UpdateLayout()
    $image = New-Object Windows.Media.Imaging.RenderTargetBitmap ([int]$window.ActualWidth),([int]$window.ActualHeight),96,96,([Windows.Media.PixelFormats]::Pbgra32)
    $image.Render($window)
    $encoder = New-Object Windows.Media.Imaging.PngBitmapEncoder
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($image))
    $file = [IO.File]::Create((Join-Path $env:SUNSHINE_WINDOW_EVIDENCE "$name.png"))
    try { $encoder.Save($file) } finally { $file.Dispose() }
}
$probe.Add_Tick({
    try {
        if ([DateTime]::UtcNow -gt $deadline) { throw "Timeout at step $script:step. $($c.Log.Text)" }
        switch ($script:step) {
            0 {
                if ($c.Requests.Items.Count -eq 1) { [IO.File]::WriteAllText((Join-Path $Workspace 'first-pending'),'1') }
                if ($c.Requests.Items.Count -ne 2) { return }
                if ($c.Requests.SelectedIndex -ne -1) { throw 'Unexpected automatic selection' }
                $c.Requests.SelectedIndex = 1
                Save-WindowImage 'native-pairing'
                $c.Pin.Password = '0000'
                Click-Control Decline
            }
            1 {
                if ($c.Requests.Items.Count -ne 1) { return }
                if ($c.Requests.SelectedIndex -ne -1 -or $c.Pin.Password) { throw 'Selection or PIN survived decline' }
                $c.Requests.SelectedIndex = 0
                $c.Pin.Password = $env:SUNSHINE_FIXTURE_PIN
                Click-Control Verify
            }
            2 {
                if ($c.PairResult.Text -notlike '* enrolled device=*') { return }
                $c.Hostname.Text = 'bad<name>'
                Click-Control Save
            }
            3 {
                if ($c.SettingsResult.Text -notlike 'settings failed*') { return }
                $c.LegacyPath.Text = Join-Path $Workspace 'legacy'
                Click-Control Preview
                if ($c.Summary.Text -notlike '*Disabled peer*' -or $c.Hostname.Text -ne 'Migrated Fixture') { throw 'Legacy preview did not match fixture' }
                Click-Control Save
            }
            4 {
                if ($c.SettingsResult.Text -notlike 'settings saved*') { return }
                Click-Control Restart
            }
            5 {
                if ($c.Health.Text -notlike 'Migrated Fixture *') { return }
                $xml = [xml](New-Object Net.WebClient).DownloadString("http://127.0.0.1:$Port/serverinfo")
                if ($xml.root.hostname -ne 'Migrated Fixture') { throw 'Restart failed independent health probe' }
                Click-Control Undo
                Click-Control Restart
            }
            6 {
                if ($c.Health.Text -notlike 'Sunshine Rust Sandbox *') { return }
                $xml = [xml](New-Object Net.WebClient).DownloadString("http://127.0.0.1:$Port/serverinfo")
                if ($xml.root.hostname -ne 'Sunshine Rust Sandbox') { throw 'Rollback health probe failed' }
                Click-Control Inspect
                [IO.File]::WriteAllText((Join-Path $Workspace 'capture-ready'),'1')
            }
            7 {
                if ($c.Log.Text -notlike '*rtsp PLAY 200*') { return }
                Click-Control Refresh
            }
            8 {
                if ($c.Sessions.Items.Count -ne 1) { return }
                $c.Sessions.SelectedIndex = 0
                $c.Scope.SelectedIndex = 1
                $c.GrantPath.Text = $Workspace
                Click-Control Grant
            }
            9 {
                if ($c.GrantResult.Text -notlike 'transfer-grant true*expires=session-end') { return }
                if (!(Test-Path (Join-Path $Workspace 'capture-ended'))) { return }
                Save-WindowImage 'native-grant'
                Click-Control Grant
            }
            10 {
                if ($c.GrantResult.Text -notlike 'transfer-grant false*expired session*') { return }
                $script:hostnamePath = Join-Path $Workspace 'profile/hostname'
                [IO.File]::WriteAllText($script:hostnamePath, 'Invalid<>')
                Click-Control Restart
            }
            11 {
                if ($c.Health.Text -notlike 'Host stopped*') { return }
                [IO.File]::WriteAllText($script:hostnamePath, 'Recovered')
                $script:conflict = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $Port)
                $script:conflict.Start()
                Click-Control Restart
            }
            12 {
                if ($c.Health.Text -notlike 'Host stopped*') { return }
                $script:conflict.Stop()
                Click-Control Restart
            }
            13 {
                if ($c.Health.Text -notlike 'Recovered *') { return }
                $xml = [xml](New-Object Net.WebClient).DownloadString("http://127.0.0.1:$Port/serverinfo")
                if ($xml.root.hostname -ne 'Recovered') { throw 'Retry failed independent health probe' }
                [IO.File]::WriteAllText((Join-Path $Workspace 'window.log'), $c.Log.Text)
                $window.Close()
            }
        }
        $script:step++
    } catch {
        [IO.File]::WriteAllText((Join-Path $Workspace 'error'), $_.Exception.Message)
        $window.Close()
    }
})
$probe.Start()
try {
    $fixture = Join-Path $PSScriptRoot 'window_media.py'
    [void][Reflection.Assembly]::LoadFrom((Join-Path $Payload 'Sunshine-Operator.exe'))
    $operator = [SunshineOperator]::new([string[]]@((Join-Path $Workspace 'profile'), $Port, $env:SUNSHINE_FIXTURE_PYTHON, $fixture, '--target', $Workspace))
    $window = $operator.Open()
    $c = @{}
    foreach ($element in ([xml](Get-Content -Raw (Join-Path $Payload 'Operator.xaml'))).SelectNodes('//*[@Name]')) {
        $name = $element.GetAttribute('Name')
        $c[$name] = $window.FindName($name)
    }
    $frame = New-Object Windows.Threading.DispatcherFrame
    $window.Add_Closed({ $frame.Continue = $false })
    [Windows.Threading.Dispatcher]::PushFrame($frame)
}
finally { $probe.Stop(); if ($script:conflict) { $script:conflict.Stop() } }
if ($script:step -ne 14) { throw "Operator verification ended at step $script:step" }
