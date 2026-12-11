# Windows PIN and TLS interoperability

## Local operator on Windows

Open the packaged operator with Windows PowerShell. Supply a new or previously initialized private Rust profile and an unused port group.

```powershell
powershell.exe -NoProfile -STA -File .\Sunshine-Operator.ps1 -Profile "D:\Private Test\Host" -BasePort 54872
```

The WPF window starts its own Rust host, directs FFmpeg to the packaged executable, and exchanges commands and results on private child pipes. Closing the window drains this host. To configure a streamable application, supply `-Program` and optionally `-ProgramArgs` from PowerShell. The console entry point remains `sunshine-host.exe PROFILE BASE_PORT [PROGRAM ARG ...]`. Type `help` to list commands.

Select the numbered request matching the device ID, address and certificate fingerprint. A pending request lasts 30 seconds. Submitting the four-digit PIN starts a second timed protocol exchange. The enrollment result follows verification and publication of trust. A declined or expired request requires a fresh selection.

`sessions` lists live generations, the authenticated device fingerprint, a local session alias and current file scopes. A grant takes either the full generation ID or the displayed alias followed by an absolute path. Source permits reading one file, destination permits writing children of one folder, and move-source additionally permits removing the source after verified completion. Each grant ends with its session. The explicit text clipboard operation is independent. Diagnostics lists the configured encoder, FFmpeg and audio helper presence, network listeners, local target and sessions. The event log records actual launch and RTSP outcomes.

### Settings, legacy copies and rollback

The Settings tab previews an operator-supplied **copy** of a legacy directory. It reads `sunshine_name` from `sunshine.conf`, application names from optional `apps.json`, and names and enabled flags from optional `sunshine_state.json` under `root.named_devices`. Review the proposed name and save to import it. Application commands require local configuration and devices require fresh pairing. Disabled entries never gain access. The source files remain available for rollback to the old product.

Saving a supported hostname (1–63 ASCII letters, digits, spaces, dots, underscores or hyphens) preserves the preceding value in `hostname.previous` under the locked Rust profile. Restore previous hostname stages that value. Restart closes active sessions, reloads the profile and rebinds all three listeners before reporting readiness. The Rust CLI commands are `hostname NAME`, `rollback-hostname` and `restart`. Existing Rust identities and enrolled certificates persist through these operations.

The Windows regression driver `tests/operator_window.py --payload PATH --client PATH` uses a disposable profile, a loopback Rust Moonlight peer, the shipped operator controls and a process-owned target window. It requires Windows Python with Tk, PowerShell with WPF, the packaged runtime and a compatible client. `tests/loopback.py --host PATH --rust-client PATH` also exercises incorrect PINs and stale submissions.

This is the first pairing milestone. The current host and subsequent measurements are documented in [GameStream host verification](STREAMING.md).

On 2026-12-11, the Rust host completed GameStream v7 PIN pairing with the Windows Moonlight binary whose SHA-256 is `c178c48f8979c50338fe1b5a4fcd1d3d199e812222e311436bc1c54eceef33c7`. The test used IPv4 loopback and disposable host and portable client directories on Windows 11 Pro build 26200. The release host SHA-256 is `08878e498835efce2c3712d0e179a763ee4c56c11d30999034ebeff2c93d1c6e`. It was built with Rust 1.100.1 for x86_64-pc-windows-gnu and links MSYS2 UCRT64 OpenSSL 3.6.5 through rust-openssl 0.10.82.

The host accepts a private stdin command `pin REQUEST_ID FOUR_DIGITS` for a pending registration. The client proves both knowledge of the PIN-derived AES key and possession of its RSA private key. The host writes the client certificate after verifying that proof. A new TLS connection must present an enrolled certificate. The host profile contains a private key and belongs in a directory accessible only to the fixture operator.

Under the MSYS2 UCRT64 shell and Rust environment described in REPORT.ko.md, run from host-rust:

```sh
bash verify.sh
python tests/loopback.py --moonlight C:/Projects/Workspaces/Display/dist/Moonlight/Moonlight.exe
```

Format and Clippy checks, five unit tests and the release build passed. The legacy client reached mTLS pairchallenge and listed Desktop after host restart using the saved profiles. The fixture also exercised abrupt host termination, rebind, admission timeout and concurrent pending registrations. See [wire test output](evidence/pin-loopback.log). Item 108 independently reported its Rust client completed pairing and returned Desktop ID 1 from a fresh client process. The peer result is operator-reported.

The catalog contains one Desktop entry. Authenticated launch, RTSP sessions, control, capture, encoded audio/video transport and target input have no successful integration path in this build. The installed AMD Radeon Graphics and RX 7900 XTX adapters were enumerated only. Media codecs, hardware encoding, device-loss recovery, latency and multi-session isolation have no measurements here.
