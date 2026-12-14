# Item 105 browser acceptance inventory

Baseline: `src_assets/common/assets/web/router.js` and its imported Vue components in this checkout. The connection-workbench report and screenshots under `~/orca/artifacts/connection-workbench` document the customized keyboard and responsive flows. Vue fixture evidence does not verify Rust behavior.

| Surface | Actions and source | Rust acceptance evidence |
|---|---|---|
| Navigation | Navbar, NavbarSimple, ThemeToggle, ResourceCard: app navigation, theme choice, resources, legacy redirects | See Windows workflow results and control trace below |
| Welcome, Password, Logout | Create first account, authenticate, rotate credentials, end session | See Windows workflow results and control trace below |
| Home | Show installed version, fatal startup logs, missing permissions and pairing instructions | See Windows workflow results and control trace below |
| PIN | List pending device and address, select explicitly, submit PIN, cancel, expire and retry | See Windows workflow results and control trace below |
| Applications | Apps.vue: search, add/edit/delete, output, executable, arguments, prep/undo, detached commands, elevation, working folder, exit behavior, covers upload/search, file browser | See Windows workflow results and control trace below |
| Settings | Config.vue: search by key/label, focus matching editor, validate, persist, restore and apply/restart | See Windows workflow results and control trace below |
| General, Files, Network, Inputs | configs/tabs: platform-filtered options and virtual key picker | See Windows workflow results and control trace below |
| Audio/Video, Session Hosting, Advanced | Audio and display selection, adapter detection, X11 options, modes and display-device settings | See Windows workflow results and control trace below |
| Encoders | Software, NVENC, AMF, Quick Sync, VAAPI, VideoToolbox and Vulkan configurations with runtime platform gating | See Windows workflow results and control trace below |
| Troubleshooting | Config, searchable logs, permissions/request, close app, restart, paired client list/update/unpair/unpair all, portal and display persistence reset, virtual input status and license | See Windows workflow results and control trace below |
| Local operator | Host readiness after restart, hostname rollback, legacy import preview, scoped file grants tied to a playing session | See Windows workflow results and control trace below |
| Distribution | Normal install, browser-first launch, isolated upgrade/rollback, 390px/desktop, focus and authentication checks | See Windows workflow results and control trace below |

Platform evidence must identify the host OS and actual hardware/backend. Actions affecting OS policy require isolated environments. A row is open until its backing behavior and user journey have been exercised.

## Windows loopback results

The Rust implementation uses HTML forms rendered in the host. The Windows wrapper opens the private first-run file or the ready management URL. The manual browser handoff is enabled by `SUNSHINE_BROWSER_URL_ONLY=1` with stdout redirected. The URL uses a per-profile `.localhost` hostname and port B+1. Ordinary protocol traffic uses loopback B, B−5 and B+21. Browser requests must have the expected Host; writes require the same Origin. Only the private setup-file exchange accepts a file origin. A random single-generation setup capability, salted PBKDF2 verifier, 30-minute server session, host-only HttpOnly/Secure/Strict cookies, and invalidation on logout, password change and restart protect management. Store the profile in the user's private directory.

| Workflow | Evidence | Remaining |
|---|---|---|
| Setup, sign in, navigation, sign out | Headless Edge on a new real loopback host, using a new private profile. Anonymous settings change rejected before login and after logout. | Cross-browser and platform coverage |
| Enrollment | Two live requests, keyboard target selection, PIN field bound to the selected ID, stale denial, full Rust Moonlight enrollment, stored certificate | Empty-queue watch and explicit device selection are covered in RC.9 below. |
| Device management | Paired client successfully listed apps, disable denied access, enable restored it and unpair revoked access | RC.9 covers current and stale bulk confirmations below. |
| Applications | Add, edit, remove, stale editor denial, authenticated client list, and capture from the added app ID. Executable, arguments and working directory are backed by the launch catalog. | The custom legacy cover search returns no online results. Elevation and Linux process-group exit remain open. Windows lifecycle results appear under RC.5. |
| Settings | Search key and focus editor, persisted hostname, explicit restart followed by fresh sign-in and active hostname check. Software preset save/restore; keyboard and mouse preferences are consumed after control-message authentication. | See per-key inventory below |
| Diagnostics and lifecycle | Observed bound ports, FFmpeg file check, filtered host events, ready-generation and shutdown routes | Full legacy logs and OS-level actions. The platform recovery contract lists unavailable actions and reasons. |
| File grants | A real paired client played a synthetic owned window. The browser granted a destination to its session and the same alias was rejected after playback ended. | Cross-platform browser verification |
| Packaging | Independent verifier passed preview Chromium and RC.2 normal installation and rollback. | Independent RC.3 installer/launch/rollback pending |

The attached browser fixture is `tests/web.cjs`. It takes the host executable and optional screenshot directory. Set PLAYWRIGHT_CORE and BROWSER_EXE for a local browser. The protocol and live-grant checks require SUNSHINE_TEST_CLIENT, SUNSHINE_TEST_PYTHON, SUNSHINE_FFMPEG and the matching capture helpers beside the host. The fixture selects four free loopback ports and removes its temporary profiles. Screenshots use synthetic device names and are captured before any PIN is entered.

## RC.9 legacy option inventory

[Per-control editor, configuration parser, consumer and verification status](WEB-CONTROL-TRACE.md).

Source: `src_assets/common/assets/web/configs/config_tabs.json`. The rows below identify each legacy key. A working key here describes the implemented host behavior; it does not certify every legacy platform variant.

| Group | Keys backed by Rust browser edits | Outstanding legacy keys |
|---|---|---|
| general | `sunshine_name`, `global_prep_cmd`, `min_log_level`, `locale` | `session_host_prelogin`, `session_host_poll_ms`, `session_host_retry_ms`, `session_host_stop_ms`, `session_host_seat`, `notify_pre_releases`, `system_tray` |
| input | `keyboard`, `mouse`, `keybindings`, `key_repeat_delay`, `key_repeat_frequency`, `key_rightalt_to_key_win`, `high_resolution_scrolling`, `always_send_scancodes` | `controller`, `gamepad_driver`, `gamepad`, `ds4_back_as_touchpad_click`, `motion_as_ds4`, `touchpad_as_ds4`, `virtualhid_randomize_mac`, `back_button_timeout`, `native_pen_touch` |
| av | `max_bitrate`, `stream_audio`, `adapter_name`, `minimum_fps_target` | `audio_sink`, `virtual_sink`, `install_steam_audio_drivers`, `external_audio`, `output_name`, `dd_configuration_option`, `dd_resolution_option`, `dd_manual_resolution`, `dd_refresh_rate_option`, `dd_manual_refresh_rate`, `dd_hdr_option`, `dd_wa_hdr_toggle_delay`, `dd_config_revert_delay`, `dd_config_revert_on_disconnect`, `dd_mode_remapping` |
| network | `ping_timeout`, `packetsize`, `external_ip`, `address_family`, `bind_address`, `port` | `upnp`, `origin_web_ui_allowed`, `csrf_allowed_origins`, `lan_encryption_mode`, `wan_encryption_mode` |
| files | `file_apps`, `log_path`, `credentials_file`, `cert`, `pkey`, `file_state` | — |
| advanced | `min_threads`, `encoder`, `fec_percentage`, `qp`, `hevc_mode`, `av1_mode`, `capture` | `fp16_sdr_gamma_encoded` |
| nv | — | `nvenc_preset`, `nvenc_twopass`, `nvenc_spatial_aq`, `nvenc_vbv_increase`, `nvenc_realtime_hags`, `nvenc_split_encode`, `nvenc_latency_over_power`, `nvenc_opengl_vulkan_on_dxgi`, `nvenc_h264_cavlc` |
| qsv | — | `qsv_preset`, `qsv_coder`, `qsv_slow_hevc` |
| amd | `amd_usage`, `amd_rc`, `amd_enforce_hrd`, `amd_max_au_size`, `amd_quality`, `amd_preanalysis`, `amd_vbaq`, `amd_coder` | — |
| vt | — | `vt_coder`, `vt_software`, `vt_realtime` |
| vaapi | — | `vaapi_blbrc`, `vaapi_quality`, `vaapi_rc`, `vaapi_strict_rc_buffer` |
| vulkan | — | `vk_tune`, `vk_rc_mode`, `vk_quality` |
| sw | `sw_preset`, `sw_tune` | — |

## Candidate 0.1.0-web-rc.2

The staged Windows payload is at `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.2/payload`.

| SHA-256 | File |
|---|---|
| D7C76C69E508570DE07B6C653D3F552A6B6287B3CEA52E160220919261E9DD4F | Sunshine-Operator.exe |
| B7113EB2584930F50F5A77E17C0789E30996B69AF3DD3707A6840F9005EE7693 | sunshine-host.exe |
| 909E1886DA3340A484E54C3F84FA5A4B7CC023FCAA5716608BC65C3DD6E7F657 | SHA256SUMS, adjacent to payload |

Windows now exposes 19 of the 104 configured baseline keys as working controls. The browser can look up the remaining 85 by key, label or group. Each unavailable group explains the missing backend. Settings saved by the preceding preview load with defaults for the new keys.

The release host was run twice with separate disposable profiles, once with software H.264 and once with Windows AMD AMF. Each run saved the encoder, bitrate ceiling, packet size, ping timeout, input mapping and thread settings through the browser, restarted, paired a Rust client and captured a stream from an owned fixture window. The AMF run explicitly selected the speed preset. The encoder diagnostics identified the selected backend. A PNG appeared in the authenticated application list, the fixture output reached the selected file, two preparation steps completed in order and their cleanup steps ran in reverse. A deleted application was restored from the preceding catalog. Capture and settings readback do not quantify network timeout timing, encoder quality or individual hardware option effects.

The platform recovery panel uses read-only descriptions. The platform contract tests use Windows, Linux and macOS identifiers without calling OS recovery APIs. A real browser verified the portal explanation and the server rejected its unavailable action. Windows virtual-input drivers, display reset, service permissions, NVIDIA/Intel encoders, Linux portal/VAAPI and macOS/VideoToolbox require real platform backends and authorized integration environments. No services, drivers, permissions, displays or remote machines were changed. The independent verifier subsequently confirmed RC.2 installation and rollback.

## Candidate 0.1.0-web-rc.3

Windows exposes 28 of the 104 baseline configuration keys. The 76 remaining keys are displayed with reasons. The per-control trace distinguishes tested runtime effects from settings that reached a backend without individual measurement. RC.3 is an incremental verification candidate.

| Advanced application control | Rust result and evidence |
|---|---|
| Search, create, edit, delete, restore | Browser edited a disposable host and the paired client listed and launched the new application. |
| Program, arguments, directory, output and local cover | Owned fixture process, output and authenticated PNG covered. The browser picked a local PNG while preserving the unsaved application draft. Program and directory use the same picker. Windows browse accepts local fixed/removable volumes. Linux browsing remains profile-scoped and unverified on Linux. |
| Global preparation, application preparation, cleanup and exclusion | Real paired launch wrote GABbag around capture. Excluding global steps is implemented. Separate browser launch with exclusion remains unverified. |
| Detached companion commands | A companion wrote a marker during real application launch. Host owns the companion until exit or host shutdown. Up to four direct non-elevated commands. |
| Elevation for preparation and main launch | Unsupported. Needs a separately authorized privilege boundary and disposable system fixture. |
| Automatic detach, wait for all children, graceful exit timeout | Unsupported. Legacy behavior in src/process.cpp lines 70, 324 and 330 requires child-group ownership, window selection after launcher exit and verified group shutdown. |
| Cover upload and online cover search | Unsupported. Local PNG selection is available. Online search requires an approved external data source. |

Legacy application form provenance is src_assets/common/assets/web/Apps.vue (preparation, detached commands, working directory, lifecycle options and cover selection) and src/process.cpp lines 725–825 (catalog parsing). Rust paths are src/app_editor.rs, src/catalog.rs, src/launch.rs and src/preparation.rs.

Both software H.264 and AMD AMF captured an isolated Windows fixture through the paired protocol. With audio disabled, the host produced H.264 and zero decoded audio bytes. The file-mode reference client intentionally returns a nonzero result when one track is absent. Log filtering, a profile-selected catalog, discovery XML, application restore and generation changes were observed across restarts. Keyboard repeat delay and frequency were saved in the browser and read back after restart. Deterministic tests verified repeat timing, supersession, release, and right Alt mapping precedence. Physical key timing and OS shortcut effects remain unmeasured.

Staging directory: `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.3`. It contains 390px and 1280px synthetic PIN screenshots. The management launcher and port contract are unchanged. Independent RC.3 installer verification is pending.

| Artifact | SHA-256 |
|---|---|
| payload/Sunshine-Operator.exe | E4EB63B83F6E6335F68D5FC23B7405223FE3E99772013ED0C5BFB66B4C9D4782 |
| payload/sunshine-host.exe | 84878CF2C30A2786C6F2D3A59EE160C002F4834251F789B522349F1CA9C6AE79 |
| SHA256SUMS | 832407CDD69CCB041BD3807A61DBB53B909F3CD81929F75FDDA91D15EC96DB0C |

## Candidate 0.1.0-web-rc.4

RC.4 backs **35 of 104** baseline settings on Windows. The remaining 69 are listed with their subsystem and implementation or fixture requirements in [the control trace](WEB-CONTROL-TRACE.md). The installer verifier for RC.3 was active at dispatch. RC.4 requires its own independent installer verification.

| Subsystem | Isolated verification and limits |
|---|---|
| Host identity and browser authentication | The browser selected a pre-provisioned private account verifier and separately selected a matching PEM certificate/private key. Mismatched PEM selection failed before save. The TLS listener presented the expected SHA-256 certificate fingerprint after restart. Browser login switched usernames and returned to the prior account after restoring its file selection. Scheme and path support are restricted to private profile files. |
| Device state | The authenticated browser selected a separate .devices.json file. Real pairing populated it. Selecting an empty store denied the paired client's app-list access. Restore and restart re-enabled access. The selected store retains the profile host identifier and tracks enabled and disabled certificates atomically. Original PEM stores remain available. |
| Video transport | Rust generated GameStream Cauchy recovery shards over GF(256), encrypted each with its own counter and emitted recovery packets during paired capture at 20%. Isolated unit tests checked the nanors matrix and single-byte reconstruction. The Rust file-mode client consumes data shards and skips parity. Network-loss repair on a stock client remains unverified. The managed transport handles a requested minimum of zero to two parity packets with FEC enabled. |
| Encoder | Software H.264 and AMD AMF both passed paired capture. The AMF run selected CQP with I/P quantizer 32 through the browser. The packaged encoder supports both options. Quantizer impact on image quality was not measured. Synthetic input to the same FFmpeg produced real AMD output, while QSV failed to create an MFX session (-9) and NVENC could not load nvEncodeAPI64.dll. |
| Application management | The browser uploaded a PNG into the private profile, removed the original source and decoded the saved image through the authenticated route. Upload rejects unauthenticated and cross-origin mutations and uses the application catalog revision. The 390px and 1280px browser checks verified upload keyboard focus and horizontal fit. An additional paired launch excluded global prep and cleanup while retaining the application-specific steps. |
| Input | Fine wheel mode passed a negative 37-unit horizontal delta to a test-owned Win32 message-only window. Coarse mode accumulated vertical movement into a 120-unit notch independently of horizontal movement. Browser save and restart readback passed. Physical wheel hardware and end-to-end gesture timing remain open. |

Unimplemented application flows include online cover search, elevation, automatic detachment of launcher processes, waiting for descendant processes and a graceful process-group exit timeout. Pending portable work includes locale rendering, minimum-frame scheduling, coded input delivery and remaining network configuration. Host-wide listen policy, driver installation, session hosting and display recovery require separately scoped backends and authorized disposable fixtures. Tests used only synthetic files, browser profiles, local video frames and loopback ports. Screenshot filenames are apps-390.png, apps-1280.png, pin-390.png and pin-1280.png.

Staging directory is `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.4`. Use the payload subdirectory with the same browser-first launcher and free loopback port group as RC.3.

| Artifact | SHA-256 |
|---|---|
| payload/Sunshine-Operator.exe | 163D5D992B7D0533E63564ADBF95C805AF1635055D36740571C7857E544766EE |
| payload/sunshine-host.exe | 6CB64BFE8065A2EC402366D3275A9E5C6E643E2876871615F79A0EAD8273CDE2 |
| SHA256SUMS | 714CEC9D3EEB199BEFB54D4E78AFEB3C7A7B090AEA4C8E66552E8CCC37431A64 |

## Candidate 0.1.0-web-rc.5

**38 of 104 baseline settings** have a Rust-backed control on Windows. The current control trace identifies the remaining 66. RC.5 also restores three Windows application lifecycle controls and adds local catalog cover reuse. Independent RC.4 installer verification was underway at dispatch. RC.5 installation and rollback require separate verification.

| Workflow | Evidence | Boundary |
|---|---|---|
| Wait for all application processes | A browser-defined Python launcher started a separate window process and exited with code 7. The paired client listed the application and captured the descendant's window and audio. | An unnamed Windows job owns the launcher and its descendants. Its trusted gate starts the configured executable only after the job assignment. The host checks and pins the selected window owner. |
| Automatic launcher handoff | With wait-all disabled, another paired launch continued after a successful, short-lived launcher exited, and produced video from its descendant. | The five-second interval is measured by the launcher gate. Only windows of surviving job members are eligible. Handoff to an independently running application remains unavailable. |
| Graceful exit and timeout | A cooperative window recorded its close request. A second window recorded the request and deliberately ignored it. The test verified the second process exited after the two-second grace period, before cleanup completed. | A bounded worker handles close and preparation cleanup. The host waits for cleanup before accepting a new launch. Windows supports 0–30 seconds. Linux process-group behavior remains unverified and those controls are withheld there. |
| Local catalog covers | The browser uploaded a PNG, removed its source file, assigned the saved cover to another application, decoded it from the new application route and removed it. A stale removal returned 409. | Uploaded content is profile-scoped and versioned with the application catalog. The baseline Apps.vue searchCovers function at line 615 returns an empty array. Online lookup has no functioning source in this checkout. |
| Capture adapter and minimum cadence | The browser selected a DXGI hardware adapter. The Rust host resolved the selected name to a D3D11 device index and logged it during real paired capture. The browser set 12 fps and a separate raw-pipe fixture verified byte-identical repeats with one supplied frame, elapsed cadence and EOF. | Applies to Windows.Graphics.Capture of an owned window. The positive minimum does not apply to monitor fixtures. No monitor, adapter policy, display mode or driver was changed. |
| Keyboard scan codes | The browser saved, restarted and restored the native scan-code setting. A Win32 message-only window received an extended scan code for keypad divide when enabled and no scan-code bits when disabled. | The selected keyboard layout determines availability. Some virtual keys have no mapping. Physical hardware and virtual HID remain unverified. |

New Windows application drafts use the legacy defaults of wait-all enabled, automatic handoff enabled, and a five-second graceful-exit timeout. Existing catalog rows without lifetime fields retain the preceding immediate-exit behavior. Existing profile and account formats remain compatible.

The software H.264 and staged AMD AMF browser suites exercised enrollment, two pending PINs, stale denial, scoped grants, device revocation, configuration restart and restore, 390px and desktop layout and keyboard focus. Screenshots are in the stage directory. Platform and hardware requirements for the other rows remain in [the per-setting trace](WEB-CONTROL-TRACE.md). Process-group selection of a replacement window after active capture has already started, production installer behavior, Linux/macOS lifecycle and elevated execution remain unverified.

Stage directory is `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.5`. The payload uses the existing browser-first launcher and loopback port group.

| Artifact | SHA-256 |
|---|---|
| payload/Sunshine-Operator.exe | D9EAC2AA94961D4082F9C174ECBAF43D14A9DBDC9958FC3013CC8B9CD5AE8885 |
| payload/sunshine-host.exe | 051E0D17B4E2155C4D38D423E8FF6836E9DCEF35479B1532E65ECD4EA94FB94E |
| SHA256SUMS | 6CD7492E01038F7BBDB7E6CA1462121E1230764C47418E811F593039AECB3BCE |

## Candidate 0.1.0-web-rc.6

**41 of 104 baseline settings** have a Rust-backed Windows browser control. RC.6 adds three settings for the protocol listeners. The per-control trace records the 63 outstanding rows.

The isolated browser changed the streaming base port, selected 127.0.0.2, and switched between IPv4 and dual-family loopback. A fixture occupied the requested discovery port. Restart returned a conflict, the previous generation still answered discovery and the management browser stayed reachable. After releasing that socket, the host switched all three protocol listeners and reported the new endpoint. Dual-family discovery answered on both IPv4 and IPv6. Restoring the prior configuration closed the IPv6 listener. The paired Rust client used the changed IPv4 ports for application listing and capture. Management continued to use the original launcher base plus one throughout.

The staged AMD AMF browser suite passed enrollment, application listing and capture, grant expiry, session restart, two pending PIN requests, stale denial, keyboard focus, and responsive layout. The stage includes the Apps and PIN screenshots at 390 and 1280 pixels. The software H.264 browser suite passed against the listener implementation. Cargo tests and Clippy passed. One pre-existing window-station test is ignored by the default test invocation.

IPv6 discovery has real socket evidence. Stock-client IPv6 pairing, RTSP and media still need verification. A cold launch with an occupied saved endpoint can still fail before management starts. The controls accept only loopback addresses in this deployment.

The next portable codec rows are `hevc_mode` and `av1_mode`. Both need codec-specific access-unit reconstruction and a paired file capture decoded as the negotiated format before publication. Other fixture-independent work includes browser locale selection and translated views. The remaining session-hosting, display, audio-driver, virtual input, and vendor encoder rows and their platform requirements are listed in [the control trace](WEB-CONTROL-TRACE.md). No settings beyond the three listener controls were added to the implemented count.

Staged payload: `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.6/payload`. The adjacent SHA256SUMS covers 17 files. Independent installer and rollback checks are pending for this candidate.

| Artifact | SHA-256 |
|---|---|
| payload/Sunshine-Operator.exe | 6ADF5BD4952DC450D55AC58EC013A7E834DD283C50164587CA561021CF9E9B47 |
| payload/sunshine-host.exe | F0BC4EB24708EC23349FE8261DDF3333DC481264608EFF4D1CC9D35390339F63 |
| SHA256SUMS | 649F3C396CA3B45F92A5C7B70E0FE403036CD5F10993BE5E19D15086B598F0DC |

## Candidate 0.1.0-web-rc.7

**44 of 104 baseline Windows settings have a Rust-backed control.** RC.7 adds the two codec settings and management language. The inventory lists the remaining 60.

| Setting | Real Windows fixture evidence | Scope |
|---|---|---|
| `hevc_mode` | The host produced local RTP before advertising HEVC. The paired client requested format 1, recorded the owned window, and FFmpeg decoded the recording as HEVC. | 8-bit 4:2:0 software x265. HEVC aggregation and fragmentation have Rust regression tests. |
| `av1_mode` | The paired client requested format 2 and the recording decoded as an AV1 low-overhead OBU stream. The host restored the OBU sizes and temporal delimiters omitted by RTP. | 8-bit 4:2:0 software SVT-AV1 with low-delay constant bitrate. Fragment continuity has a Rust regression test. |
| `locale` | Korean labels were used to sign in and open settings. The saved selection survived restart, and restoring the prior settings returned the browser to English. | 22 bundled legacy catalogs. Navigation, sign-in, page titles and selected controls use legacy translations. Some operator-specific content remains English. |

Existing profiles default to H.264 and English. Codec modes 0 (automatic), 1 (disabled) and 2 (8-bit SDR) are accepted. Automatic and software encoder selection can use the software codecs. Explicit AMD selection retains its H.264 backend. Support depends on the configured FFmpeg actually delivering an encoded loopback packet. Diagnostics lists the active formats. Hardware HEVC/AV1, HDR and 4:4:4 remain unavailable.

**Test provenance.** Normal enrollment, application listing and H.264 capture used the existing Rust client. For alternate codecs a disposable client copy used the same authenticated exchange, packet receiver and file writer, with a fixture selector for the ANNOUNCE format. The stock file sink always requests H.264. For reproduction, apply [the file-sink fixture patch](tests/codec-file-sink.patch) using `git apply --unidiff-zero` in a disposable Moonlight source copy, build the client and set `SUNSHINE_TEST_CODEC_CLIENT` alongside the usual `SUNSHINE_TEST_CLIENT`, `SUNSHINE_TEST_PYTHON` and `SUNSHINE_FFMPEG` fixture variables. The selector executable used here had SHA-256 `984BBA0347322E57E1A5546A0E16B76A69199F779CCF943C762FEFBCBDD0E9CE`. Stock interactive-client playback remains unverified for the two formats.

Real session service integration needs a disposable systemd/login seat. Audio routing needs a dedicated sink isolated from owner audio. Display mode, HDR and reset need a disposable display. Virtual controller input needs a provisioned driver. NVENC, QSV, VAAPI and VideoToolbox require matching hardware or OS fixtures, and the staged FFmpeg exposes no Vulkan video encoder. Additional localization and stock-client playback verification are possible without those fixtures. Independent RC.7 installation and rollback remain pending.

The staged browser run verified both codec probes and decoded captures, rejection of an explicit HEVC request after disabling it, and retained access to the paired application list. Settings screenshots at 390 and 1280 pixels show the localized controls and keyboard focus. The browser-first payload is staged at `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.7/payload`. Its sibling `SHA256SUMS` covers 17 verified files.

| Artifact | SHA-256 |
|---|---|
| payload/Sunshine-Operator.exe | 607D2A23E72574684228B70915F54B27F0CC3580D3097B4AD7930195770A2C7B |
| payload/sunshine-host.exe | 4871F91AE4F7B58898C3BF73C02ABDD8BF601BEC19CD24FB20AF71AA3A93D5D6 |
| SHA256SUMS | 31EDBDCBE3186C56C84D17E41155BA50333F2AD0A93575367DDFC56EB1348DB4 |

## Candidate 0.1.0-web-rc.8

**45 of 104 baseline settings have a Rust-backed control verified on the Windows fixture.** The new row is `capture`, verified for the Windows.Graphics.Capture owned-window path. Of the other 59 rows, nine have a Rust configuration, persistence and encoder command implementation awaiting positive vendor-device verification. They remain in the outstanding column.

| Subsystem | Verified result | Outstanding evidence |
|---|---|---|
| Windows capture | The browser selected WGC, restarted the host, and the paired client received the owned application's video. The saved WGC choice uses the application HWND. The Desktop Duplication selector was unavailable in this profile. | `ddx` produces an FFmpeg desktop-duplication graph only for a launcher-designated, pattern-gated monitor. Rust tests verify graph selection and reject window-only or unguarded scopes. An isolated real monitor and full-surface pattern are required for positive acquisition. |
| AMD AMF | The Windows fixture encoded H.264, HEVC and AV1 with AMF. The paired file receiver recorded HEVC and AV1, the captured files decoded with their explicit FFmpeg demuxers, and diagnostics identified the active encoder. | These are 8-bit 4:2:0 SDR streams. End-to-end HDR/10-bit needs a suitable source, color metadata, encoder and display. The file-sink fixture described for RC.7 selected the alternate formats. Stock interactive-client playback remains unverified. |
| NVIDIA NVENC | Rust validation and command tests cover preset, two-pass, spatial AQ, VBV increase, H.264 entropy coder and HEVC/AV1 split encoding. Saved vendor preferences round-trip and roll back in disposable Rust profile tests. | The local FFmpeg could not load `nvEncodeAPI64.dll`. The browser withheld the hardware choices and the host rejected explicit selection. A positive NVIDIA run must verify each option and record its effective stream on a compatible device. |
| Intel Quick Sync | Rust validation and command tests cover preset, H.264 entropy coder and the alternate HEVC low-power setting. The host attempts the slower HEVC path only if enabled and the first probe fails. | Creating an Intel MFX session returned -9 on this fixture. Positive encode, fallback selection and paired playback need a compatible Intel device. |
| Service recovery | With a protocol port occupied before cold launch, authenticated management remained available. Home and Diagnostics reported streaming offline. Restart failed while the port was occupied. After release, the same browser restarted the host and verified discovery. | An occupied management port still prevents that management endpoint from starting. |
| Operator translations | Korean search located an active codec control and an unavailable vendor setting. The browser opened the translated application editor and edited its name field. English restoration, focus and responsive rendering were exercised. | The PIN empty state, request selection and cancellation can use existing catalog messages. Unmapped operator descriptions remain English. |

Positive driver, managed login session, dedicated audio sink, display reconfiguration, portal, macOS and Linux verification still require their corresponding disposable fixtures. Driver-wide NVENC policy flags have no backend here. This release does not enable desktop duplication through the ordinary application capture path.

The staged browser suite used the compiled launcher with URL-only delivery and a disposable profile. It completed setup during the cold-start conflict, recovered streaming in the same browser, and the launcher exited with code zero after authenticated shutdown. Enrollment, scoped grants and revocation, stale PIN rejection, keyboard focus and 390/1280-pixel layouts passed. Independent RC.8 installation and rollback remain pending.

Stage directory is `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.8`. The adjacent manifest covers 17 payload files.

| Artifact | SHA-256 |
|---|---|
| payload/Sunshine-Operator.exe | 4328FAFC472BEE643238A37A8FCBC7526B9182B443DA5DF2A8D54C54F2C307D9 |
| payload/sunshine-host.exe | 7E0AA5286769AECCAE2419FA2AF7E0B883A8D49AD24B04B73F5B09EB0C06B68D |
| SHA256SUMS | 5F3964E73879727FDFD2BDBD3EC068234D9BF67F0BA01E1F709F74709F400283 |


## Candidate 0.1.0-web-rc.9

The fixture-verified inventory remains **45 of 104**. Of the 59 outstanding settings, six NVENC and three Quick Sync controls have Rust implementations awaiting positive vendor-device evidence. Two Windows audio settings now have Rust routing and an actual absent-device test. Selecting a real dedicated endpoint still needs a disposable audio fixture. The other 48 keys have no verified working Rust control. Each row identifies the legacy parser, runtime consumer and outstanding dependency in [the control trace](WEB-CONTROL-TRACE.md).

| Workflow | RC.9 evidence | Remaining verification |
|---|---|---|
| Audio routing | The authenticated browser saved an explicitly permitted synthetic endpoint ID, selected external audio and restarted. The real Windows helper queried WASAPI for that ID. Session startup failed. The browser restored the previous route and restarted. The same paired application then produced H.264 video and decoded PCM on the default process route. Unit tests cover an assigned sink taking precedence in normal mode and an explicitly selected sink taking precedence in external mode. | Play an identifiable signal on a dedicated authorized endpoint, measure the received PCM, then introduce unrelated playback and verify isolation. Linux and macOS need separate routing backends and fixtures. |
| Pending enrollment | A browser can watch an empty queue or stop watching. The five-second refresh stops when requests arrive. Two synthetic requests appeared with neither selected. Keyboard selection, explicit confirmation and stale refusal use request IDs. | Long-lived and multi-browser use on other operating systems. |
| Devices | Bulk confirmation carries a digest of the displayed device fingerprints and enabled states. The host checks the digest under the pairing lock. A second device enrolled after the first confirmation was rendered. That confirmation returned 409 and both certificates remained enrolled. A fresh confirmation revoked both clients. | Concurrent enrollment and bulk mutation on other platforms. |
| Legacy Qt compatibility | The local Windows Qt CLI listed Desktop over authenticated TLS with a freshly generated test client certificate loaded through a named disposable trust profile. After browser revocation, the CLI failed to list Desktop. Each invocation used portable settings, a fresh host list containing only the server certificate pin, disabled discovery and an explicit loopback address. | Qt PIN UI, interactive stock playback, HDR/10-bit and loss recovery remain unverified in this run. The distributed client has only the Windows QPA plugin. Its PIN screen displays the PIN, so this fixture exercised the GUI-free list command. An unmodified upstream release still needs its own provenance and isolated tests. |
| Appearance and localization | All 21 named legacy palettes plus automatic and random selection are available. Browser tests applied Dracula from the keyboard, navigated back to Applications, checked persistence across reload, checked a second browser profile, and verified dark/light system preference in automatic mode. The fixture checks 390- and 1280-pixel layouts. Palette labels use the existing product catalog. | Previously unmapped Rust-only messages remain in English. Other browsers and OS contrast modes need separate checks. |

The compatibility fixture uses the local Qt binary at `C:/Projects/Workspaces/Display/dist/Moonlight/Moonlight.exe`, SHA-256 `C178C48F8979C50338FE1B5A4FCD1D3D199E812222E311436BC1C54ECEEF33C7`. Its corresponding source is the customized closed-network Moonlight checkout in `C:/Projects/Workspaces/Display/Moonlight`. To include that check, supply `SUNSHINE_TEST_QT_CLIENT` and `SUNSHINE_TEST_OPENSSL` to the browser fixture. The browser audio test sets `SUNSHINE_ALLOWED_AUDIO_ENDPOINT` only on its own child host. This environment variable authorizes selection of one exact Windows render endpoint. The existing `SUNSHINE_AUDIO_ENDPOINT` launcher override remains the assigned route.

Both the direct software-encoder run and the staged AMD AMF launcher run passed. Each used a disposable profile and loopback ports. The staged launcher delivered the private URL during the cold-start conflict and exited successfully after authenticated shutdown. Paired HEVC/AV1 file capture and decoding passed on both encoder paths. The staged Korean checks verified the palette name and empty-device message. Rust tests passed (32 passed, one ignored) and Clippy passed with warnings denied. The stage directory includes keyboard and layout screenshots for PIN, applications, Korean settings and the Dracula palette at 390 and 1280 pixels.

The staged Windows payload is at `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.9/payload`. The adjacent `SHA256SUMS` covers all 17 payload files. Independent RC.9 installation and rollback are pending.

| Artifact | SHA-256 |
|---|---|
| Sunshine-Operator.exe | 5334B7CC5BC89B05678371325FB7A70044C430983FC7A2068FAAD8EC795727D3 |
| sunshine-host.exe | 23B384B4497E4309244CC052D9815E6E8536F9126735D9D4306E7A4C1C439FB3 |
| process-audio.exe | 36C1D5BD4361DDDAA05B268B825753695E544907249CF4535EFF2FA36F17D9EA |
| SHA256SUMS | B3ADD490F489BBCA5CF650E3D208A402E2C6FB74D6427E931838F605F5E18EA0 |

## Candidate 0.1.0-web-rc.10

Three additional settings produced observable streaming effects in the isolated Windows host. This brings the historical inventory to **48 of 104 Rust-backed settings exercised on the fixture**. Within those 48, the control trace still marks 16 older settings as wired with their individual effects unmeasured. Of the 56 outstanding rows, six NVENC and three Quick Sync settings await positive physical-device tests, two audio-routing settings have only an absent-endpoint test, and 45 lack a verified working control. The per-key trace records dependencies and platform scope. [Control trace](WEB-CONTROL-TRACE.md)

| Workflow | Runtime evidence | Scope and remaining work |
|---|---|---|
| Local media protection | Browser saved and restarted each of the three modes. The paired test receiver checked the advertised supported/requested masks (5/1, 7/1, 7/7). Video-only encryption, audio-only encryption, clear media and mandatory encryption each produced decoded video and PCM. A receiver declining required encryption failed. Restore and restart returned to the prior policy. | Restricted to loopback. Authentication and encrypted control remain required. WAN policy and non-loopback LAN verification remain outstanding. |
| Display selection and FP16 SDR | The browser stored the stable Windows display ID. The host checked the launched application's window against that output. Software H.264 decoded a four-swatch ramp to 31/81/145/209 on the default path, 1/20/71/163 on the FP16 path, then 31/81/145/209 after rollback. | Windows.Graphics.Capture on an owned SDR window. The color-space check uses DXGI. Mirrored and hot-plugged displays, HDR, whole-display and other platform capture require separate fixtures. |
| Applications | Browser tests selected alphabetical, reverse and catalog order, filtered with mixed case and surrounding whitespace, then cleared the query. A paired launch preserved the protocol catalog ID. The fixture recorded application ID and name in global prep, application prep, undo and companion processes. The launched window reported its ID, name, requested dimensions, frame rate and audio layout. | Process-scoped environment also carries HDR, SOPS, GCMAP and host-audio request values. Client display name and custom surround parameters remain open. Non-Windows collation and process inheritance require separate tests. |
| IPv6 and management | A fresh client paired on ::1, listed apps and received video and audio. Unpair denied subsequent listing. The local featured-page redirect and offline license and notice texts matched the checked-in content. The display editor passed 390- and 1280-pixel overflow and keyboard-focus checks. | The Qt command-line interoperability evidence covers application listing and revocation. Interactive upstream client playback and PIN UI remain open. |

The Windows Rust test suite passed 35 tests with one ignored. Clippy passed with warnings denied. Both the application and synthetic ramp used disposable profiles. The test read the active display configuration and captured only the fixture window. No driver changes or system-wide configuration are required.

The staged payload is at `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.10/payload`. All 17 payload entries were rehashed against the adjacent manifest. Packaging can exercise the launcher with `Sunshine-Operator.exe <disposable-profile> <free-base-port>` and `SUNSHINE_BROWSER_URL_ONLY=1` with stdout redirected to a private pipe. The ready management endpoint uses the private profile hostname and base port plus one. Independent RC.10 installation and rollback remain pending.

| Artifact | SHA-256 |
|---|---|
| Sunshine-Operator.exe | 6AA45777142B7267D758CE18CF91EB55762553BF255A09DC99A75B4C0FB7EE7E |
| sunshine-host.exe | D85DB5D9FAA43B492BDA4717399E6AF7D1DFAF6CD017F44FE4A12E15487553D2 |
| SHA256SUMS | B29782D415F89A15DDBECEA20E667291CB43367910D59AB6F4D339C24071F3AF |

The test-only receiver source is archived next to the stage as `media-receiver-source.zip` (SHA-256 `60F7A3B60277D0C9CDF6D06718951730DFFEE14D61A2A8325FA0B3276FF28BB3`). The receiver executable used for staged verification has SHA-256 `D03432F7150700F23CE1431DD78909A423BD9B978C2EC88ECFC4368C7B5F75DC`. Its file sink selects encryption flags and checks SDP before decoding either track. For newer local Moonlight sources, the corresponding fixture patch applies to revision `17eb7200`. Set `SUNSHINE_TEST_MEDIA_POLICY_CLIENT` and `SUNSHINE_TEST_CODEC_CLIENT` to the fixture receiver and retain the ordinary `SUNSHINE_TEST_CLIENT` for enrollment and IPv6 streaming. [Fixture patch](tests/media-policy-file-sink.patch)

The staged AMD AMF browser run measured 30/79/145/208 before FP16, 1/17/71/163 with FP16, and 30/79/145/208 after rollback. The launcher delivered the recovery URL with the streaming port occupied and exited after authenticated shutdown. The Qt client listed the imported test host and failed after revocation. The staged browser also passed two pending PIN requests, stale denial, paired IPv6 streaming, grants and expiry, and keyboard navigation. The screenshots are in the stage directory alongside the manifest.

## Candidate 0.1.0-web-rc.11

**49 of 104 baseline settings have a Rust-backed control exercised on the Windows fixture.** The new row is offline prerelease notifications. Of the 55 outside this count, six NVENC and three Quick Sync controls still need a positive physical encode, two audio-routing controls still need a dedicated endpoint and signal-isolation test, and 44 lack a verified working control. The existing per-key dependencies cover the remaining rows. [Control trace](WEB-CONTROL-TRACE.md)

### Offline release notifications

The authenticated Home page reads an optional `releases.json` from the private profile. It accepts the release-list fields `tag_name`, `prerelease` and `draft`. Supported Rust release tags are `X.Y.Z` and `X.Y.Z-web-rc.N`, each optionally prefixed with `v`. The host skips drafts and versions at or below the running build. The setting defaults to off, as in the customized legacy profile. With a catalog containing stable 0.2.0 and candidate 0.3.0-web-rc.1, the browser saw the stable version, saved candidate notifications, still saw the stable version before restart, then saw the candidate after restart. Restoring the previous settings restored the stable notice. Removing the catalog removed the notice. This covers the local operator-supplied source only. Online release retrieval and OS notifications remain outside this evidence.

### Individual AMD effects

The fixture ran the production Rust AMF option builder on the physical Radeon RX 7900 XTX with the staged FFmpeg. Each run encoded the same 72 generated 640×360 YUV frames at 30 fps. It changed one preference and measured the H.264 coded slices, excluding metadata. A repeated baseline matched byte-for-byte. These measurements cover encoder output for this workload. They do not establish latency, perceptual quality, HRD conformance or behavior on other GPUs.

| Change from the baseline | Coded slice bytes | Largest slice in bytes |
|---|---:|---:|
| Baseline, CBR, ultralowlatency | 544889 | 152430 |
| Usage to transcoding | 489158 | 152433 |
| Rate control to CQP | 1395841 | 131366 |
| Enable HRD enforcement | 305600 | 19456 |
| Set max AU target to 32000 bits | 481851 | 136264 |
| Enable preanalysis | 545025 | 152472 |
| Enable VBAQ | 504863 | 148090 |

AMF changed the output when given a maximum access-unit size but exceeded the requested 4000 bytes on this scene. The browser now explains this limitation. The historical supported count includes this partial control. The reference output and complete SHA-256 of each set of slices are in `amf-effects.json` next to the stage.

### Paired encoder checks

All 16 rows previously marked as missing an individual measurement now have an observed effect. Ten were measured through browser settings, restart and paired capture. Six were measured directly on the physical AMD encoder with the same option builder as the host.

The software encoder embedded its active configuration in H.264 SEI. Lowering the cap from 1500 to 750 kbit/s changed the encoded bitrate parameter. Increasing threads from 1 to 3 changed the encoder thread count. Switching ultrafast to veryfast raised subme from 0 to 2 and enabled CABAC. At veryfast, switching zerolatency to fastdecode disabled CABAC and deblocking. Restoring the initial settings reproduced the original measured parameters. Both the software and AMD recordings decoded.

The previous AMF path submitted the CAVLC option but still emitted CABAC on this device. With the corrected constrained-baseline profile, the paired AMD stream carried an H.264 PPS entropy coding flag of 0 for CAVLC and 1 for CABAC. The control trace records the narrower measurement for each row.

### Paired input and transport

A paired receiver sent one A press/release and one left click directly through the normal client API. With the keyboard and mouse enabled, the owned fixture window observed key 65 and both mouse transitions. The keybinding mapped both key transitions to 66. Disabling keyboard suppressed the keys while preserving the clicks. Disabling mouse suppressed the clicks while preserving the keys. A delayed-start fixture took 1.25 seconds before creating its window and still streamed. The host now waits up to three seconds for an owned window before recording startup failure.

The same receiver measured 1048-byte encrypted video UDP payloads with packet size 1000 and 848-byte payloads with packet size 800. When it paused both media heartbeats, the last video arrived 1072 ms after the last ping at the 1100 ms setting, and 2278 ms at the 2300 ms setting. Each change went through the authenticated browser, a save and host restart. The receiver timestamp resolution was 25 ms plus the video frame interval. The per-run measurements are in `transport-effects.json`.

### Reproduction

Run `cargo test --locked --offline` using the repository Windows build environment. For the explicit device measurement set `SUNSHINE_FFMPEG` to the staged executable and run `cargo test --locked --offline individual_amf_effects -- --ignored --nocapture`. The ordinary suite passed 36 tests. It skips the explicit AMD comparison and one pre-existing fixture test. The AMD comparison passed when invoked separately. Clippy passed with warnings denied.

The paired browser runner is `tests/web.cjs`. Set `SUNSHINE_TEST_ENCODER_EFFECTS=1` to inspect H.264 SEI and PPS fields, and `SUNSHINE_TEST_AMF=1` on a compatible Windows fixture. Set `SUNSHINE_TEST_EFFECT_RECEIVER` to the test receiver built from the RC.10 archived receiver source with `tests/receiver-effects.patch` applied. The test receiver SHA-256 is `F3159EFFE44E7AB0FEB58E2752B2E40B335677FDF8B15F7B573CBBB73AD857BB`. Its probes use the normal paired input interface, record video datagram lengths and pause the media heartbeat to measure expiry. Input observation is restricted to the launched fixture window. Use the ordinary Rust client for unmodified H.264 capture and listing.

### Remaining implementation scope

The 44 open rows comprise five session-hosting settings, one system tray setting, nine gamepad or pen/touch settings, two virtual-audio or driver controls, ten display-reconfiguration settings, four network-origin or routing settings, three NVIDIA system-policy settings, three macOS VideoToolbox settings and seven Linux VAAPI/Vulkan settings. A tray lifecycle can be developed against an isolated shell. A second explicitly trusted loopback origin can exercise the CSRF contract once the product defines the additional origin boundary. UPnP and WAN routing require a private gateway fixture. Display topology, sign-in services, driver policy and virtual devices need separate disposable environments. These rows remain open independently of the nine wired NVENC/Quick Sync and two wired audio routes.

### Distribution

Stage directory: `C:/Users/taewon/orca/artifacts/sun105-web/0.1.0-web-rc.11`. The adjacent manifest lists 17 files beneath `payload`. Independent RC.11 installation and rollback remain pending.

| Artifact | SHA-256 |
|---|---|
| Sunshine-Operator.exe | 21280C4E81A05693A568111385AAAC6954BBC6B5A456FA02E074F2C7396CF357 |
| sunshine-host.exe | 078EC2BFA5904701EE94A2E807FD60438C7981FF34481E2914CF8677EF322EDF |
| SHA256SUMS | 472C707455D70D3ED0BADF34E0AB1F7B5DE7553718DC0EEECC29243416643900 |
| amf-effects.json | CDBFC5B0281CA21812A6A982FDA10F0A8C9A3133A8F6906416B06B1E96FD77AD |
| transport-effects.json | 34D2375095C41DB2B52CF333A499A2133CD3A81F6EEE6A0AAECF1BB8094568E0 |
| encoder-effects.json | 6FEF6B433E579DEEA472D970B5E303D4747BDB6EF3C3C45C9E2493A8AD2AAA64 |

The final staged launcher run passed cold-start recovery, local Qt application listing and revocation, the ten paired effect measurements, paired HEVC and AV1 decoding, IPv6 capture, scoped grants and expiry, stale enrollment refusal and authenticated shutdown. The expected absent-audio-endpoint failure and the recovered default route also passed. The suite verified focus and 390- and 1280-pixel layouts. It left the physical NVIDIA, Intel and dedicated audio endpoint requirements open.

## RC.13 connection workbench and management entry

The review dashboard runs at `http://sunshine-52990.localhost:52990/` in an isolated Orca browser profile. Page receipt `4305489a-f8f1-4114-859a-0de543f4737a` showed Home, Host listeners ready and version 0.1.0-web-rc.13 after a normal demo sign-in. The demo has a local 30-minute session. The review binary lives in `%LOCALAPPDATA%/Sunshine-Workbench-RC13`. The existing RC.11 installer and RC.12 streaming evidence remain separate.

### Address provenance and behavior

| Address | Provenance and result |
| --- | --- |
| `https://localhost:47990/` | Standard Sunshine install documented in `docs/getting_started.md`, with 47989 in `src/config.cpp` and a +1 WebUI offset in `src/confighttp.h`. The Rust launcher now accepts a profile as its sole argument and uses this base by default. The Rust host was exercised on the real port in a disposable profile. |
| `https://localhost:51190/` | The custom policy build's `E:/Sunshine-policy-deb5/isolated.conf` sets base 51189. This is the configuration-derived entry on that build. |
| `https://127.0.0.1:52890/` | The pass2 service test explicitly changed base 51189 to 52889 in a copy. Its service report records authenticated Home, PIN and Settings. This was an isolated comparison. |
| `http://2506b821-9db5-42bb-a736-ffe1d8b7473b.localhost:56632/` | RC.11 built its cookie hostname from the private profile UUID. The worker selected free base 56631 for the earlier review and the host added one. |
| `http://sunshine-52990.localhost:52990/` | Current review override. The port is fixed for this preview. Normal launches serve TLS. An explicit `SUNSHINE_WEB_PREVIEW=1` enables the loopback HTTP preview. |

Normal management binds only IPv4 loopback. A GET at a legacy localhost or 127.0.0.1 address redirects to the same route on a stable per-port Sunshine hostname. For example the browser verified that `https://localhost:47990/apps` redirects to `https://sunshine-47990.localhost:47990/apps` and returns to Applications after sign-in. The entry issues no cookies and rejects POST. Cookie hosts are distinct because cookies do not distinguish ports. The existing private bootstrap, session expiry, Origin and Host validation still apply at the destination. Canonical HTTPS uses the profile certificate. Automated HTTPS checks accepted that disposable certificate only in the test browser. The test closed its canonical listener. The visible review uses the explicitly selected preview origin.

### Visual and workflow evidence

Read the customized Vue Home, Navbar and pass2 fixture in the connection-workbench checkout. Re-rendered the compiled Vue workbench for dark/light desktop/mobile against its archived fixture. The original service screenshots identify which states were captured against a real legacy service. Compared with RC.11's horizontal navigation, the restored Rust shell uses the Sunshine logo, desktop navigation rail, a mobile Menu, a host summary with service status and installed version, and a direct PIN-pairing action. Applications puts creation before catalog entries. PIN shows the selected device beside its approval form, devices retain enable and unpair actions, and Settings provides links to real inputs alongside search.

`host-rust/tests/workbench.cjs` captured Home, Applications, PIN, Devices and Settings on actual RC.11 and RC.13 hosts at 1440 and 390 pixels, for 20 screenshots. Each RC.13 page passed the keyboard focus and viewport overflow checks. The authenticated browser regression passed setup/login, the two pending PIN choices and stale refusal, application edits and covers, device disable/enable/unpair, and settings save/restart and rollback. The separate occupied-stream-port test passed management-only recovery. Rust tests and Clippy passed. The browser operating-system trust store and the owner's production profile were untouched.

Evidence directory: `C:/Users/taewon/orca/artifacts/sun105-workbench-review`. Compare `host-fixture-v2-dark-1440.png`, `before-home-1440.png` and `after-home-1440.png`; mobile, PIN, app, device and settings screenshots are adjacent. Release and device parity counts from RC.11 have not been increased for this work.

| Review binary | SHA-256 |
| --- | --- |
| sunshine-host.exe | 5920E3B019F244EE61A612999DCC18931AA83E1F55309A1BF91FA35401E6430D |
| Sunshine-Operator.exe | CD6679FBBB5E1F718E424891DFCD495B6C245A8AC0BEED02F1CADF1F079FED39 |
