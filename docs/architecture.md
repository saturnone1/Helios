# Helios architecture

[한국어](architecture.ko.md)

Helios is an unofficial fork of [Sunshine](https://github.com/LizardByte/Sunshine) (GPL-3.0). Most of the host is still
Sunshine's code. This page describes the structure of **this repository**, as read from the source. Colors in the
diagrams mark what Helios added or changed (green) against code that is unchanged from upstream (gray).

What this page does not cover: the client side. Moonlight-protocol clients are developed elsewhere. The companion
client [Selene](https://github.com/saturnone1/Selene) lives in its own repository and was not examined for this
page, so nothing here describes a client's internals.

## 1. Overall composition: client and host

A paired client talks to the host over the GameStream/Moonlight protocol. Port numbers are offsets from the `port`
setting (default base `47989`, `src/config.cpp`); the offsets are constants in `src/nvhttp.h`, `src/rtsp.h`,
`src/stream.h` and `src/confighttp.h`.

```mermaid
flowchart LR
  subgraph Client["Moonlight-protocol client, e.g. Selene (separate repo)"]
    C1[Pairing + app list + launch]
    C2[Video / audio / input]
    C3[Text clipboard sync]
  end

  subgraph Host["Helios host process (C++)"]
    NV["nvhttp<br/>HTTP base+0 · HTTPS base-5<br/>/serverinfo /pair /applist /launch /resume /cancel /clipboard"]
    RT["rtsp<br/>setup listener base+21"]
    ST["stream<br/>video UDP base+9 · control base+10 · audio UDP base+11"]
    CH["confighttp<br/>Web UI + REST API base+1 (HTTPS)"]
  end

  Admin[Operator browser]

  C1 -->|"HTTP(S), mutual TLS after pairing"| NV
  C3 -->|"POST /clipboard (HTTPS, paired clients)"| NV
  NV -->|"launch session: keys, resolution, app"| RT
  C2 -->|"RTSP, optionally encrypted (rtspenc://)"| RT
  RT --> ST
  ST <-->|"UDP video, audio, control, input"| C2
  Admin -->|"PIN entry, apps, config, logs"| CH

  classDef helios fill:#d8f5d8,stroke:#2e7d32,color:#000
  classDef upstream fill:#eeeeee,stroke:#777,color:#000
  class C3 helios
  class NV,RT,ST,CH upstream
```

Helios-specific parts of this picture: the `/clipboard` endpoint and its exchange protocol (`src/clipboard.*`), and
the changes to pairing/session checks inside `nvhttp`/`rtsp` (see section 5). Port offsets and the RTSP/stream split
are Sunshine's.

## 2. Modules in this repository and what they do

```mermaid
flowchart TB
  main["main.cpp<br/>startup, threads, shutdown"]

  subgraph Net["Protocol front ends"]
    nvhttp["nvhttp.cpp<br/>pairing, app list, launch/resume/cancel, clipboard route"]
    rtsp["rtsp.cpp<br/>RTSP setup, launch-session handoff"]
    stream["stream.cpp<br/>video/audio/control/input transport"]
    confighttp["confighttp.cpp<br/>Web UI server + /api/*"]
  end

  subgraph Media["Capture and encode"]
    video["video.cpp<br/>encoder probing + encode loop"]
    audio["audio.cpp<br/>capture + Opus"]
    input["input.cpp<br/>keyboard, mouse, gamepad"]
    platform["platform/windows · linux · macos<br/>capture, encoders, input, mDNS"]
  end

  subgraph State["State and policy"]
    config["config.cpp"]
    process["process.cpp<br/>apps and launch"]
    crypto["crypto.cpp<br/>certs, pairing crypto"]
    display["display_device.cpp<br/>display configuration"]
    clip["clipboard.cpp<br/>bounded text exchange"]
    shp["session_host_policy.h<br/>pre-login policy parser"]
  end

  subgraph Web["Web UI sources"]
    vue["src_assets/common/assets/web/*.vue<br/>Home · Pin · Apps · Config · Troubleshooting"]
  end

  subgraph Svc["Service-side session hosting"]
    winsvc["tools/sunshinesvc.cpp<br/>Windows service launcher"]
    lxsh["packaging/linux/sunshine-session-host.py<br/>Linux X11 supervisor"]
  end

  Rust["host-rust/<br/>experimental, not in the CMake build"]

  main --> nvhttp & rtsp & confighttp
  main --> video & input & process & display & platform
  nvhttp --> crypto & process & clip & display
  nvhttp --> rtsp --> stream
  stream --> video & audio & input
  video & audio & input --> platform
  confighttp --> config & process & nvhttp
  confighttp -. serves .-> vue
  winsvc -. starts per session .-> main
  lxsh -. starts per seat .-> main
  shp -. policy shared by .-> confighttp

  classDef helios fill:#d8f5d8,stroke:#2e7d32,color:#000
  classDef upstream fill:#eeeeee,stroke:#777,color:#000
  class clip,shp,lxsh,Rust helios
  class nvhttp,rtsp,display,vue,winsvc,confighttp,platform helios
  class main,stream,video,audio,input,config,process,crypto upstream
```

| Module | Path | Responsibility (read from the source) |
|---|---|---|
| Startup | `src/main.cpp` | Initializes platform, process (apps), input, encoder probing, HTTP certificates; starts mDNS and UPnP; runs `nvhttp::start`, `confighttp::start`, `rtsp_stream::start` on their own threads; starts the tray and update worker. |
| GameStream HTTP(S) | `src/nvhttp.cpp` | `/serverinfo`, `/pair`, `/applist`, `/appasset`, `/launch`, `/resume`, `/cancel` and (Helios) `/clipboard`. Builds the launch session (keys, resolution, fps, app id, client cert) and hands it to RTSP. |
| RTSP and stream | `src/rtsp.cpp`, `src/stream.cpp` | RTSP session setup (optionally encrypted), then the video, audio and control channels. |
| Capture and encode | `src/video.cpp`, `src/audio.cpp`, `src/platform/*` | Encoder probing at startup; per-OS capture, encoders and audio. Linux includes X11, KMS, Wayland, PipeWire/portal and Vulkan paths; Windows includes WGC and NVIDIA settings handling; macOS ScreenCaptureKit and VideoToolbox. |
| Input | `src/input.cpp`, `src/platform/*/input*` | Keyboard, mouse, touch, gamepad injection; virtual HID support in `src/platform/virtualhid_input.*`. |
| Web UI server | `src/confighttp.cpp` | Serves the Vue app and `/api/*` (apps, config, PIN list/entry/cancel, clients, logs, permissions, virtual-input license). |
| Web UI | `src_assets/common/assets/web/` | Vue pages (Home, Pin, Apps, Config tabs including `SessionHosting.vue`, Troubleshooting), built with Vite. |
| Clipboard | `src/clipboard.*` | Text-only, up to 1 MiB, UTF-8 validated, with a revision token so a stale client write gets `409`. |
| Pre-login policy | `src/session_host_policy.h`, `tools/sunshinesvc.cpp`, `packaging/linux/sunshine-session-host.py` | `session_host_prelogin` (and poll/retry/stop/seat) settings; unreadable or invalid files never enable pre-login. |
| Display | `src/display_device.cpp` | Display configuration for sessions (Helios: reaches the Winlogon desktop on Windows). |
| Rust host | `host-rust/` | Separate experimental implementation of part of the host and a web console; not wired to CMake/CI (see its own `REPORT.ko.md`). |

The coloring in the diagram follows [section 5](#5-what-helios-adds-or-changes-versus-upstream). Files are marked
"Helios" if this repository's notes or SPDX headers show they were added or changed for the fork; I did not diff every
function of the shared files, so a green box on a shared file means "contains Helios changes", not "all Helios".

## 3. Key data flows

### 3.1 Pair, launch and stream

```mermaid
sequenceDiagram
  participant Op as Operator (browser)
  participant CL as Client
  participant NV as nvhttp
  participant CH as confighttp
  participant RT as rtsp
  participant ST as stream

  CL->>NV: GET /pair (phases, client cert, PIN hash)
  NV-->>CH: pending pairing request listed (GET /api/pin)
  Op->>CH: POST /api/pin (PIN) / DELETE /api/pin (cancel that request)
  CH-->>NV: PIN accepted, client cert stored
  CL->>NV: GET /applist, /serverinfo (HTTPS, client cert verified)
  CL->>NV: GET /launch?appid=...&mode=WxHxFPS...
  NV->>NV: make_launch_session, start app (process), prepare display
  NV->>RT: launch_session_raise
  NV-->>CL: rtsp(s):// URL on base+21
  CL->>RT: RTSP setup
  RT->>ST: start video, audio, control
  ST-->>CL: UDP video/audio, control, receives input
  CL->>NV: GET /cancel (end session)
```

Steps that appear in code: `make_launch_session`, `launch`, `resume`, `cancel` and the `rtsp://`/`rtspenc://` URL
in `src/nvhttp.cpp`; PIN endpoints in `src/confighttp.cpp`. In the pairing diagram I show the operator PIN step as
the web UI's `/api/pin` calls; I did not trace the internal PIN hand-off between `confighttp` and `nvhttp` in detail.

### 3.2 Text clipboard exchange (Helios)

```mermaid
sequenceDiagram
  participant CL as Paired client
  participant NV as nvhttp /clipboard (HTTPS, client cert required)
  participant ST as clipboard state_t
  participant DK as Interactive desktop clipboard

  CL->>NV: POST /clipboard {base revision, optional new text}
  NV->>ST: exchange_desktop_json
  ST->>DK: read_text()
  alt text changed on desktop
    ST->>ST: bump revision
  end
  alt client sent text and base revision is current
    ST->>DK: read again, then write_text()
    ST-->>CL: 200 {revision, text}
  else base revision is stale
    ST-->>CL: 409 {current revision, text}
  else invalid text or desktop unavailable
    ST-->>CL: 400 / 503 (no clipboard contents in errors)
  end
```

### 3.3 Sign-in screen hosting (Helios)

```mermaid
flowchart LR
  pref["session_host_prelogin etc.<br/>(Web UI: Config -> General)"] --> pol[session_host_policy.h parser]
  subgraph Windows
    svc["sunshinesvc.cpp (LocalSystem)"] -->|"console session events"| w[Sunshine worker]
  end
  subgraph Linux
    sup["sunshine-session-host.py<br/>loginctl session discovery"] -->|"worker as that session's user"| lw[Sunshine worker]
  end
  pol -. same policy keys .-> svc
  pol -. same policy keys .-> sup
  w --> net[Client connects after service and network are ready]
  lw --> net
```

The Windows launcher and the Linux supervisor read the same `session_host_*` keys. Behavior details (what the
worker can and cannot capture at the sign-in screen) are in [windows-prelogin.md](windows-prelogin.md) and
[linux-prelogin.md](linux-prelogin.md); I did not run either on real hardware for this document.

## 4. Web UI path

```mermaid
flowchart LR
  B[Browser] -->|HTTPS base+1| CH[confighttp]
  CH -->|"static assets"| V["Vue app (built by Vite)"]
  V -->|"/api/config, /api/apps, /api/pin, /api/logs ..."| CH
  CH --> CFG[config.cpp / sunshine.conf]
  CH --> APPS[apps.json via process.cpp]
  CH --> NVS[nvhttp pairing state]
```

The web UI uses the owner's "connection workbench" layout (see the screenshots); it is not replaced by upstream's UI
when merging upstream. In the code the layout applies to the pages whose root has the `.workbench` class: Home, Pin and
Config. Apps and Troubleshooting still use the classic top navigation.

## 5. What Helios adds or changes versus upstream

Compared with Sunshine v2026.1226.45032 (the revision named in the README). "Added" means found in this repository
and not found in the upstream source at that revision.

| Area | Upstream Sunshine | Helios | Where |
|---|---|---|---|
| Sign-in screen hosting | Not a setting | `session_host_prelogin` policy; Windows service launcher and Linux X11 supervisor | `src/session_host_policy.h`, `tools/sunshinesvc.cpp`, `packaging/linux/sunshine-session-host.py`, `SessionHosting.vue` |
| Text clipboard | Not in the host | Bounded text exchange with revision conflict handling | `src/clipboard.*`, `/clipboard` in `src/nvhttp.cpp` |
| Closed-network profile | General defaults | UPnP, controller emulation and Steam audio driver install off; offline notice panel | `sunshine-offline.conf`, web UI |
| Paired-client handling | Standard | Keep-alive requests re-authorized after revocation; pairing cancel and session ownership checks hardened, with unit tests | `src/nvhttp.cpp`, `src/rtsp.cpp`, `tests/` |
| Linux X11 output resizing | Not included | Resizes the configured XRandR output, keeps other monitors | `src/platform/linux/x11display*`, `X11DisplayOptions.vue` |
| Windows sign-in display access | Not included | Display configuration can reach the Winlogon desktop | `src/display_device.cpp` |
| File persistence | Direct write | Temp file + rename | `src/file_handler.cpp` |
| Web UI | Upstream layout | Connection workbench layout, Korean/English text, Helios name and icons | `src_assets/common/assets/web/` |
| Branding | Sunshine | Helios in UI, tray, shortcuts, icons; internal names, protocol, paths, service names unchanged | `branding/` |
| Rust host | None | Experimental, separate | `host-rust/` |

Not claimed: faster streaming, better quality or lower latency than Sunshine. None of that was measured.

## 6. Unverified items

- The [Selene](https://github.com/saturnone1/Selene) client is a separate repository; its behavior, and whether it
  uses every endpoint above (including `/clipboard`), was not checked.
- Capture and encode internals (`video.cpp`, `stream.cpp`, `platform/*`) are described from their roles and headers,
  not from a line-by-line read. They are Sunshine's code.
- The exact amount of Helios change inside each shared file (`nvhttp.cpp`, `rtsp.cpp`, `display_device.cpp`) was not
  re-diffed for this document; see the Git history and [NOTICE](../NOTICE).
- Mermaid diagrams were written to GitHub's renderer syntax but I could not preview them on GitHub from here.
