# GameStream host verification

## Windows monitor and endpoint follow-up

On this Windows 11 PC the 2560×1440 primary monitor was displaying Windows LockApp. A temporary borderless topmost fixture had the correct monitor bounds. Windows hit testing showed another process at the center and corners. WGC captured 30 frames and eight distinct images of the owned HWND. Whole-display WGC and DXGI probes did not see the fixture pattern. The encoder's pattern gate forwarded zero monitor frames. On the final build, the fixture fails before opening the monitor source when its window does not cover the visible display. A successful physical-display stream, visual continuity and hardware decode of that stream are pending a normal owner unlock.

The host accepts a local `SUNSHINE_MONITOR_INDEX` for WGC monitor acquisition and `SUNSHINE_AUDIO_ENDPOINT` for shared-mode WASAPI render-endpoint loopback. Both modes require a localhost session. The default remains the launched HWND and process-tree loopback. During the test, the host accepts only frames whose entire image matches the two-color moving fixture before encoding. Endpoint mode checks active render-session ownership before capture and before each packet is forwarded. A second owned renderer on the same endpoint stopped the helper. Reopening the original endpoint after that renderer exited produced 48,000 stereo frames. The helper retries transient endpoint invalidation or timeout using the same endpoint ID. Driver removal and live device invalidation have not been exercised.

All three render endpoints had zero unrelated active sessions before acquisition. On the G435 headset, AMD HDMI and High Definition Audio speakers, each 2-second run produced 96,000 stereo frames, 200 silent-flagged packets and peak zero. The tone renderer's session peak was 0.0500, its clock advanced and the endpoint meter remained zero. Native 48 kHz stereo float capture reproduced the result with conversion disabled. At both 44.1 and 48 kHz renderer rates, the headset loopback also returned 144,000 frames with zero amplitude at 440, 880 and 1300 Hz. In an authenticated run with genuine endpoint capture the pinned Rust client decoded 237,360 stereo frames, all zero. Non-silent endpoint audio through the encoder and client playback remains unverified. The lock state coincided with this behavior; its causal role requires an unlocked comparison.

Window-scoped regression passed on this build with 146 frames and 82 distinct images. Two independent sessions used separate trust and capture processes. During audio or video process loss, the healthy sibling completed 147 video frames and 237,360 stereo PCM frames in each trial. First H.264 writes took 471 and 379 ms. Host restart reaped four descendants and produced 146 frames using saved trust. Focus-loss release, duplicate-release suppression, partial-overlay rejection, the endpoint retry policy, Clippy and the release build passed. Monitor-session target delivery under real foreground changes, concurrent physical display acquisition and user-visible mode transitions remain pending. The fixture changes no display modes or audio settings and stores no machine audio or unvalidated desktop image as evidence.

Local binaries are under `cmake-build-rust/pins/e6e3b0c7`. SHA-256 values:

| Component | SHA-256 |
| --- | --- |
| Windows host | e6e3b0c7a7f20d6c5ac7d1351b57dc697c65746760d57401571390a5a44ac5d7 |
| Render/process capture helper | 8bfcc354a57091dcaf2bc5dd4f560908b38285deab275a4ffa58652c8a2e0717 |
| Frame validator | 41e59e6ed89d35df95cc544de31f74bb1613a194f0b3fa3dcc612a973b0f82de |
| Owned renderer | c7403a189612ee856d13cbfff6098951b36e8d644dc17bbb7dc4d34a3eecb17a |
| Windows Rust client | c23f15c501839ac613fb1028d4e970503975e22e91b2ce08a0e909583c7f19c8 |

From host-rust under the UCRT64 environment, use the client and FFmpeg paths in the baseline commands below. Select the exact ID of a clean **render** endpoint from the first command. The endpoint test holds raw samples only in memory and reports spectral/count evidence. The wire fixture automatically pairs over localhost and destroys the temporary profile and capture files.

```sh
build=cmake-build-rust/pins/e6e3b0c7
"$build/process-audio.exe" --endpoints
python tests/endpoint.py "$build" "$ENDPOINT_ID"
python tests/rust_wire.py --client "$client" --ffmpeg "$ffmpeg" --build "$build" --monitor-pattern --endpoint "$ENDPOINT_ID"
```

On 2026-12-11 a stock Windows Moonlight client paired with the Ubuntu Rust host, displayed its moving window and decoded its private PulseAudio tone. A Windows Rust host delivered hardware-encoded moving video and authenticated input to its selected HWND. Its process-loopback capture delivered silence. A separate Windows test copied the owned renderer's samples into the encoder and verified the decoded tone across the authenticated transport.

## Builds and native dependencies

SHA-256 values identify the binaries actually used. Local artifacts are under `host-rust/cmake-build-rust/pins`.

| Artifact | SHA-256 |
| --- | --- |
| Windows host, pins/audio-diagnostics | 8bebdcff0a2dfcea097422297e754cf1ee9d83455935b537b7b2461d2e93494c |
| Windows process-audio, final diagnostic | c1ac260e2f10a60b3c64b01db912fafaabd0061606eb513ddce5e775847ef140 |
| Windows tone example, final diagnostic | 3ad748d9aa9658b481c3f05b8f7b4dd1991e3ae2b732514a0daa70b7f7dce887 |
| Windows standalone WGC helper | e6a1e984935f6520ce7f7c94540ac708978c32a1c6f6508a70566ef647ce6dd6 |
| Ubuntu host, final Rust client run, pins/08407413 | 08407413e5ec633fb969aff2703ee0790f0bbf7845ba09e99249790fe71be2fc |
| Ubuntu host, independent stock Moonlight run | adf7e6bbe24edfbaa82e19ba54849013b55b5c3ec64a54ce04d8bbdfc1aded93 |
| Portable stock Moonlight.exe | c178c48f8979c50338fe1b5a4fcd1d3d199e812222e311436bc1c54eceef33c7 |
| Rust Windows client, original interop run | d22cf7840ff490487ece2ff20dcbae10da6f0fb56661a4d5ef91079df80091a3 |
| Rust Windows client, final wire verification | c23f15c501839ac613fb1028d4e970503975e22e91b2ce08a0e909583c7f19c8 |

Windows 11 25H2 build 26200.9818 used Rust 1.100.1 x86_64-pc-windows-gnu, MSYS2 UCRT64 OpenSSL 3.6.5, wasapi 0.28, FFmpeg build 946fcce, native libopus and h264_amf or libx264. D3D11 adapter 0 was AMD Radeon RX 7900 XTX, PCI 1002:744c, Windows driver 32.0.32029.2010. The Linux target was Ubuntu 24.04.5 x86_64, Xvfb, private PulseAudio 16.1, FFmpeg 6.1.1 and software libx264. The Ubuntu binary was built in WSL with Rust 1.100.0, an explicit cargo --ignore-rust-version override, and statically linked Ubuntu OpenSSL 3.0.13. First-party host and native helpers are Rust. Python orchestrates fixtures. Both platforms use rusty_enet 0.4.1.

## Measured behavior

| Path | Observation |
| --- | --- |
| PIN and TLS | Both peers completed the four GameStream v7 PIN stages and pinned TLS pairchallenge. Fresh processes listed Desktop ID 1. Two independently enrolled certificates remained usable after a host restart. The operator supplied the PIN through private stdin. |
| Launch and transport | mTLS launch of a locally selected executable, encrypted OPTIONS, DESCRIBE, three SETUPs, ANNOUNCE and PLAY, followed by owner-scoped cancel. Stock negotiated 640×360, 30 fps, 800 kbit/s, 1360-byte packets, stereo 10 ms Opus and encryption flags 7. |
| Ubuntu to stock Windows client | Independent operator reached the actual SDL stream window. Its center pixel took 22 distinct values in 25 WGC samples of the animation. The client's private SDL disk renderer recorded 282240 stereo frames and 48 tone-dominant 100 ms bins. Amplitude was 0.06251 at 440 Hz and 0.0000015 at 880 Hz. Physical speaker audibility was not measured. |
| Ubuntu to Rust Windows client | Independent run decoded 148 video frames, 139 distinct, and 153840 stereo PCM frames. 440 Hz amplitude was 2044 versus 0.4 at 880 Hz on the signed 16-bit scale. Private monitor mute/unmute produced eleven silent 100 ms bins between tone periods while 146 video frames completed. |
| Windows capture and input | Both h264_amf and libx264 produced 30 distinct decoded frames from 30 WGC samples. Final wire run decoded 145 frames, 105 distinct, through a 320×180 to 480×270 source resize. The independent Rust GUI test delivered key down, motion, left press, key up and left release to the observed HWND. A key sent after selection ended produced no target event. That run decoded 190 frames and rendered 330960 stereo PCM frames. |
| Windows process loopback | An active shared-mode render endpoint advanced its clock from 0 to 176696 at 384000 units/s, with session peak 0.0500. Renderer PID 6968 and capture PID 28668 both ran in interactive session 1. INCLUDE_TREE targeting 6968 returned 200 packets, 96000 stereo frames, peak 0.0 and zero silent, discontinuity or timestamp flags. Equivalent tests with a second capture implementation, render/capture order reversed, three active render endpoints, PCM16 conversion and a WinMM renderer found no tone. No second interactive Windows session or assigned guest was available. |
| Windows direct renderer sample feed | An explicit test-only copy of the renderer's submitted samples fed the normal Windows encoder and authenticated transport. The peer decoded 237360 stereo frames, peak 1659, with 440 Hz amplitude 820.8 versus 0.0 at 880 Hz. This measurement excludes device loopback. |
| Simultaneous sessions and restart | Two client certificates launched independent windows. Killing the owned capture or audio producer stopped the affected stream; its sibling finished 146 video frames and 237360 stereo PCM frames in each run. First client H.264 writes arrived after 427 and 522 ms respectively. Abrupt host exit reclaimed four descendants and a restarted host streamed 146 frames using saved trust. Those timings include launch and buffering. |
| Backpressure | A deterministic WouldBlock injection verified the encrypted sender drops stale datagrams and advances sequence and crypto counters. The test decrypts the subsequent packets. Fragment-loss and next-frame recovery are covered locally. On the final Ubuntu host pin, an independent operator suppressed exactly 300 LAN UDP send calls in each of four controlled sessions. All three sockets resumed and the sibling stayed live in each run. |

See [Windows stream](evidence/stream-windows.log), [process loopback](evidence/windows-process-audio.log), [direct renderer feed](evidence/windows-render-tap.log), [two-peer fault runs](evidence/stream-faults.log) and [earlier pairing evidence](PAIRING.md).

## Baseline commands

From host-rust, use the MSYS2 UCRT64 environment in REPORT.ko.md. The existing Windows paths on this machine are shown below. Use a newly created private profile for each independent operator. The harness handles approval using a private pipe. Production host usage is `sunshine-host PROFILE BASE EXECUTABLE [ARG...]`.

```sh
bash verify.sh
client=D:/moonlight-item93/native-auth-target/release/moonlight-workspace.exe
ffmpeg=C:/Projects/Workspaces/Display/.build-tools/sunshine-ffmpeg/ffmpeg/bin/ffmpeg.exe
build=cmake-build-rust/pins/audio-diagnostics
python tests/rust_wire.py --client "$client" --ffmpeg "$ffmpeg" --build "$build"
python tests/rust_wire.py --client "$client" --ffmpeg "$ffmpeg" --build "$build" --render-tap
python tests/window_media.py --ffmpeg "$ffmpeg" --build "$build"
```

The last command checks the real process-loopback tone and exits unsuccessfully on this Windows endpoint. For the minimal reproduction, start `examples/tone.exe`, read its PID, then run `process-audio.exe PID 2` with stdout redirected to a binary file. The output is 48 kHz stereo little-endian float PCM. The bounded capture prints packet statistics on stderr.

For the approved Ubuntu host, create a new private directory with mktemp -d in the existing SSH session and use its returned path as REMOTE_DIR. Copy the pinned Ubuntu sunshine-host binary, tests/private_linux.py and the saved fixture-libraries.tar.gz into it. Extract the archive there, preserving symlinks, and ensure sunshine-host is executable. The miniPC needs its user-space Xvfb, xauth, dbus-run-session, libX11 and Python 3. The archive contains only the extracted media and audio usr trees. Its SHA-256 is a6d27db81e49432db759145934496a16fd43f00f760e0b690815dc082bbcca07. The temporary miniPC directory, profiles, private display, and WSL build directory were removed after the independent fixture operator released the slot. Once the operator has reserved the display and port, run the following Windows command. The script opens the existing SSH session, starts private Xvfb :172, private Pulse sink owned, and the host on base port 49589 for the SSH peer. It checks actual decoded tone on completion.

```sh
MSYS2_ARG_CONV_EXCL='*' python tests/rust_wire.py --client "$client" --ffmpeg "$ffmpeg" --build "$build" --ssh-fixture 192.168.0.11 "$REMOTE_DIR"
```

## Limits

The Windows input path delivers messages to a PID-checked window. Desktop-wide DXGI capture and system input injection require a separate consented Windows desktop. The Windows Rust GUI also sent authenticated remote input to the private Linux X window. Its event log recorded [2, 6, 4, 3, 5] for key down, motion, button down, key up and button up, while the client decoded 138 video frames and rendered 150240 stereo PCM frames. tests/selected_input.py reproduces this using the pinned client, approved machine, private remote package directory and absolute local FFmpeg path. Only H.264 SDR and stereo Opus at 48 kHz with 5 or 10 ms packet duration were exercised. Windows hardware verification covers AMD AMF on the named adapter. Parity shards, other codecs, HDR, other GPU vendors, end-to-end display latency and broad WAN performance remain unverified or unimplemented. The sender stops before audio sequence/IV reuse at 65536 packets. The scoped implementation supports limited buttons/keys and the private Linux target's 320×180 geometry. Concurrent-session cancel is owner-certificate scoped.

Windows and Linux unit suites passed; Windows formatting, Clippy with warnings denied, and release builds passed. Linux unit-only instrumentation covered 48.15% of source lines. Windows GNU lacked profiler_builtins. The integration results above are additional measurements outside that percentage. [Linux coverage](evidence/linux-unit-coverage.log)
