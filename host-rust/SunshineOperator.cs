// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Windows WPF management of a single local Sunshine host child.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Threading;

/// <summary>Interactive management window and its owned host process.</summary>
public sealed class SunshineOperator {
    readonly Window window;
    readonly ProcessStartInfo launch;
    Process child;
    T Control<T>(string id) where T : FrameworkElement { return (T)window.FindName(id); }
    TextBox Box(string id) { return Control<TextBox>(id); }
    ListBox List(string id) { return Control<ListBox>(id); }
    void Status(string id, string value) { Control<TextBlock>(id).Text = value; }
    void Click(string id, Action action) { Control<Button>(id).Click += (s,e) => action(); }
    static string Quote(string arg) {
        return "\"" + Regex.Replace(Regex.Replace(arg, @"(\\*)""", "$1$1\\\""), @"(\\+)$", "$1$1") + "\"";
    }

    /// <summary>Create the operator using the supplied profile, base port and optional program arguments.</summary>
    public SunshineOperator(string[] args) {
        int port;
        if (args.Length < 2 || !int.TryParse(args[1], out port) || port < 1029 || port > 65514)
            throw new ArgumentException("Usage: Sunshine-Operator.exe PROFILE BASE_PORT [PROGRAM [ARG ...]]");
        var root = Path.GetDirectoryName(typeof(SunshineOperator).Assembly.Location);
        using (var layout = File.OpenRead(Path.Combine(root, "Operator.xaml")))
            window = (Window)XamlReader.Load(layout);
        args = (string[])args.Clone();
        args[0] = Path.GetFullPath(args[0]);
        launch = new ProcessStartInfo(Path.Combine(root,"sunshine-host.exe"), string.Join(" ",args.Select(Quote))) {
            UseShellExecute=false, CreateNoWindow=true, RedirectStandardInput=true, RedirectStandardOutput=true, RedirectStandardError=true
        };
        launch.EnvironmentVariables.Remove("SUNSHINE_SSH_FIXTURE");
        launch.EnvironmentVariables["SUNSHINE_FFMPEG"] = Path.Combine(root,"ffmpeg.exe");
        var requests = List("Requests");
        var pin = Control<PasswordBox>("Pin");
        requests.SelectionChanged += (s,e) => pin.Clear();
        Click("Verify", () => {
            var match = Pending();
            if (match.Success && Regex.IsMatch(pin.Password, "^[0-9]{4}$")) {
                Send("pin " + match.Groups[1] + " " + pin.Password);
                pin.Clear();
            } else Status("PairResult","Select a pending device and enter its four-digit PIN.");
        });
        Click("Decline", () => { var m=Pending(); if(m.Success) Send("cancel " + m.Groups[1]); });
        Click("Inspect", () => Send("diagnostics"));
        Click("Refresh", () => Send("sessions"));
        Click("Grant", () => {
            var session = Regex.Match(Convert.ToString(List("Sessions").SelectedItem), "^session ([0-9a-f]{64}) .*playing=true");
            var scope = Control<ComboBox>("Scope").SelectedItem as ComboBoxItem;
            var path = Box("GrantPath").Text;
            if(session.Success && scope != null && path.Length > 0) Send(scope.Tag + " " + session.Groups[1] + " " + path);
            else Status("GrantResult","Select a playing session, access direction and local path.");
        });
        Click("Save", () => Send("hostname " + Box("Hostname").Text));
        Click("Undo", () => Send("rollback-hostname"));
        Click("Restart", () => { if(child == null || child.HasExited) Start(); else Send("restart"); });
        Click("Preview", Preview);
        window.Closed += (s,e) => {
            var owned = child;
            child = null;
            if(owned == null) return;
            using(owned) {
                if(!owned.HasExited) {
                    owned.StandardInput.Close();
                    if(!owned.WaitForExit(8000)) owned.Kill();
                }
            }
        };
    }
    Match Pending() { return Regex.Match(Convert.ToString(List("Requests").SelectedItem), @"^pending (\d+) "); }
    void ClearSelections() { List("Requests").Items.Clear(); List("Sessions").Items.Clear(); Control<PasswordBox>("Pin").Clear(); }
    void Send(string command) {
        if(child == null || child.HasExited || command.Any(char.IsControl)) return;
        try { child.StandardInput.WriteLine(command); child.StandardInput.Flush(); }
        catch(IOException e) { Status("Health",e.Message); }
    }
    void Start() {
        if(child != null) child.Dispose();
        child = null;
        ClearSelections();
        Status("Health","Starting host");
        try {
            var process = new Process { StartInfo=launch, EnableRaisingEvents=true };
            DataReceivedEventHandler receive = (s,e) => {
                if(e.Data != null) window.Dispatcher.BeginInvoke(new Action(() => {
                    if(child == process) Receive(e.Data);
                }));
            };
            process.OutputDataReceived += receive;
            process.ErrorDataReceived += receive;
            process.Exited += (s,e) => window.Dispatcher.BeginInvoke(DispatcherPriority.Background,new Action(() => {
                if(child == process) { ClearSelections(); Status("Health","Host stopped (exit " + process.ExitCode + "). See Diagnostics."); }
            }));
            process.Start();
            child = process;
            process.BeginOutputReadLine();
            process.BeginErrorReadLine();
        } catch(System.ComponentModel.Win32Exception e) { Status("Health","Host start failed: " + e.Message); }
    }
    void Receive(string line) {
        var log = Box("Log");
        if(log.Text.Length > 20000) log.Text = log.Text.Substring(10000);
        log.AppendText(line + Environment.NewLine);
        log.ScrollToEnd();
        if(Regex.IsMatch(line,@"^pending \d+ ")) List("Requests").Items.Add(line);
        var decision = Regex.Match(line,@"^decision .*request=(\d+)|^pair (\d+) ");
        if(decision.Success) {
            var prefix = "pending " + decision.Groups[1].Value + decision.Groups[2].Value + " ";
            var requests = List("Requests").Items;
            foreach(var item in requests.Cast<string>().Where(v => v.StartsWith(prefix)).ToArray()) requests.Remove(item);
            Status("PairResult",line);
        }
        if(line.StartsWith("sessions ")) List("Sessions").Items.Clear();
        if(line.StartsWith("session ")) List("Sessions").Items.Add(line);
        if(line.StartsWith("transfer-grant ")) Status("GrantResult",line);
        if(line.StartsWith("settings ")) Status("SettingsResult",line);
        if(line.StartsWith("restart requested")) { Status("Health",line); ClearSelections(); }
        var ready = Regex.Match(line,@"^ready (\S+).* host=""([^""]+)""");
        if(ready.Success) {
            Status("Health",ready.Groups[2] + "   " + ready.Groups[1]);
            Box("Hostname").Text = ready.Groups[2].Value;
            Status("SettingsResult","Host listeners ready and saved profile loaded.");
        }
    }
    dynamic ReadJson(string path) { return new JavaScriptSerializer().DeserializeObject(File.ReadAllText(path)); }
    void Preview() {
        try {
            var dir = Box("LegacyPath").Text;
            var name = File.ReadLines(Path.Combine(dir,"sunshine.conf"))
                .Where(s => Regex.IsMatch(s,@"^\s*sunshine_name\s*=")).Select(s => s.Substring(s.IndexOf('=')+1).Trim()).Single();
            if(!Regex.IsMatch(name,@"^[A-Za-z0-9 ._-]{1,63}$")) throw new InvalidDataException("Expected one supported sunshine_name.");
            var lines = new List<string> { "Proposed hostname: " + name };
            var apps = Path.Combine(dir,"apps.json");
            if(File.Exists(apps)) foreach(var app in ReadJson(apps)["apps"]) lines.Add("App (configure locally): " + app["name"]);
            var state = Path.Combine(dir,"sunshine_state.json");
            if(File.Exists(state)) foreach(var device in ReadJson(state)["root"]["named_devices"]) lines.Add("Device (requires fresh pairing): " + device["name"] + " enabled=" + device["enabled"]);
            Box("Summary").Text = string.Join(Environment.NewLine,lines);
            Box("Hostname").Text = name;
            Status("SettingsResult","Review and save the proposed hostname to import it.");
        } catch(Exception e) { Box("Summary").Clear(); Status("SettingsResult","Preview failed: " + e.Message); }
    }

    /// <summary>Start monitoring and show the operator window.</summary>
    public Window Open() { Start(); window.Show(); return window; }

    /// <summary>Launch the Rust management host and open its verified ready generation in the browser.</summary>
    [STAThread] public static int Main(string[] args) {
        try {
            if (args.Length == 1) args = new[] { args[0], "47989" };
            if (args.Length < 2) throw new ArgumentException("Usage: Sunshine-Operator.exe PROFILE [BASE_PORT [PROGRAM ARG ...]]");
            var root = Path.GetDirectoryName(typeof(SunshineOperator).Assembly.Location);
            var profile = Path.GetFullPath(args[0]);
            args[0] = profile;
            var launch = new ProcessStartInfo(Path.Combine(root, "sunshine-host.exe"), "--web " + string.Join(" ", args.Select(Quote))) {
                UseShellExecute=false, CreateNoWindow=true, RedirectStandardOutput=true, RedirectStandardError=true
            };
            launch.EnvironmentVariables.Remove("SUNSHINE_SSH_FIXTURE");
            launch.EnvironmentVariables["SUNSHINE_FFMPEG"] = Path.Combine(root, "ffmpeg.exe");
            using (var host = Process.Start(launch)) {
                host.BeginErrorReadLine();
                string line, address = null;
                bool opened = false;
                while ((line = host.StandardOutput.ReadLine()) != null) {
                    if (line.StartsWith("management ")) address = line.Substring(11);
                    if (!opened && (line.StartsWith("ready ") || line == "management-only ready") && address != null) {
                        var setup = Path.Combine(profile, "open-sunshine.html");
                        try {
                            var target = File.Exists(setup) ? setup : address;
                            if (Environment.GetEnvironmentVariable("SUNSHINE_BROWSER_URL_ONLY") == "1") {
                                Console.WriteLine(target);
                                Console.Out.Flush();
                            } else {
                                Process.Start(new ProcessStartInfo(target) { UseShellExecute=true });
                            }
                        } catch {
                            MessageBox.Show(File.Exists(setup) ? setup : address, "Open Sunshine in your browser");
                        }
                        opened = true;
                    }
                }
                host.WaitForExit();
                if (host.ExitCode != 0) throw new IOException("Host could not start or stopped unexpectedly. Check the private profile and available ports.");
                return host.ExitCode;
            }
        } catch(Exception e) { MessageBox.Show(e.Message,"Sunshine"); return 1; }
    }
}