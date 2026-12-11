"""Run a pinned Rust client through the host's real Windows application and media paths."""

import argparse
import array
import hashlib
import os
from pathlib import Path
import queue
import secrets
import shutil
import shlex
import math
import subprocess as sp
import sys
import tempfile
import threading
from loopback import ports


def host_events(host):
    events = queue.Queue()

    def collect():
        for line in host.stdout:
            events.put(line.strip())

    threading.Thread(target=collect, daemon=True).start()
    while not events.get(timeout=10).startswith("ready"):
        pass
    return events


def pair_client(client, address, profile, env, events, host):
    pin = f"{secrets.randbelow(10000):04d}"
    pair = sp.Popen(
        [client, "--pair", address, profile],
        env=env,
        stdin=sp.PIPE,
        stdout=sp.DEVNULL,
        stderr=sp.DEVNULL,
        text=True,
    )
    try:
        pair.stdin.write(pin)
        pair.stdin.close()
        while True:
            msg = events.get(timeout=5)
            if msg.startswith("pending "):
                break
        host.stdin.write(f"pin {msg.split()[1]} {pin}\n")
        host.stdin.flush()
        assert pair.wait(timeout=8) == 0
    finally:
        if pair.poll() is None:
            pair.kill()
            pair.wait()


def main():
    p = argparse.ArgumentParser()
    for arg in ("build", "ffmpeg", "client"):
        p.add_argument("--" + arg, type=Path, required=True)
    p.add_argument(
        "--render-tap",
        action="store_true",
        help="Test Windows Opus transport with the tone renderer's own sample copy",
    )
    p.add_argument("--ssh-fixture", nargs=2, metavar=("HOST", "REMOTE_DIRECTORY"))
    args = p.parse_args()
    build = args.build.resolve()
    fixture = Path(__file__).resolve().with_name("window_media.py")
    env = dict(os.environ, SUNSHINE_FFMPEG=str(args.ffmpeg.resolve()))
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        (work / "measure-events").touch()
        (work / "resize").touch()
        if args.render_tap:
            if args.ssh_fixture:
                p.error("--render-tap requires the Windows host")
            fixture_bin = work / "render-tap"
            fixture_bin.mkdir()
            shutil.copyfile(
                build / "sunshine-host.exe", fixture_bin / "sunshine-host.exe"
            )
            shutil.copyfile(
                build / "examples/tone.exe", fixture_bin / "process-audio.exe"
            )
            env["SUNSHINE_TEST_RENDER_TAP"] = "1"
            build = fixture_bin
            print(
                "Direct render-sample fixture; WASAPI process loopback excluded",
                flush=True,
            )
        else:
            (work / "tone-path").write_text(str(build / "examples/tone.exe"))
        base = ports()
        launch = [
            build / "sunshine-host.exe",
            work / "host",
            str(base),
            sys.executable,
            fixture,
            "--target",
            work,
        ]
        address = f"127.0.0.1:{base}"
        if args.ssh_fixture:
            machine, remote = args.ssh_fixture
            address = f"{machine}:49589"
            ssh = (
                Path(os.environ["SystemRoot"]) / "System32/OpenSSH/ssh.exe"
                if os.name == "nt"
                else "ssh"
            )
            launch = [
                ssh,
                "-o",
                "BatchMode=yes",
                "-o",
                "StrictHostKeyChecking=yes",
                machine,
                shlex.join(
                    [
                        "dbus-run-session",
                        "--",
                        "python3",
                        remote + "/private_linux.py",
                        remote,
                        "serve",
                    ]
                ),
            ]
        host = sp.Popen(launch, env=env, stdin=sp.PIPE, stdout=sp.PIPE, text=True)
        try:
            events = host_events(host)
            client = args.client.resolve()
            pair_client(client, address, work / "peer", env, events, host)
            capture = sp.run(
                [
                    client,
                    "--capture-app",
                    address,
                    work / "peer",
                    "1",
                    work / "capture",
                ],
                env=env,
                capture_output=True,
                text=True,
                timeout=20,
            )
            print("Client exit", capture.returncode, flush=True)
            for line in capture.stdout.splitlines():
                if line.startswith(("Complete H264", "RTSP", "SDP")):
                    print(line, flush=True)
            if capture.returncode:
                # Client error text can contain wire material. Limit diagnostics to stage names.
                for stage in (
                    "SETUP",
                    "ANNOUNCE",
                    "PLAY",
                    "ENet",
                    "control",
                    "capture",
                    "cancel",
                    "RTSP",
                ):
                    if stage.lower() in (capture.stdout + capture.stderr).lower():
                        print("reported stage:", stage)
            assert capture.returncode == 0
            video = sp.run(
                [
                    args.ffmpeg,
                    "-v",
                    "error",
                    "-f",
                    "h264",
                    "-i",
                    work / "capture/video.h264",
                    "-vf",
                    "scale=160:90",
                    "-pix_fmt",
                    "gray",
                    "-f",
                    "rawvideo",
                    "pipe:1",
                ],
                check=True,
                capture_output=True,
            ).stdout
            size = 160 * 90
            distinct = len(
                {
                    hashlib.sha256(video[i : i + size]).digest()
                    for i in range(0, len(video), size)
                }
            )
            pcm = array.array("h", (work / "capture/audio.s16le").read_bytes())
            print(
                f"Decoded video frames={len(video) // size}, distinct={distinct}, stereo PCM frames={len(pcm) // 2}, PCM peak={max(map(abs, pcm), default=0)}",
                flush=True,
            )
            assert distinct >= 5 and len(pcm) >= 96000
            if not args.ssh_fixture:
                assert any(p.read_text() == "480x270" for p in work.glob("resized-*"))
                print(
                    "Owned capture window resized to 480x270 during stream", flush=True
                )
            if args.ssh_fixture or args.render_tap:
                samples = pcm[::2]

                def amplitude(hz):
                    return abs(
                        sum(
                            v
                            * complex(
                                math.cos(i * hz * math.tau / 48000),
                                math.sin(i * hz * math.tau / 48000),
                            )
                            for i, v in enumerate(samples)
                        )
                    ) / len(samples)

                print(
                    f"Remote decoded amplitude440={amplitude(440):.1f} amplitude880={amplitude(880):.1f}",
                    flush=True,
                )
                assert amplitude(440) > 50 and amplitude(440) > 8 * amplitude(880)
        finally:
            if host.poll() is None:
                host.stdin.write("quit\n")
                host.stdin.flush()
                try:
                    host.wait(timeout=5)
                except sp.TimeoutExpired:
                    host.kill()
                    host.wait()


if __name__ == "__main__":
    main()
