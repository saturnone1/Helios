#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Run one Sunshine worker on the active local X11 seat, including its greeter.

The root supervisor only discovers sessions and manages workers. Each worker runs
as the selected session's user. Configuration and pairing state survive handoffs.
This is an explicitly enabled alternative to the per-user Sunshine service.
"""

import argparse
import configparser
import ctypes
import ctypes.util
import dataclasses
import grp
import logging
import os
from pathlib import Path
import pwd
import re
import select
import signal
import stat
import subprocess
import time


def properties(output):
    """Parse loginctl's key/value output without interpreting shell text."""
    return dict(line.split("=", 1) for line in output.splitlines() if "=" in line)


def hosting_policy(text):
    """Read only allowlisted preferences; never accept commands or paths from a worker."""
    values = {}
    for line in text.splitlines():
        content = line.split("#", 1)[0]
        if "=" in content:
            key, value = content.split("=", 1)
            values[key.strip()] = value.strip()
    prelogin = values.get("session_host_prelogin", "enabled")
    if prelogin not in ("enabled", "disabled"):
        raise ValueError("Invalid sign-in screen hosting option")

    def interval(key, default, minimum, maximum):
        value = values.get(key, str(default))
        if not re.fullmatch(r"[0-9]+", value) or not minimum <= int(value) <= maximum:
            raise ValueError("Invalid session hosting interval")
        return int(value) / 1000

    seat = values.get("session_host_seat", "")
    if not re.fullmatch(r"[A-Za-z0-9_-]{0,64}", seat):
        raise ValueError("Invalid local seat identifier")
    return {"prelogin": prelogin == "enabled", "poll": interval("session_host_poll_ms", 250, 200, 5000),
            "retry": interval("session_host_retry_ms", 5000, 250, 60000),
            "stop": interval("session_host_stop_ms", 8000, 100, 60000), "seat": seat}


@dataclasses.dataclass(frozen=True)
class Session:
    """Identity and X11 authorization used to detect active desktop changes."""

    session_id: str
    uid: int
    display: str
    authority: str
    authority_stamp: tuple
    kind: str = "user"


def permitted_session(session, policy):
    """Keep signed-in and locked user sessions available when greeter hosting is off."""
    return session if session is None or policy["prelogin"] or session.kind == "user" else None


def discover(seat, run=subprocess.check_output, proc=Path("/proc")):
    """Resolve the active local X11 session and its live process environment.

    Only DISPLAY and XAUTHORITY are read from session processes. Arbitrary user
    environment variables are never imported into the privileged supervisor.
    Wayland and remote/TTY sessions are deliberately not treated as X11.
    """
    active = properties(run(["loginctl", "show-seat", seat, "-p", "ActiveSession"], text=True)).get("ActiveSession")
    if not active:
        return None
    info = properties(run(["loginctl", "show-session", active], text=True))
    if info.get("Active") != "yes" or info.get("Remote") != "no" or info.get("Type") != "x11":
        return None
    if info.get("Class") not in ("user", "greeter") or info.get("Seat") != seat:
        return None
    uid = int(info["User"])
    candidates = []
    for process in proc.iterdir():
        if not process.name.isdigit():
            continue
        try:
            if process.stat().st_uid != uid:
                continue
            env = dict(item.split(b"=", 1) for item in (process / "environ").read_bytes().split(b"\0") if b"=" in item)
            session_id = env.get(b"XDG_SESSION_ID", b"").decode()
            if session_id and session_id != active:
                continue
            scoped = session_id == active or ("session-" + active + ".scope") in (process / "cgroup").read_text()
            if not scoped:
                continue
            display = env.get(b"DISPLAY", b"").decode()
            authority = env.get(b"XAUTHORITY", b"").decode()
            if not display.startswith(":") or not authority or not Path(authority).is_absolute():
                continue
            authority_info = Path(authority).stat()
            if not stat.S_ISREG(authority_info.st_mode):
                continue
            candidates.append((bool(session_id == active), Session(active, uid, display, authority,
                               (authority_info.st_ino, authority_info.st_mtime_ns, authority_info.st_size), info["Class"])))
        except (OSError, ValueError, UnicodeError):
            continue
    return max(candidates, key=lambda item: item[0])[1] if candidates else None


def discover_seat(seat):
    """Discover the first active graphical local seat unless the UI selects one."""
    if seat:
        return discover(seat)
    listing = subprocess.check_output(["loginctl", "list-seats", "--no-legend", "--no-pager"], text=True)
    for line in listing.splitlines():
        fields = line.split()
        if fields:
            selected = discover(fields[0])
            if selected is not None:
                return selected
    return None


class SessionMonitor:
    """Wake on systemd login/session changes without starting helper processes."""

    def __init__(self):
        library = ctypes.util.find_library("systemd")
        if not library:
            raise OSError("systemd login monitoring is unavailable")
        self.library = ctypes.CDLL(library)
        self.handle = ctypes.c_void_p()
        self.library.sd_login_monitor_new.argtypes = [ctypes.c_char_p, ctypes.POINTER(ctypes.c_void_p)]
        self.library.sd_login_monitor_new.restype = ctypes.c_int
        self.library.sd_login_monitor_get_fd.argtypes = [ctypes.c_void_p]
        self.library.sd_login_monitor_get_fd.restype = ctypes.c_int
        self.library.sd_login_monitor_flush.argtypes = [ctypes.c_void_p]
        self.library.sd_login_monitor_flush.restype = ctypes.c_int
        self.library.sd_login_monitor_unref.argtypes = [ctypes.c_void_p]
        self.library.sd_login_monitor_unref.restype = ctypes.c_void_p
        result = self.library.sd_login_monitor_new(None, ctypes.byref(self.handle))
        if result < 0:
            raise OSError(-result, os.strerror(-result))
        self.fd = self.library.sd_login_monitor_get_fd(self.handle)
        if self.fd < 0:
            self.close()
            raise OSError("Cannot obtain session monitor descriptor")

    def changed(self, timeout=0):
        """Wait for login metadata changes and acknowledge the notification."""
        if not select.select([self.fd], [], [], timeout)[0]:
            return False
        result = self.library.sd_login_monitor_flush(self.handle)
        if result < 0:
            raise OSError(-result, os.strerror(-result))
        return True

    def close(self):
        """Release the login monitor and its descriptor exactly once."""
        if self.handle:
            self.library.sd_login_monitor_unref(self.handle)
            self.handle = ctypes.c_void_p()


class SessionObserver:
    """Cache stable session authorization; rediscover on OS or authority changes."""

    def __init__(self):
        self.selected = None
        self.seat = None
        self.dirty = True
        try:
            self.monitor = SessionMonitor()
        except (OSError, AttributeError):
            self.monitor = None

    def poll(self, seat):
        """Resolve changed sessions while retaining bounded polling as a fallback."""
        if self.monitor:
            try:
                self.dirty = self.monitor.changed() or self.dirty
            except OSError:
                self.close()
        refresh = self.monitor is None or self.dirty or self.seat != seat or self.selected is None
        if self.selected is not None and not refresh:
            try:
                info = Path(self.selected.authority).stat()
                refresh = (info.st_ino, info.st_mtime_ns, info.st_size) != self.selected.authority_stamp
            except OSError:
                refresh = True
        if refresh:
            self.selected = discover_seat(seat)
            self.seat = seat
            self.dirty = False
        return self.selected

    def wait(self, seconds):
        """Wake immediately on session changes; use the configured timer otherwise."""
        if self.monitor:
            try:
                self.dirty = self.monitor.changed(seconds) or self.dirty
                return
            except OSError:
                self.close()
        time.sleep(seconds)

    def close(self):
        """Close the monitor, enabling safe polling after a monitoring failure."""
        if self.monitor:
            self.monitor.close()
            self.monitor = None


def worker_environment(session, state_home, extra):
    """Build a minimal worker environment with the selected user's audio bus."""
    account = pwd.getpwuid(session.uid)
    runtime = "/run/user/" + str(session.uid)
    env = {"PATH": "/usr/local/bin:/usr/bin:/bin", "HOME": account.pw_dir,
           "USER": account.pw_name, "LOGNAME": account.pw_name,
           "XDG_CONFIG_HOME": str(state_home), "XDG_RUNTIME_DIR": runtime,
           "DBUS_SESSION_BUS_ADDRESS": "unix:path=" + runtime + "/bus",
           "DISPLAY": session.display, "XAUTHORITY": session.authority}
    env.update(extra)
    # The chosen desktop and persistent state must not be overridden by extras.
    env.update(DISPLAY=session.display, XAUTHORITY=session.authority, XDG_CONFIG_HOME=str(state_home))
    env["SUNSHINE_SESSION_HOST_MANAGED"] = "1"
    return env


def transfer_state(state, uid, gid):
    """Transfer private state only after the previous worker has fully stopped.

    Symlinks are rejected: a session user may edit its Sunshine state, but must
    never redirect a later privileged ownership change outside this directory.
    """
    def transfer(fd):
        info = os.fstat(fd)
        if stat.S_ISDIR(info.st_mode):
            for name in os.listdir(fd):
                child = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fd)
                try:
                    transfer(child)
                finally:
                    os.close(child)
        elif not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
            raise RuntimeError("Only private regular files and directories are permitted in session-host state")
        os.fchown(fd, uid, gid)

    root = os.open(state, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        transfer(root)
        os.fchmod(root, 0o700)
    finally:
        os.close(root)


def adopt_worker_descendants():
    """Reap orphaned worker descendants locally rather than leaving them to PID 1."""
    libc = ctypes.CDLL(None, use_errno=True)
    pr_set_child_subreaper = 36  # Linux PR_SET_CHILD_SUBREAPER API constant.
    if libc.prctl(pr_set_child_subreaper, 1, 0, 0, 0) != 0:
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error))


def reap_exited_children(worker):
    """Reap adopted detached children, preserving the worker's actual exit status."""
    while True:
        try:
            pid, status = os.waitpid(-1, os.WNOHANG)
        except ChildProcessError:
            return
        if pid == 0:
            return
        if worker is not None and pid == worker.pid:
            worker.returncode = os.waitstatus_to_exitcode(status)


def stop_worker(worker, grace=8.0):
    """Stop the worker and its process group before switching credentials."""
    if worker is None:
        return
    try:
        os.killpg(worker.pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    try:
        worker.wait(timeout=grace)
    except subprocess.TimeoutExpired:
        pass
    # A successful wait only proves that the group leader exited. Descendants
    # can ignore SIGTERM and keep the old desktop and state files open.
    try:
        os.killpg(worker.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    worker.wait()
    while True:
        try:
            os.waitpid(-worker.pid, 0)
        except ChildProcessError:
            break


def main():
    """Supervise session changes with bounded polling and restart backoff."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", default="/etc/sunshine/session-host.conf")
    args = parser.parse_args()
    config = configparser.ConfigParser(interpolation=None)
    config.optionxform = str
    if not config.read(args.config):
        parser.error("Missing session-host configuration: " + args.config)
    host = config["host"]
    state_home = Path(host.get("state_home", "/var/lib/sunshine-session"))
    state = state_home / "sunshine"
    if not state.is_dir() or not state_home.is_absolute():
        parser.error("Initialize an absolute state_home/sunshine directory first")
    # Do not expose the greeter until the first complete policy can be read.
    policy = hosting_policy("session_host_prelogin=disabled")
    poll, retry = policy["poll"], policy["retry"]
    extra = dict(config["environment"]) if config.has_section("environment") else {}
    # Environment names are case-sensitive; preserve them in ConfigParser.
    groups = [grp.getgrnam(name.strip()).gr_gid for name in host.get("supplementary_groups", "").split(",") if name.strip()]
    stopping = False

    def request_stop(_signum, _frame):
        nonlocal stopping
        stopping = True

    signal.signal(signal.SIGTERM, request_stop)
    signal.signal(signal.SIGINT, request_stop)
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(message)s")
    adopt_worker_descendants()
    worker = None
    current = None
    candidate = None
    restart_after = 0
    observer = SessionObserver()
    try:
        while not stopping:
            reap_exited_children(worker)
            try:
                updated = hosting_policy((state / "sunshine.conf").read_text())
                if updated != policy:
                    logging.info("Sunshine session preferences applied: prelogin=%s poll=%s retry=%s seat=%s",
                                 updated["prelogin"], updated["poll"], updated["retry"], updated["seat"] or "automatic")
                policy = updated
            except (OSError, ValueError):
                logging.warning("Keeping the last valid session hosting preferences")
            poll, retry = policy["poll"], policy["retry"]
            try:
                selected = observer.poll(policy["seat"])
                selected = permitted_session(selected, policy)
            except (OSError, ValueError, subprocess.SubprocessError):
                selected = None
            # Require two matching observations so half-created sessions settle.
            if selected != candidate:
                candidate = selected
                observer.wait(poll)
                continue
            if selected != current:
                stop_worker(worker, grace=policy["stop"])
                worker = None
                current = selected
                restart_after = 0
            if worker is not None and worker.poll() is not None:
                logging.info("Worker exited (%s); retrying in %.1fs", worker.returncode, retry)
                stop_worker(worker, grace=policy["stop"])
                worker = None
                restart_after = time.monotonic() + retry
            if current is not None and worker is None and time.monotonic() >= restart_after:
                account = pwd.getpwuid(current.uid)
                transfer_state(state, current.uid, account.pw_gid)
                worker_groups = sorted(set(os.getgrouplist(account.pw_name, account.pw_gid) + groups))
                try:
                    worker = subprocess.Popen(
                        [host["binary"], str(state / "sunshine.conf"), "system_tray=disabled"],
                        cwd=host.get("working_directory", str(state)),
                        env=worker_environment(current, state_home, extra),
                        user=current.uid, group=account.pw_gid, extra_groups=worker_groups,
                        start_new_session=True,
                    )
                    logging.info("Started worker pid=%s session=%s uid=%s display=%s", worker.pid,
                                 current.session_id, current.uid, current.display)
                except OSError as error:
                    logging.error("Cannot start worker: %s; retrying in %.1fs", error, retry)
                    restart_after = time.monotonic() + retry
            observer.wait(poll)
    finally:
        observer.close()
        stop_worker(worker, grace=policy["stop"])


if __name__ == "__main__":
    main()
