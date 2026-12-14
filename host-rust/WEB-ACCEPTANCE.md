# Item 105 browser acceptance inventory

Baseline: `src_assets/common/assets/web/router.js` and its imported Vue components in this checkout. The connection-workbench report and screenshots under `~/orca/artifacts/connection-workbench` document the customized keyboard and responsive flows. Vue fixture evidence does not verify Rust behavior.

| Surface | Actions and source | Rust acceptance evidence |
|---|---|---|
| Navigation | Navbar, NavbarSimple, ThemeToggle, ResourceCard: app navigation, theme choice, resources, legacy redirects | Pending |
| Welcome, Password, Logout | Create first account, authenticate, rotate credentials, end session | Pending |
| Home | Show installed version, fatal startup logs, missing permissions and pairing instructions | Pending |
| PIN | List pending device and address, select explicitly, submit PIN, cancel, expire and retry | Pending |
| Applications | Apps.vue: search, add/edit/delete, output, executable, arguments, prep/undo, detached commands, elevation, working folder, exit behavior, covers upload/search, file browser | Pending |
| Settings | Config.vue: search by key/label, focus matching editor, validate, persist, restore and apply/restart | Pending |
| General, Files, Network, Inputs | configs/tabs: platform-filtered options and virtual key picker | Pending |
| Audio/Video, Session Hosting, Advanced | Audio and display selection, adapter detection, X11 options, modes and display-device settings | Pending |
| Encoders | Software, NVENC, AMF, Quick Sync, VAAPI, VideoToolbox and Vulkan configurations with runtime platform gating | Pending |
| Troubleshooting | Config, searchable logs, permissions/request, close app, restart, paired client list/update/unpair/unpair all, portal and display persistence reset, virtual input status and license | Pending |
| Local operator | Host readiness after restart, hostname rollback, legacy import preview, scoped file grants tied to a playing session | Pending |
| Distribution | Normal install, browser-first launch, isolated upgrade/rollback, 390px/desktop, focus and authentication checks | Pending |

Platform evidence must identify the host OS and actual hardware/backend. Actions affecting OS policy require isolated environments. A row is open until its backing behavior and user journey have been exercised.

## Windows loopback results

The Rust implementation uses HTML forms rendered in the host. The Windows wrapper opens the private first-run file or the ready management URL. The manual browser handoff is enabled by `SUNSHINE_BROWSER_URL_ONLY=1` with stdout redirected. The URL uses a per-profile `.localhost` hostname and port B+1. Ordinary protocol traffic uses loopback B, B−5 and B+21. Browser requests must have the expected Host; writes require the same Origin. Only the private setup-file exchange accepts a file origin. A random single-generation setup capability, salted PBKDF2 verifier, 30-minute server session, host-only HttpOnly/Secure/Strict cookies, and invalidation on logout, password change and restart protect management. Store the profile in the user's private directory.

| Workflow | Evidence | Remaining |
|---|---|---|
| Setup, sign in, navigation, sign out | Headless Edge on a new real loopback host, using a new private profile. Anonymous settings change rejected before login and after logout. | Cross-browser and platform coverage |
| Enrollment | Two live requests, keyboard target selection, PIN field bound to the selected ID, stale denial, full Rust Moonlight enrollment, stored certificate | Automatic background updates |
| Device management | Paired client successfully listed apps, disable denied access, enable restored it and unpair revoked access | Multi-device unpair-all browser verification |
| Applications | Add, edit, remove, stale editor denial, authenticated client list, and capture from the added app ID. Executable, arguments and working directory are backed by the launch catalog. | Covers, browser picker, advanced process policies, and preparation/undo commands |
| Settings | Search key and focus editor, persisted hostname, explicit restart followed by fresh sign-in and active hostname check. Software preset save/restore; keyboard and mouse preferences are consumed after control-message authentication. | See per-key inventory below |
| Diagnostics and lifecycle | Observed bound ports, FFmpeg file check, filtered host events, ready-generation and shutdown routes | Full legacy log viewer and platform repair/service actions |
| File grants | A real paired client played a synthetic owned window. The browser granted a destination to its session and the same alias was rejected after playback ended. | Cross-platform browser verification |
| Packaging | Independent packaging verifier reported preview.1 passed isolated Chromium. Local source has since advanced. | Full-parity RC and final install/rollback |

The attached browser fixture is `tests/web.cjs`. It takes the host executable and optional screenshot directory. Set PLAYWRIGHT_CORE and BROWSER_EXE for a local browser. The protocol and live-grant checks require SUNSHINE_TEST_CLIENT, SUNSHINE_TEST_PYTHON, SUNSHINE_FFMPEG and the matching capture helpers beside the host. The fixture selects four free loopback ports and removes its temporary profiles. Screenshots use synthetic device names and are captured before any PIN is entered.

## Legacy option inventory

Source: `src_assets/common/assets/web/configs/config_tabs.json`. The rows below identify each legacy key. A working key here describes the implemented host behavior; it does not certify every legacy platform variant.

| Group | Keys backed by Rust browser edits | Outstanding legacy keys |
|---|---|---|
| general | `sunshine_name` | `locale`, `session_host_prelogin`, `session_host_poll_ms`, `session_host_retry_ms`, `session_host_stop_ms`, `session_host_seat`, `min_log_level`, `global_prep_cmd`, `notify_pre_releases`, `system_tray` |
| input | `keyboard`, `mouse` | `controller`, `gamepad_driver`, `gamepad`, `ds4_back_as_touchpad_click`, `motion_as_ds4`, `touchpad_as_ds4`, `virtualhid_randomize_mac`, `back_button_timeout`, `key_repeat_delay`, `key_repeat_frequency`, `always_send_scancodes`, `key_rightalt_to_key_win`, `high_resolution_scrolling`, `native_pen_touch`, `keybindings` |
| av | — | `audio_sink`, `virtual_sink`, `stream_audio`, `install_steam_audio_drivers`, `external_audio`, `adapter_name`, `output_name`, `dd_configuration_option`, `dd_resolution_option`, `dd_manual_resolution`, `dd_refresh_rate_option`, `dd_manual_refresh_rate`, `dd_hdr_option`, `dd_wa_hdr_toggle_delay`, `dd_config_revert_delay`, `dd_config_revert_on_disconnect`, `dd_mode_remapping`, `max_bitrate`, `minimum_fps_target` |
| network | — | `upnp`, `address_family`, `bind_address`, `port`, `origin_web_ui_allowed`, `csrf_allowed_origins`, `external_ip`, `lan_encryption_mode`, `wan_encryption_mode`, `ping_timeout`, `packetsize` |
| files | — | `file_apps`, `credentials_file`, `log_path`, `pkey`, `cert`, `file_state` |
| advanced | — | `fec_percentage`, `qp`, `min_threads`, `hevc_mode`, `av1_mode`, `capture`, `fp16_sdr_gamma_encoded`, `encoder` |
| nv | — | `nvenc_preset`, `nvenc_twopass`, `nvenc_spatial_aq`, `nvenc_vbv_increase`, `nvenc_realtime_hags`, `nvenc_split_encode`, `nvenc_latency_over_power`, `nvenc_opengl_vulkan_on_dxgi`, `nvenc_h264_cavlc` |
| qsv | — | `qsv_preset`, `qsv_coder`, `qsv_slow_hevc` |
| amd | — | `amd_usage`, `amd_rc`, `amd_enforce_hrd`, `amd_max_au_size`, `amd_quality`, `amd_preanalysis`, `amd_vbaq`, `amd_coder` |
| vt | — | `vt_coder`, `vt_software`, `vt_realtime` |
| vaapi | — | `vaapi_blbrc`, `vaapi_quality`, `vaapi_rc`, `vaapi_strict_rc_buffer` |
| vulkan | — | `vk_tune`, `vk_rc_mode`, `vk_quality` |
| sw | `sw_preset`, `sw_tune` | — |
