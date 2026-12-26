# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Inject faults only into children spawned by this fixture's Rust host."""

import argparse
from contextlib import ExitStack
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile
import time
import psutil
from loopback import ports
from rust_wire import host_events, pair_client


def until(check, timeout=7):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = check()
        if value:
            return value
        time.sleep(0.015)
    raise RuntimeError("fixture condition timed out")


def main():
    parser = argparse.ArgumentParser()
    for arg in ("build", "client", "ffmpeg", "python"):
        parser.add_argument("--" + arg, type=Path, required=True)
    args = parser.parse_args()
    build = args.build.resolve()
    client = args.client.resolve()
    env = dict(
        os.environ,
        SUNSHINE_FFMPEG=str(args.ffmpeg.resolve()),
        SUNSHINE_VIDEO_ENCODER="libx264",
    )
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as cleanup:
        root = Path(tmp)
        base = ports()
        address = f"127.0.0.1:{base}"

        def child(argv, **kw):
            proc = sp.Popen(argv, env=env, **kw)

            def close():
                if proc.poll() is None:
                    proc.kill()
                proc.wait()

            cleanup.callback(close)
            return proc

        def serve():
            return child(
                [
                    build / "sunshine-host.exe",
                    root / "host",
                    str(base),
                    args.python.resolve(),
                    Path(__file__).with_name("window_media.py").resolve(),
                    "--target",
                    root,
                ],
                stdin=sp.PIPE,
                stdout=sp.PIPE,
                text=True,
            )

        host = serve()
        events = host_events(host)
        for name in ("one", "two"):
            pair_client(client, address, root / name, env, events, host)
        for name in ("one", "two"):
            result = sp.run(
                [client, "--applist", address, root / name],
                env=env,
                capture_output=True,
                text=True,
            )
            print("Reloaded app list", name, result.returncode, flush=True)
            if result.returncode:
                for phrase in (
                    "handshake",
                    "certificate",
                    "TLS",
                    "os error",
                    "request rejected",
                    "trust",
                    "XML",
                    "connection",
                    "specified",
                    "approved",
                    "directory",
                    "HTTP",
                    "identity",
                ):
                    if phrase.lower() in (result.stderr + result.stdout).lower():
                        print("diagnostic", phrase, flush=True)
                print(
                    "Stored client certificates",
                    (root / "host/clients.pem")
                    .read_bytes()
                    .count(b"BEGIN CERTIFICATE"),
                )
            assert result.returncode == 0

        def capture(profile, label):
            return child(
                [client, "--capture-app", address, root / profile, "1", root / label],
                stdout=sp.PIPE,
                stderr=sp.DEVNULL,
                text=True,
            )

        def file_size(label):
            video = root / label / "video.h264"
            return video.stat().st_size if video.exists() else 0

        def workers():
            return psutil.Process(host.pid).children()

        def completed(proc):
            out, _ = proc.communicate(timeout=14)
            m = re.search(
                r"Complete H264 frames (\d+), decoded stereo PCM frames (\d+)", out
            )
            assert proc.returncode == 0 and m
            return tuple(map(int, m.groups()))

        for fault in ("process-audio.exe", "ffmpeg.exe"):
            first = "fault-" + fault
            second = "healthy-" + fault
            began = time.monotonic()
            a = capture("one", first)
            try:
                until(lambda: file_size(first) > 0)
            except RuntimeError:
                while not events.empty():
                    stage = events.get()
                    if stage.startswith(("rtsp ", "encoder ", "launch ", "announce ")):
                        print(stage, flush=True)
                print("Client status", a.poll(), flush=True)
                raise
            first_ms = (time.monotonic() - began) * 1000

            def select():
                for p in workers():
                    try:
                        if p.name().lower() != fault:
                            continue
                        if fault == "ffmpeg.exe" and not any(
                            "gfxcapture=hwnd=" in s for s in p.cmdline()
                        ):
                            continue
                        return p
                    except psutil.NoSuchProcess:
                        pass

            victim = until(select)
            b = capture("two", second)
            until(lambda: file_size(second) > 0)
            assert victim.ppid() == host.pid and victim.exe().lower() in (
                str(build / "process-audio.exe").lower(),
                str(args.ffmpeg.resolve()).lower(),
            )
            victim.kill()
            victim.wait(timeout=2)
            time.sleep(0.35)
            before = file_size(first)
            until(lambda: file_size(second) > 0)
            good = completed(b)
            a.wait(timeout=12)
            after = file_size(first)
            assert good[0] > 30 and good[1] > 48000 and before == after
            print(
                f"{fault} loss: sibling completed {good[0]} frames and {good[1]} stereo samples; affected video stopped at {after} bytes. Time to first client H.264 write {first_ms:.0f} ms.",
                flush=True,
            )
        current = capture("one", "restart")
        until(lambda: file_size("restart") > 0)
        owned = psutil.Process(host.pid).children(recursive=True)
        host.kill()
        host.wait(timeout=5)
        _, survivors = psutil.wait_procs(owned, timeout=4)
        assert not survivors
        current.wait(timeout=12)
        host = serve()
        host_events(host)
        good = completed(capture("one", "recovered"))
        print(
            f"Forced host exit reaped {len(owned)} descendants; original trust reopened and restarted capture delivered {good[0]} frames.",
            flush=True,
        )
        host.stdin.write("quit\n")
        host.stdin.flush()
        assert host.wait(timeout=4) == 0


if __name__ == "__main__":
    main()
