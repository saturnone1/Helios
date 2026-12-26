# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Observe authenticated Windows client input inside the private Linux target window."""

import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import shlex
import subprocess
import tempfile
import time
from rust_wire import host_events, pair_client


def owned_window(pid):
    user = ctypes.windll.user32
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def visit(hwnd, _):
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user.IsWindowVisible(hwnd):
            found.append(hwnd)
        return True

    for _ in range(100):
        user.EnumWindows(visit, 0)
        if found:
            return found[0]
        time.sleep(0.05)
    raise RuntimeError("test workspace window unavailable")


def run(client, machine, remote, ffmpeg):
    ssh = Path(os.environ["SystemRoot"]) / "System32/OpenSSH/ssh.exe"
    command = shlex.join(
        [
            "dbus-run-session",
            "--",
            "python3",
            remote + "/private_linux.py",
            remote,
            "serve",
        ]
    )
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        address = f"{machine}:49589"
        env = dict(
            os.environ,
            MOONLIGHT_FFMPEG=str(ffmpeg.resolve()),
            MOONLIGHT_TEST_COUNTERS=str(work / "counts"),
        )
        host = subprocess.Popen(
            [
                ssh,
                "-o",
                "BatchMode=yes",
                "-o",
                "StrictHostKeyChecking=yes",
                machine,
                command,
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        )
        gui = None
        try:
            events = host_events(host)
            pair_client(client, address, work / "peer", env, events, host)
            layout = {
                "version": 1,
                "defaults": {},
                "layout": {"pane": "A"},
                "panes": [{"id": "A", "host": address, "app": "Desktop"}],
            }
            profile = work / "layout.json"
            profile.write_text(json.dumps(layout))
            gui = subprocess.Popen(
                [
                    client,
                    "--profile",
                    profile,
                    "--identity-dir",
                    work / "peer",
                    "--connect-visible",
                ],
                env=env,
            )
            hwnd = owned_window(gui.pid)
            while not events.get(timeout=10).startswith("rtsp PLAY 200"):
                pass
            time.sleep(4)
            send = ctypes.windll.user32.PostMessageW
            for msg, arg, pos in [
                (0x100, 0x78, 0),
                (0x100, 0x44, 0),
                (0x200, 0, 0x00640064),
                (0x201, 1, 0x00640064),
                (0x100, 0x1B, 0),
            ]:
                assert send(hwnd, msg, arg, pos)
                time.sleep(0.15)
            time.sleep(0.4)
            assert send(hwnd, 0x10, 0, 0)
            assert gui.wait(timeout=8) == 0
            counters = work / "counts"
            if counters.exists():
                for line in counters.read_text().splitlines():
                    row = json.loads(line)
                    print(
                        "Client counts",
                        {
                            k: v
                            for k, v in row.items()
                            if k in ("decoded", "pcm_rendered", "input_sent")
                        },
                    )
            host.stdin.write("quit\n")
            host.stdin.flush()
            assert host.wait(timeout=6) == 0
            while True:
                event = events.get(timeout=2)
                if event.startswith("Selected X events "):
                    kinds = [int(n) for n in event.split()[-1].split(",")]
                    print("Selected X event kinds", kinds)
                    assert all(k in kinds for k in (2, 3, 4, 5))
                    break
        finally:
            if gui and gui.poll() is None:
                gui.kill()
                gui.wait()
            if host.poll() is None:
                host.stdin.write("quit\n")
                host.stdin.flush()
                host.wait(timeout=8)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("client", type=Path)
    parser.add_argument("machine")
    parser.add_argument("remote")
    parser.add_argument("ffmpeg", type=Path)
    args = parser.parse_args()
    run(args.client.resolve(), args.machine, args.remote, args.ffmpeg)
