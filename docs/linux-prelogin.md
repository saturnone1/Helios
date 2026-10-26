# Linux sign-in screen hosting (X11)

The optional `sunshine-session-host.service` follows the active local logind seat,
including the display manager's greeter. It replaces the normal per-user service
or desktop autostart. It does not depend on a VM vendor, username, fixed UID,
display number, monitor resolution, or GDM-specific authorization path.

The supervisor runs as root to discover session environments and switch users.
Sunshine itself runs as the active session user, including the greeter account,
with explicitly configured input device groups. Session changes stop the previous
worker before launching its replacement. Moonlight's automatic connection recovery
must be enabled to recover the interrupted stream. Locking the same X11 session
does not require a worker restart.

## Administrator setup

This section describes installation/backend provisioning, not routine user
settings. Once the installed service is available, use Sunshine **Settings →
General → 로그인 화면 연결**. The main switch is **로그인 전에도 연결 허용**;
OS session observation, worker failure backoff and optional local seat selection
are under **세션 관리 고급 설정**. Saving the normal Sunshine configuration
applies these options live, without editing a service file or restarting systemd.
Disabling prelogin does not disconnect an already signed-in or locked user.
Disabling it while at the greeter removes that worker until a user signs in.
If preferences are unreadable or invalid, the supervisor retains the last valid
policy. Before the first valid read, greeter hosting stays disabled. Session
discovery accepts only processes associated with the selected logind session.

Native Linux packages include the launcher, example configuration and system unit.
Python 3.9 or later, systemd/logind and an X11 desktop/greeter are required. This
service is not automatically enabled by installation. AppImage/Flatpak sandboxed
launches and Wayland login screens are not supported by this integration.

1. Stop and disable the previous Sunshine user service and desktop autostart to
   avoid competing listeners. Back up existing settings and pairing state.
2. Create a root-owned `/var/lib/sunshine-session` directory, mode 0755. Copy the
   existing Sunshine configuration directory into its `sunshine` subdirectory,
   mode 0700. Preserve credentials and `sunshine_state.json`. Use private file
   permissions, and do not place symlinks, hard links or special files in this tree.
3. Update absolute paths in `sunshine.conf` (in particular `file_apps`, `file_state`,
   `credentials_file`, certificate/key and log paths) to the copied state. Keep
   assets outside it readable by the session users. Use `capture = x11`.
4. Provision `session-host.conf.example` as `/etc/sunshine/session-host.conf`, owned
   by root and mode 0600. This contains installation paths and device groups,
   which a streaming worker cannot change. User preferences belong to Sunshine's
   normal configuration, not this privileged file. No shell commands are evaluated.
5. Run `systemctl daemon-reload` and
   `systemctl enable --now sunshine-session-host.service`.

Sunshine's normal configuration remains editable through its web settings. The
supervisor transfers the private state directory to the new worker's account
after a session change, preserving host identity, settings and pairing. Both the
greeter and the signed-in account therefore have access to that host identity
while they are active. Do not share this state with another Sunshine instance.
Session-specific audio availability depends on the desktop audio service; a greeter
may have no audio service. Video and input do not depend on that audio service.

Use `journalctl -u sunshine-session-host.service` for worker/session transitions.
After enabling, verify sign-in screen video and input, user login, lock, logout,
Moonlight recovery, and a reboot without automatic login. Seat, polling interval
and restart interval changes saved in Sunshine are picked up automatically;
stream resolution/FPS/bitrate continue to come from normal host/client settings.

The default observation interval is 0.25 seconds; two matching observations debounce
partially created sessions. A native logind monitor wakes observation immediately
when sessions change. Stable session discovery is cached until a logind event or
Xauthority change; if monitoring is unavailable, the configured polling interval
is used instead. The Web UI stores `session_host_prelogin`,
`session_host_poll_ms`, `session_host_retry_ms`, `session_host_stop_ms` and `session_host_seat` in the normal
Sunshine configuration. An empty seat selects the first active local X11 seat
reported by logind; no account, display number or VM-specific seat is assumed.
The worker stop grace period defaults to 8 seconds and is configurable in the
same advanced settings; a worker that exits earlier does not incur that delay.
X11 resolution changes target the configured capture output, preserve the other
monitors' modes and positions, and restore the original mode after streaming.
Screen-only RandR drivers are supported only when one output is active. Mirrored
outputs sharing a controller cannot be resized independently and are left unchanged.
If the old X server exits before Sunshine can send its termination notification,
client-side silence detection also contributes to recovery time. In Moonlight's
workspace common settings, `연결 복구 시간` exposes silence detection (default
3 seconds) separately from the retry interval for an unresponsive host (default
1 second). Recovery probes the authenticated host immediately after disconnection
and reconnects as soon as it responds; the retry interval is not a minimum delay
before reconnecting. These settings apply to all hosts and can be increased for
unstable networks.

To undo, disable this system unit, stop it, restore the previous settings backup
and re-enable the original user service/autostart. Do not run both concurrently.
