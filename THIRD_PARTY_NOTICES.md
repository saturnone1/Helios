# Third-party notices

Helios is a modified version of [Sunshine](https://github.com/LizardByte/Sunshine) and is distributed under
GPL-3.0-only (see [LICENSE](LICENSE) and [NOTICE](NOTICE)). It builds on, links to, or bundles the third-party
components below. Each component keeps its own license and copyright; those terms are not replaced by this
file. This list is an inventory for convenience and is not legal advice.

Exact pinned versions and hashes are in [package-lock.cmake](package-lock.cmake) (C++ host),
[package.json](package.json) and [package-lock.json](package-lock.json) (web UI), and
[host-rust/Cargo.lock](host-rust/Cargo.lock) (experimental Rust host).

## C++ host (fetched or linked by the CMake build)

| Component | Role | License |
|---|---|---|
| [Boost](https://www.boost.org/) | C++ libraries | Boost Software License 1.0 |
| [FFmpeg](https://ffmpeg.org/) | Video encoding. Binaries come from the [LizardByte/build-deps](https://github.com/LizardByte/build-deps) release named in `package-lock.cmake` | LGPL-2.1-or-later, or GPL-2.0-or-later, depending on the FFmpeg build configuration; see that release for the exact configuration |
| [nv-codec-headers](https://github.com/FFmpeg/nv-codec-headers) | NVENC headers, supplied with build-deps | MIT |
| [moonlight-common-c](https://github.com/moonlight-stream/moonlight-common-c) | GameStream protocol helpers | GPL-3.0 |
| [Simple-Web-Server](https://github.com/eidheim/Simple-Web-Server) | HTTP/HTTPS server | MIT |
| [ViGEmClient](https://github.com/LizardByte/Virtual-Gamepad-Emulation-Client) | Windows gamepad client library | MIT |
| [NVIDIA NVAPI](https://github.com/NVIDIA/nvapi) | NVIDIA display API headers | MIT |
| [TPCircularBuffer](https://github.com/michaeltyson/TPCircularBuffer) | macOS audio ring buffer | zlib-style license (see the project) |
| [wayland-protocols](https://github.com/wayland/wayland-protocols), [wlr-protocols](https://github.com/wlroots/wlr-protocols) | Wayland protocol XML | MIT-style (see the projects) |
| [glad](https://github.com/Dav1dde/glad), [libdisplaydevice](https://github.com/LizardByte/libdisplaydevice), [libvirtualhid](https://github.com/LizardByte/libvirtualhid), [tray](https://github.com/LizardByte/tray), [plasma-wayland-protocols](https://github.com/KDE/plasma-wayland-protocols) | Loader, display control, virtual input, system tray, KDE protocols | See the LICENSE file of each project at the revision pinned in `package-lock.cmake` |
| OpenSSL, Opus, and other system libraries | Cryptography, audio, and platform support, linked from the build machine | Their own licenses (for example OpenSSL 3 is Apache-2.0, Opus is BSD-3-Clause) |

Qt is not used by this repository: it contains no Qt or QML sources. Moonlight clients, including Moonlight Qt,
are separate programs that are not part of Helios.

## Web UI (bundled into the built web assets)

| Package | Version | License |
|---|---|---|
| vue | 3.5.48 | MIT |
| vue-router | 5.7.7 | MIT |
| vue-i18n, @intlify/message-compiler | 11.6.0 | MIT |
| bootstrap | 5.3.9 | MIT |
| @lucide/vue | 1.96.0 | ISC |
| vue3-simple-icons | 16.10.0 | MIT |
| date-fns | 4.4.0 | MIT |
| marked | 18.0.12 | MIT |

Transitive npm dependencies are listed in `package-lock.json`. Their licenses are recorded in each package.

## Experimental Rust host (`host-rust`)

221 third-party crates are pinned in `host-rust/Cargo.lock`. Their declared licenses are inventoried in
[host-rust/THIRD_PARTY_LICENSES.md](host-rust/THIRD_PARTY_LICENSES.md). All of them are permissive
(MIT, Apache-2.0, Unicode-3.0, Zlib, BSL-1.0, Unlicense, CC0-1.0) or offered under a permissive alternative.

## Trademarks

Sunshine and the Sunshine logo are marks of their respective owners. Steam is a trademark of Valve Corporation
(see NOTICE). Moonlight, NVIDIA, GameStream, AMD, Intel, Windows, and other product names are used only to
describe compatibility and belong to their owners. Helios is not affiliated with any of them.
