# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Linux session-host regression tests; run with Python's unittest on Linux."""

import importlib.util
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest import mock

MODULE = Path(__file__).resolve().parents[4] / "packaging/linux/sunshine-session-host.py"
SPEC = importlib.util.spec_from_file_location("session_host", MODULE)
host = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = host
SPEC.loader.exec_module(host)


class SessionDiscoveryTest(unittest.TestCase):
    """Test discovery across greeter, desktop, missing auth and unsupported seats."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.proc = self.root / "proc"
        self.proc.mkdir()
        self.auth = self.root / "auth"
        self.auth.write_bytes(b"cookie")
        self.info = {"Active": "yes", "Remote": "no", "Type": "x11", "Class": "greeter",
                     "Seat": "seat-test", "User": str(os.getuid())}
        self.session_id = "c99"
        self.process("100", "c99", ":7")

    def tearDown(self):
        self.tmp.cleanup()

    def test_stable_session_is_cached_until_authority_or_login_changes(self):
        session = self.discover()
        monitor = mock.Mock()
        monitor.changed.return_value = False
        with mock.patch.object(host, "SessionMonitor", return_value=monitor), \
                mock.patch.object(host, "discover_seat", return_value=session) as discover:
            observer = host.SessionObserver()
            self.assertEqual(observer.poll(""), session)
            self.assertEqual(observer.poll(""), session)
            self.assertEqual(discover.call_count, 1)
            self.auth.write_bytes(b"changed authorization cookie")
            observer.poll("")
            self.assertEqual(discover.call_count, 2)
            monitor.changed.return_value = True
            observer.poll("")
            self.assertEqual(discover.call_count, 3)
            observer.close()
            monitor.close.assert_called_once()

    def test_missing_authorization_retries_without_waiting_for_another_login_event(self):
        monitor = mock.Mock()
        monitor.changed.return_value = False
        session = self.discover()
        with mock.patch.object(host, "SessionMonitor", return_value=monitor), \
                mock.patch.object(host, "discover_seat", side_effect=[None, session]) as discover:
            observer = host.SessionObserver()
            self.assertIsNone(observer.poll(""))
            self.assertEqual(observer.poll(""), session)
            self.assertEqual(discover.call_count, 2)
            observer.close()

    def test_monitor_failure_falls_back_to_configured_polling(self):
        monitor = mock.Mock()
        monitor.changed.side_effect = OSError("monitor disconnected")
        with mock.patch.object(host, "SessionMonitor", return_value=monitor), \
                mock.patch.object(host, "discover_seat", return_value=self.discover()) as discover, \
                mock.patch.object(host.time, "sleep") as sleep:
            observer = host.SessionObserver()
            observer.poll("")
            observer.poll("seat-other")
            observer.wait(0.7)
            self.assertEqual(discover.call_count, 2)
            monitor.close.assert_called_once()
            sleep.assert_called_once_with(0.7)

    def test_native_login_monitor_releases_descriptor(self):
        try:
            monitor = host.SessionMonitor()
        except OSError:
            self.skipTest("systemd login monitor is unavailable")
        self.assertGreaterEqual(monitor.fd, 0)
        self.assertIsInstance(monitor.changed(), bool)
        monitor.close()
        monitor.close()

    def test_sunshine_web_preferences_are_bounded_and_command_free(self):
        defaults = host.hosting_policy("")
        self.assertTrue(defaults["prelogin"])
        self.assertEqual(defaults["poll"], 0.25)
        self.assertEqual(host.hosting_policy("session_host_stop_ms=250")["stop"], 0.25)
        for invalid in ("session_host_stop_ms=99", "session_host_stop_ms=60001"):
            with self.assertRaises(ValueError):
                host.hosting_policy(invalid)
        explicit = host.hosting_policy("session_host_prelogin=disabled\nsession_host_poll_ms=1000\nsession_host_retry_ms=2000\nsession_host_seat=seat-other\nbinary=/untrusted\n")
        self.assertEqual(explicit, {"prelogin": False, "poll": 1.0, "retry": 2.0, "stop": 8.0, "seat": "seat-other"})
        for invalid in ("session_host_prelogin=yes", "session_host_poll_ms=199", "session_host_poll_ms=5001", "session_host_retry_ms=249", "session_host_retry_ms=60001", "session_host_poll_ms=250.5", "session_host_seat=../seat"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                host.hosting_policy(invalid)

    def test_disabled_prelogin_still_allows_user_and_locked_sessions(self):
        greeter = self.discover()
        user = host.dataclasses.replace(greeter, kind="user")
        off = host.hosting_policy("session_host_prelogin=disabled")
        self.assertIsNone(host.permitted_session(greeter, off))
        self.assertIs(host.permitted_session(user, off), user)
        self.assertIsNone(host.permitted_session(None, off))
        self.assertIs(host.permitted_session(greeter, host.hosting_policy("")), greeter)

    def test_automatic_seat_discovery_uses_available_sessions(self):
        selected = self.discover()
        with mock.patch.object(host.subprocess, "check_output", return_value="seat-a\nseat-b\n"), \
                mock.patch.object(host, "discover", side_effect=[None, selected]) as discover:
            self.assertIs(host.discover_seat(""), selected)
            self.assertEqual(discover.call_args_list, [mock.call("seat-a"), mock.call("seat-b")])
        with mock.patch.object(host, "discover", return_value=selected) as discover:
            self.assertIs(host.discover_seat("chosen-seat"), selected)
            discover.assert_called_once_with("chosen-seat")

    def process(self, pid, session_id, display):
        process = self.proc / pid
        process.mkdir()
        (process / "environ").write_bytes(("DISPLAY=" + display + "\0XAUTHORITY=" + str(self.auth)
                                          + "\0XDG_SESSION_ID=" + session_id + "\0LD_PRELOAD=unsafe").encode())
        (process / "cgroup").write_text("0::/user.slice/session-" + session_id + ".scope")

    def run_loginctl(self, command, **_kwargs):
        if command[1] == "show-seat":
            return "ActiveSession=" + self.session_id
        return "\n".join(key + "=" + value for key, value in self.info.items())

    def discover(self):
        return host.discover("seat-test", self.run_loginctl, self.proc)

    def test_greeter_and_user_handoff_changes_identity(self):
        before = self.discover()
        self.assertEqual(before.display, ":7")
        self.info["Class"] = "user"
        self.session_id = "55"
        self.process("200", "55", ":12")
        after = self.discover()
        self.assertEqual(after.session_id, "55")
        self.assertEqual(after.display, ":12")
        self.assertNotEqual(before, after)

    def test_replaced_authority_invalidates_existing_worker(self):
        before = self.discover()
        replacement = self.root / "new-auth"
        replacement.write_bytes(b"changed-cookie")
        replacement.replace(self.auth)
        self.assertNotEqual(before, self.discover())

    def test_rejects_remote_wayland_inactive_and_wrong_seat(self):
        for key, value in (("Remote", "yes"), ("Type", "wayland"), ("Active", "no"),
                           ("Seat", "other"), ("Class", "manager")):
            with self.subTest(key=key):
                original = self.info[key]
                self.info[key] = value
                self.assertIsNone(self.discover())
                self.info[key] = original

    def test_missing_authority_and_no_active_session_wait(self):
        self.auth.unlink()
        self.assertIsNone(self.discover())
        self.session_id = ""
        self.assertIsNone(self.discover())

    def test_greeter_without_session_environment_uses_live_cgroup(self):
        process = self.proc / "100" / "environ"
        process.write_bytes(process.read_bytes().replace(b"XDG_SESSION_ID=c99", b"XDG_SESSION_ID="))
        self.assertEqual(self.discover().session_id, "c99")

    def test_rejects_unscoped_process_from_another_desktop(self):
        process = self.proc / "100"
        (process / "environ").write_bytes(b"DISPLAY=:8\0XAUTHORITY=" + str(self.auth).encode())
        (process / "cgroup").write_text("0::/user.slice/user-manager.scope")
        self.assertIsNone(self.discover())
        self.process("101", "c99", ":9")
        self.assertEqual(self.discover().display, ":9")

    def test_rejects_cgroup_session_prefix_collision(self):
        process = self.proc / "100"
        (process / "environ").write_bytes(b"DISPLAY=:8\0XAUTHORITY=" + str(self.auth).encode())
        (process / "cgroup").write_text("0::/user.slice/session-c999.scope")
        self.assertIsNone(self.discover())

    def test_environment_does_not_import_user_injection(self):
        env = host.worker_environment(self.discover(), self.root, {"LANG": "ko_KR.UTF-8", "DISPLAY": ":bad"})
        self.assertNotIn("LD_PRELOAD", env)
        self.assertEqual(env["DISPLAY"], ":7")
        self.assertEqual(env["LANG"], "ko_KR.UTF-8")
        self.assertEqual(env["XDG_CONFIG_HOME"], str(self.root))

    def test_state_handoff_rejects_links_without_touching_target(self):
        state = self.root / "state"
        state.mkdir()
        outside = self.root / "outside"
        outside.write_text("secret")
        (state / "link").symlink_to(outside)
        with mock.patch.object(host.os, "fchown") as change_owner:
            with self.assertRaises(OSError):
                host.transfer_state(state, 123, 123)
            change_owner.assert_not_called()
        (state / "link").unlink()
        os.link(outside, state / "hardlink")
        with mock.patch.object(host.os, "fchown") as change_owner:
            with self.assertRaises(RuntimeError):
                host.transfer_state(state, 123, 123)
            change_owner.assert_not_called()
        self.assertEqual(outside.read_text(), "secret")

    def test_private_state_ownership_transfers_without_following_paths(self):
        state = self.root / "state"
        state.mkdir()
        (state / "credentials").mkdir()
        (state / "credentials/key").write_bytes(b"private")
        with mock.patch.object(host.os, "fchown") as change_owner:
            host.transfer_state(state, 123, 456)
        self.assertEqual(change_owner.call_count, 3)
        self.assertEqual(state.stat().st_mode & 0o777, 0o700)

    def test_stuck_worker_is_killed_before_handoff(self):
        worker = mock.Mock(pid=99999)
        worker.wait.side_effect = [host.subprocess.TimeoutExpired("sunshine", 8), None]
        with mock.patch.object(host.os, "killpg") as kill:
            host.stop_worker(worker)
        self.assertEqual(kill.call_args_list, [mock.call(99999, host.signal.SIGTERM),
                                              mock.call(99999, host.signal.SIGKILL)])

    def test_exited_leader_does_not_leave_a_term_ignoring_child(self):
        host.adopt_worker_descendants()
        marker = self.root / "child.pid"
        child_code = ('import os,signal,time; signal.signal(signal.SIGTERM,signal.SIG_IGN); '
                      'open(' + repr(str(marker)) + ',"w").write(str(os.getpid())); time.sleep(60)')
        parent_code = ('import subprocess,sys,time; subprocess.Popen([sys.executable,"-c",'
                       + repr(child_code) + ']); time.sleep(60)')
        worker = host.subprocess.Popen([sys.executable, "-c", parent_code], start_new_session=True)
        try:
            deadline = time.monotonic() + 5
            child = None
            while time.monotonic() < deadline:
                try:
                    child = int(marker.read_text())
                    break
                except (OSError, ValueError):
                    pass
                time.sleep(0.01)
            self.assertIsNotNone(child)
            host.stop_worker(worker)
            self.assertIsNotNone(worker.poll())
            self.assertFalse(Path("/proc", str(child)).exists())
        finally:
            host.stop_worker(worker)

    def test_adopted_detached_children_are_reaped_without_losing_worker_exit_code(self):
        worker = mock.Mock(pid=100, returncode=None)
        with mock.patch.object(host.os, "waitpid", side_effect=[(200, 0), (100, 7 << 8), (0, 0)]) as wait:
            host.reap_exited_children(worker)
        self.assertEqual(worker.returncode, 7)
        self.assertEqual(wait.call_count, 3)
        with mock.patch.object(host.os, "waitpid", side_effect=ChildProcessError):
            host.reap_exited_children(None)

    def test_subreaper_setup_failure_is_reported(self):
        with mock.patch.object(host.ctypes, "CDLL") as library, \
                mock.patch.object(host.ctypes, "get_errno", return_value=1):
            library.return_value.prctl.return_value = -1
            with self.assertRaises(PermissionError):
                host.adopt_worker_descendants()

    def test_supervisor_stops_old_worker_before_session_handoff(self):
        self.run_supervisor_handoff(policy_text="")

    def test_unreadable_initial_policy_does_not_expose_greeter(self):
        self.run_supervisor_handoff(policy_text=None)

    def run_supervisor_handoff(self, policy_text):
        """Exercise real supervisor selection with valid or unavailable initial preferences."""
        (self.root / "sunshine").mkdir()
        if policy_text is not None:
            (self.root / "sunshine/sunshine.conf").write_text(policy_text)
        config = self.root / "host.conf"
        config.write_text("[host]\nbinary=/example/sunshine\nstate_home=" + str(self.root)
                          + "\n[environment]\nLANG=ko_KR.UTF-8\n")
        greeter = self.discover()
        desktop = host.dataclasses.replace(greeter, session_id="desktop", display=":9", kind="user")
        observations = [greeter, greeter, desktop, desktop, None, None]
        step = [0]
        handlers = {}
        events = []

        def sleep(_seconds):
            step[0] += 1
            if step[0] >= len(observations):
                handlers[host.signal.SIGTERM](None, None)

        def launch(*args, **kwargs):
            events.append(("launch", kwargs["env"]["DISPLAY"]))
            worker = mock.Mock(pid=9000 + len(events))
            worker.poll.return_value = None
            return worker

        with mock.patch.object(sys, "argv", ["session-host", "--config", str(config)]), \
                mock.patch.object(host, "SessionMonitor", side_effect=OSError("test fallback")), \
                mock.patch.object(host, "discover_seat", side_effect=lambda _seat: observations[step[0]]), \
                mock.patch.object(host.time, "sleep", side_effect=sleep), \
                mock.patch.object(host.signal, "signal", side_effect=lambda sig, fn: handlers.update({sig: fn})), \
                mock.patch.object(host, "transfer_state"), \
                mock.patch.object(host.subprocess, "Popen", side_effect=launch) as popen, \
                mock.patch.object(host.os, "killpg", side_effect=lambda _pid, sig: events.append(("stop", None)) if sig == host.signal.SIGTERM else None):
            host.main()
        expected = [("launch", ":7"), ("stop", None)] if policy_text is not None else []
        self.assertEqual(events, expected + [("launch", ":9"), ("stop", None)])
        self.assertEqual(popen.call_args.kwargs["env"]["LANG"], "ko_KR.UTF-8")
        self.assertEqual(popen.call_args.kwargs["user"], os.getuid())


if __name__ == "__main__":
    unittest.main()
