<div align="center">
  <img src="branding/helios/helios-512.png" alt="Helios icon" width="160">
  <h1>Helios</h1>
  <h4>A self-hosted desktop and game stream host for Moonlight, tuned for closed networks.</h4>
  <p><a href="README.md">English</a> | <a href="README.ko.md">한국어</a></p>
</div>

> [!IMPORTANT]
> **Helios is an unofficial fork of [Sunshine](https://github.com/LizardByte/Sunshine) by LizardByte. It is not
> affiliated with, endorsed by, or supported by LizardByte or the Sunshine project.** It takes the Sunshine code,
> improves it, and publishes the result under the same license (GPL-3.0). Most of the code is still Sunshine's.
> If you want the official, supported host, use [LizardByte/Sunshine](https://github.com/LizardByte/Sunshine).
> Please do not report Helios problems to the upstream project.

## What is Helios?

Helios streams a PC's desktop and games to [Moonlight](https://moonlight-stream.org/) clients. It keeps the Sunshine
host (pairing, web UI, hardware video encoding, input) and adds changes aimed at running a remote desktop on a closed
network: hosting the Windows or Linux sign-in screen, text clipboard exchange, a closed-network configuration
profile, and stricter handling of paired clients. The host keeps Sunshine's internal names, protocol, config
paths and service names, so existing Moonlight clients, configuration files and scripts keep working.

## Screenshots

The images below are the real web UI built from this repository's source, shown in English. A throwaway local
server supplied made-up data (host name, applications, log lines, two pairing requests on documentation-range
addresses); no real host, address or device name appears. Korean captures are in
[README.ko.md](README.ko.md).

| Home | PIN pairing |
|---|---|
| ![Home page](docs/images/web-ui-en-home.png) | ![PIN pairing page with two pending requests](docs/images/web-ui-en-pin.png) |
| **Applications** | **Troubleshooting** |
| ![Applications page](docs/images/web-ui-en-apps.png) | ![Troubleshooting page](docs/images/web-ui-en-troubleshooting.png) |
| **Configuration** | **Configuration search** |
| ![Configuration page with the sign-in screen setting](docs/images/web-ui-en-config.png) | ![Configuration search listing matching settings](docs/images/web-ui-en-config-search.png) |

The pages use the connection workbench layout: a side navigation, a host status summary on Home, and on the PIN pairing
page a list of pending requests next to the selected device's name and address, where the operator enters the PIN and can
cancel only that request. Configuration search lists the matching settings and opens the chosen one. The sign-in screen
setting on the Configuration page is written in Korean in every language. Other languages still say Sunshine in places.

## Highlights

- **Sign-in screen hosting.** On Windows the service can host the sign-in screen before anyone logs in; on Linux the
  optional `sunshine-session-host` service follows the active X11 seat, including the display manager's greeter.
  Controlled by the `session_host_prelogin` setting. See [Windows](docs/windows-prelogin.md) and
  [Linux](docs/linux-prelogin.md).
- **Text clipboard exchange** between a paired client and the interactive Windows or Linux desktop
  (`src/clipboard.cpp`). Whether it is usable depends on client support.
- **Closed-network profile.** [`sunshine-offline.conf`](sunshine-offline.conf) disables UPnP, controller emulation
  and the Steam audio driver install; the web UI saves these values as disabled; the Home page shows the license and
  third-party notices without internet access.
- **Stricter client handling.** Keep-alive HTTPS requests are authorized again after a pairing is revoked; pairing
  cancel and session ownership checks were hardened in `src/nvhttp.cpp` and `src/rtsp.cpp`, with unit tests.
- **Linux X11 output resizing** of the configured XRandR output while preserving other monitors, with web UI options.
- **Windows sign-in display access.** Display configuration can reach the Winlogon desktop (`src/display_device.cpp`).
- **Safer file writes.** File persistence writes through a temporary file and renames it (`src/file_handler.cpp`).
- **Everything else from Sunshine is kept.** No upstream file was deleted in this fork (compared with upstream
  at v2026.1226.45032). Platform tables are in [docs/compatibility.md](docs/compatibility.md).

## Helios compared with Sunshine

| Area | Sunshine (upstream) | Helios |
|---|---|---|
| Name and icons | Sunshine | Helios in the web UI (English and Korean text, title, icons), tray menu and notifications, Windows shortcut names, Linux launcher name, and the application icons. Internal names, paths, protocol and service names stay as in Sunshine |
| Sign-in screen / before login | Not provided as a setting | Optional hosting on Windows (service) and Linux X11 (session host) |
| Text clipboard exchange | Not in the upstream host | Windows and Linux host-side exchange for paired clients |
| Closed-network use | General-purpose defaults | `sunshine-offline.conf` profile, offline license and notice panel |
| Paired client revocation | Standard behavior | Keep-alive requests re-authorized after revocation, plus session hardening |
| Linux X11 output resize | Not included | Resizes the configured XRandR output |
| Web Home page | Release and update notices | Version, license and notices only (no online release check on Home) |
| Experimental Rust host | None | Separate `host-rust` program, not part of the standard build, incomplete |
| Core host, encoders, platform support | Maintained upstream | Same code base, merged with upstream v2026.1226.45032 |
| Support and releases | LizardByte, official | None from LizardByte. Provided as-is by this fork |
| License | GPL-3.0 | GPL-3.0-only, same LICENSE, upstream notices kept |

"Not provided" and "not included" mean not found in the upstream source at the compared revision. Helios does not
claim better streaming speed, quality or latency than Sunshine, because that has not been measured here.

## Install and build

Helios is built from source. This README does not point to a ready-made Helios installer; if the
[Releases](https://github.com/saturnone1/Sunshine/releases) page lists one, it is built from the matching source
revision and you can check it against the notes in the license section below.

1. Clone: `git clone --recurse-submodules https://github.com/saturnone1/Sunshine.git`
2. Follow [docs/building.md](docs/building.md) for your platform (Windows uses MSYS2 UCRT64, Linux and macOS use
   the listed packages), then run `cmake -B build -G Ninja -S .` and `cmake --build build`.
3. Web UI only (for UI work): `npm ci` then `npx vite build`; tests: `npx vitest run`.
4. Optional closed-network profile: merge the lines of [`sunshine-offline.conf`](sunshine-offline.conf) into
   `sunshine.conf` before the first start.
5. Open the web UI (default `https://localhost:47990`), set credentials, then pair a Moonlight client with the PIN
   page.

Other Sunshine guides still apply: [Getting started](docs/getting_started.md), [Configuration](docs/configuration.md),
[Troubleshooting](docs/troubleshooting.md).

### Experimental Rust host

[`host-rust/`](host-rust) is a separate, experimental program that re-implements part of the GameStream host in
Rust. It is not wired into the CMake build or CI, it does not replace the C++ host, and its own notes
([REPORT.ko.md](host-rust/REPORT.ko.md)) list unfinished and unverified parts. Use the C++ host for real use.

Its management console, rendered from the `host-rust` source in a throwaway profile with made-up data (loopback
addresses only), looks like this. It still shows the Sunshine name, and part of the Korean view is untranslated.

| Home | PIN pairing |
|---|---|
| ![Rust console home](docs/images/rust-console-en-home.png) | ![Rust console PIN pairing](docs/images/rust-console-en-pin.png) |


## License, source and notices

- Helios is licensed under **GPL-3.0-only**; see [LICENSE](LICENSE) (identical to upstream's text).
- Upstream copyright and license notices are retained. This is a modified version of Sunshine; the changes are listed
  in [NOTICE](NOTICE) and recorded commit by commit in the Git history. Files written for this fork carry an SPDX
  `GPL-3.0-only` header.
- Third-party components and their licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and, for the Rust
  program, [host-rust/THIRD_PARTY_LICENSES.md](host-rust/THIRD_PARTY_LICENSES.md).
- **If you receive or distribute a Helios binary:** the complete corresponding source is the Git revision of
  [saturnone1/Sunshine](https://github.com/saturnone1/Sunshine) that the binary was built from. Anyone who distributes
  a binary must offer that source under section 6 of the GPL (for example, ship the source archive with it or link
  to the exact tag, and keep this offer valid), and must keep LICENSE, NOTICE and the third-party notices with it.
  Binaries may also contain FFmpeg and other libraries under their own terms; see the notices file.
- **Check before you distribute a binary.** The default FFmpeg bundle this build links is configured with
  `--enable-gpl` and static x264 and x265, so the binary is a GPL work. The licenses of some bundled libraries and
  of the FFmpeg bundle you actually use were not fully verified, and `libvirtualhid` includes source-available
  parts that are not open source. Read the "Verified" column of [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
  and the texts in [licenses/third-party](licenses/third-party), and check your own build, first.
- Names: Sunshine and its logo belong to their owners. Helios uses its own name and icon and does not use the
  Sunshine logo as its brand. Moonlight, NVIDIA, AMD, Intel, Windows, Steam and other names appear only to describe
  compatibility.

## Help and contributing

This fork has no support relationship with LizardByte. Open issues on
[saturnone1/Sunshine](https://github.com/saturnone1/Sunshine/issues). For problems that also happen on the unmodified
upstream, report them to [LizardByte/Sunshine](https://github.com/LizardByte/Sunshine). Upstream documentation:
[docs.lizardbyte.dev/projects/sunshine](https://docs.lizardbyte.dev/projects/sunshine).
