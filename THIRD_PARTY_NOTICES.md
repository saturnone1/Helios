# Third-party notices

Helios is a modified version of [Sunshine](https://github.com/LizardByte/Sunshine) and is distributed under
GPL-3.0-only (see [LICENSE](LICENSE) and [NOTICE](NOTICE)). It builds on, links to, or bundles the third-party
components below. Each component keeps its own license and copyright; those terms are not replaced by this
file. This list is an inventory for convenience and is not legal advice.

Exact pinned versions and hashes are in [package-lock.cmake](package-lock.cmake) (C++ host),
[package.json](package.json) and [package-lock.json](package-lock.json) (web UI), and
[host-rust/Cargo.lock](host-rust/Cargo.lock) (experimental Rust host).

## C++ host (fetched or linked by the CMake build)

License texts that could be fetched at the pinned revisions are stored in
[licenses/third-party/](licenses/third-party). The file names carry the version or commit that was read. The
"Verified" column says what was checked on 2026-12-26; anything marked "not verified" was not read and must be
checked before you distribute a binary.

| Component (pinned in `package-lock.cmake`) | Role | License | Verified |
|---|---|---|---|
| Boost 1.93.0 | C++ libraries | Boost Software License 1.0 | [text](licenses/third-party/Boost-1.93.0_LICENSE_1_0.txt) |
| glad v2.0.8 | OpenGL loader | MIT for the glad code, Apache-2.0 for the Khronos specifications | [text](licenses/third-party/glad-v2.0.8_LICENSE.txt) |
| libdisplaydevice v2026.1008.124543 | Display control | MIT | [text](licenses/third-party/libdisplaydevice-v2026.1008.124543_LICENSE.txt) |
| libvirtualhid at 499147a | Virtual input library | Mixed: MIT for the cross-platform library, plus a HIDMaestro MIT notice; the Windows UMDF driver, the Windows and macOS brokers and their packages are under the LizardByte Source-Available License 1.0, which is not an open-source license | [notice](licenses/third-party/libvirtualhid-499147a_notice.txt), [map](licenses/third-party/libvirtualhid-499147a_license-map.txt), [MIT](licenses/third-party/libvirtualhid-499147a_MIT.txt). [Source-Available License](licenses/third-party/libvirtualhid-499147a_LicenseRef-LizardByte-SAL-1.0.txt), [HIDMaestro MIT](licenses/third-party/libvirtualhid-499147a_HIDMaestro-MIT.txt). Whether a Helios binary contains any of the source-available driver or broker parts was not verified; the web UI describes the Virtual HID Broker as separate optional paid software |
| moonlight-common-c at b4ee1ce | GameStream protocol helpers | GPL-3.0 (same license as Helios) | The repository's `LICENSE.txt` begins with the GNU GPL text. Its submodules `enet` and `nanors` were not checked |
| NVIDIA NVAPI at 51e5aae | NVIDIA API headers and import libraries | MIT (SPDX header in its `License.txt`) | [text](licenses/third-party/nvapi-51e5aae_License.txt) |
| plasma-wayland-protocols v1.23.0 | KDE Wayland protocol XML | Files carry their own headers; the repository ships LGPL-2.1-or-later, MIT, BSD-3-Clause, MIT-CMU and CC0-1.0 texts | [LGPL](licenses/third-party/plasma-wayland-protocols-v1.23.0_LGPL-2.1-or-later.txt), [MIT template](licenses/third-party/plasma-wayland-protocols-MIT.txt). The per-file assignment was not checked |
| Simple-Web-Server at 546895a (LizardByte-infrastructure mirror) | HTTP/HTTPS server | MIT | [text](licenses/third-party/Simple-Web-Server-546895a_LICENSE.txt) |
| TPCircularBuffer at cc52039 | macOS audio ring buffer | zlib-style terms (license section of its README) | [text](licenses/third-party/TPCircularBuffer-cc52039_license-section-of-README.txt) |
| tray v2026.1117.200659 | System tray library | MIT | [text](licenses/third-party/tray-v2026.1117.200659_LICENSE.txt) |
| ViGEmClient at 8d71f67 | Windows gamepad client library | MIT | [text](licenses/third-party/ViGEmClient-8d71f67_LICENSE.txt) |
| wayland-protocols 1.50 (mirror) | Wayland protocol XML | MIT-style, see COPYING | [text](licenses/third-party/wayland-protocols-1.50_COPYING.txt) |
| wlr-protocols at 1106a4a (mirror) | wlroots protocol XML | Each XML file has its own permissive header; the repository has no license file | [example header](licenses/third-party/wlr-protocols-1106a4a_example-copyright-header.txt). Other files were not checked |
| LizardByte build-deps v2026.1207.15500 | Build scripts that produce the FFmpeg binaries | MIT | [text](licenses/third-party/build-deps-v2026.1207.15500_LICENSE.txt) |
| OpenSSL, Opus, and other system libraries | Cryptography, audio, platform support, linked from the build machine | Their own licenses (for example OpenSSL 3 is Apache-2.0, Opus is BSD-3-Clause) | Not verified for your build machine |

### FFmpeg and its codec libraries (GPL build)

Helios links the prebuilt static FFmpeg libraries that `cmake/dependencies/ffmpeg.cmake` takes from the
LizardByte build-deps release above. Evidence read from that release's `cmake/ffmpeg/ffmpeg.cmake` and
`CMakeLists.txt`:

- FFmpeg tag `n9.1` is configured with `--enable-gpl` whenever `BUILD_FFMPEG_ENCODERS` is on (the default), and
  that release then installs `COPYING.GPLv2` next to `COPYING.LGPLv2.1`. No `--enable-version3` or
  `--enable-nonfree` appears in the configure options.
- `libx264` and `libx265` are enabled by default (`BUILD_FFMPEG_X264`, `BUILD_FFMPEG_X265` are `ON`), and
  Helios's CMake links `libx264.a` and `libx265.a` when they are present. Both are GPL projects.
- Other libraries enabled by default there: dav1d, Opus, SVT-AV1, libva, libvpl, AMF headers and the NVIDIA
  codec headers, each under its own license.

Conclusion for a binary built with these libraries: the FFmpeg part is distributed under the GPL (version 2 or
later), not the LGPL, and the whole program is distributed under GPL-3.0. This works only if every GPL
component is "version 2 or later" (or version 3). That holds for FFmpeg's GPL configuration as stated in its
documentation, but **was not verified here for x264 and x265 at the versions pinned by build-deps, nor was the
license of each of the other libraries read.** FFmpeg's own LICENSE.md was also not read. A release you
distribute may be built differently (for example with `FFMPEG_PREPARED_BINARIES` pointing to another FFmpeg).
Check the `share/licenses` folder of the FFmpeg bundle you actually link, and the codec patent situation
(see [docs/legal.md](docs/legal.md)), before you distribute a binary.

### Qt

The system tray (`SUNSHINE_ENABLE_TRAY`, on by default) uses Qt 6 (Widgets and Svg). `cmake/dependencies/common.cmake`
calls `find_package(Qt6 REQUIRED COMPONENTS Widgets Svg)`, and on Windows `SUNSHINE_USE_STATIC_QT` is on by default,
so a Windows binary links Qt statically. This repository contains no Qt or QML source files. Qt is offered by The Qt
Company under the LGPL-3.0, the GPL-2.0/3.0, and a commercial license, depending on the module; this was **not
verified** for the Qt build you use, and static linking has LGPL obligations if you rely on the LGPL option. Helios
is itself GPL-3.0, so you can use Qt under its GPL option, but confirm that for your Qt build and keep Qt's license
texts with a binary. Moonlight clients, including Moonlight Qt, are separate programs that are not part of Helios.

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
