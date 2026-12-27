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

Helios streams a PC's desktop and games to [Moonlight](https://moonlight-stream.org/) clients, including its companion
client [Selene](https://github.com/saturnone1/Selene). It keeps the Sunshine host (pairing, web UI, hardware video
encoding, input) and adds what a remote desktop on a closed network needs. Internal names, protocol, config paths and
service names stay Sunshine's, so existing clients, configuration files and scripts keep working.

## Screenshots

| Home | PIN pairing |
|---|---|
| ![Home page](docs/images/web-ui-en-home.png) | ![PIN pairing page with two pending requests](docs/images/web-ui-en-pin.png) |

All pages, in English and Korean, with notes on how they were captured: [docs/screenshots.md](docs/screenshots.md).

## Features

- **Sign-in screen hosting** on Windows (service) and Linux X11 (session host), set by `session_host_prelogin`.
  See [Windows](docs/windows-prelogin.md) and [Linux](docs/linux-prelogin.md).
- **Text clipboard exchange** between a paired client and the host desktop (`src/clipboard.cpp`).
- **Closed-network profile**: [`sunshine-offline.conf`](sunshine-offline.conf) turns off UPnP, controller emulation and
  the Steam audio driver install; the web UI shows license and notices without internet access.
- **Stricter paired-client handling** in `src/nvhttp.cpp` and `src/rtsp.cpp`, with unit tests.
- **Linux X11 output resizing**, **Windows sign-in display access** and **safer file writes**.
- **Everything else from Sunshine is kept**, except the unreachable Featured Apps page; the old web UI sources are kept on the
  [`archive/old-ui`](https://github.com/saturnone1/Helios/tree/archive/old-ui) branch.

What differs from Sunshine, row by row: [docs/helios-vs-sunshine.md](docs/helios-vs-sunshine.md). Helios does not claim
better speed, quality or latency than Sunshine; that has not been measured.

## Architecture

```mermaid
flowchart LR
  Client["Moonlight-protocol client<br/>(e.g. Selene)"] -->|"HTTP(S) pairing, launch, clipboard"| NV[nvhttp]
  Client -->|RTSP setup| RT[rtsp] --> ST["stream<br/>video / audio / control / input"]
  Browser[Operator browser] -->|"Web UI + /api"| CH[confighttp]
  NV --> RT
  ST --> Media["capture + encode<br/>(platform/windows, linux, macos)"]
```

Module map, data flows (pair/launch/stream, clipboard, sign-in hosting) and what Helios changed:
[docs/architecture.md](docs/architecture.md) ([한국어](docs/architecture.ko.md)).

## Install and build

Helios is built from source. This README does not point to a ready-made installer; if the
[Releases](https://github.com/saturnone1/Helios/releases) page lists one, it is built from the matching source revision.

1. Clone: `git clone --recurse-submodules https://github.com/saturnone1/Helios.git`
2. Follow [docs/building.md](docs/building.md) for your platform (Windows uses MSYS2 UCRT64), then
   `cmake -B build -G Ninja -S .` and `cmake --build build`.
3. Web UI only: `npm ci`, then `npx vite build`; tests: `npx vitest run`.
4. Optional closed-network profile: merge [`sunshine-offline.conf`](sunshine-offline.conf) into `sunshine.conf` before the
   first start.
5. Open the web UI (default `https://localhost:47990`), set credentials, then pair a client with the PIN page.

Other guides: [Getting started](docs/getting_started.md), [Configuration](docs/configuration.md),
[Troubleshooting](docs/troubleshooting.md). An experimental, unfinished Rust host also exists:
[docs/experimental-rust-host.md](docs/experimental-rust-host.md).

## Based on Sunshine

Helios is a modified version of [LizardByte/Sunshine](https://github.com/LizardByte/Sunshine). Upstream copyright and
license notices are retained; the changes are listed in [NOTICE](NOTICE) and recorded commit by commit in the Git
history. The fork is merged with upstream v2026.1226.45032.

## License

- **GPL-3.0-only.** [LICENSE](LICENSE) is identical to upstream's text.
- **If you distribute a Helios binary**, the complete corresponding source is the Git revision of
  [saturnone1/Helios](https://github.com/saturnone1/Helios) it was built from. You must offer it under section 6 of the
  GPL and keep LICENSE, NOTICE and the third-party notices with it.
- **Check before you distribute.** The default FFmpeg bundle is configured with `--enable-gpl` and static x264/x265, some
  bundled libraries were not fully verified, and `libvirtualhid` includes source-available (not open source) parts.
  Details: [docs/license-and-notices.md](docs/license-and-notices.md), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
- **Names.** Sunshine and its logo belong to their owners; Helios uses its own name and icon.

## Help

No support relationship with LizardByte. Open issues on [saturnone1/Helios](https://github.com/saturnone1/Helios/issues).
For problems that also happen on unmodified upstream, report to [LizardByte/Sunshine](https://github.com/LizardByte/Sunshine).
Upstream docs: [docs.lizardbyte.dev/projects/sunshine](https://docs.lizardbyte.dev/projects/sunshine).
