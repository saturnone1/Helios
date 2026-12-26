# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Exercise a private Ubuntu Xvfb display and isolated PulseAudio server."""

import ctypes as C
import os
from pathlib import Path
import secrets
import subprocess as sp
import sys
import tempfile
import time
from contextlib import ExitStack


def window():
    x = C.CDLL("libX11.so.6")

    def fn(name, result, *args):
        f = getattr(x, name)
        f.argtypes = args
        f.restype = result
        return f

    ptr, wid, integer, ulong = C.c_void_p, C.c_ulong, C.c_int, C.c_ulong
    d = fn("XOpenDisplay", ptr, C.c_char_p)(None)
    assert d
    root = fn("XDefaultRootWindow", wid, ptr)(d)
    w = fn(
        "XCreateSimpleWindow",
        wid,
        ptr,
        wid,
        integer,
        integer,
        C.c_uint,
        C.c_uint,
        C.c_uint,
        ulong,
        ulong,
    )(d, root, 0, 0, 320, 180, 0, 0, 0)
    atom = fn("XInternAtom", ulong, ptr, C.c_char_p, integer)(d, b"_NET_WM_PID", 0)
    pid = ulong(os.getpid())
    fn(
        "XChangeProperty",
        integer,
        ptr,
        wid,
        ulong,
        ulong,
        integer,
        integer,
        ptr,
        integer,
    )(d, w, atom, 6, 32, 0, C.byref(pid), 1)
    observed = os.getenv("SUNSHINE_TEST_XEVENTS")
    fn("XSelectInput", integer, ptr, wid, C.c_long)(d, w, 79 if observed else 5)
    fn("XMapWindow", integer, ptr, wid)(d, w)
    bg = fn("XSetWindowBackground", integer, ptr, wid, ulong)
    clear = fn("XClearWindow", integer, ptr, wid)
    flush = fn("XFlush", integer, ptr)
    pending = fn("XPending", integer, ptr)
    event = fn("XNextEvent", integer, ptr, ptr)
    buf = (C.c_long * 24)()
    print(w, flush=True)
    for i in range(500):
        bg(d, w, ((i * 11) % 255) << 16 | ((i * 7) % 255) << 8 | (i * 3) % 255)
        clear(d, w)
        flush(d)
        while pending(d):
            event(d, C.byref(buf))
            kind = C.cast(buf, C.POINTER(integer))[0]
            if observed and kind in (2, 3, 4, 5, 6):
                with open(observed, "a") as out:
                    out.write(f"{kind}\n")
            elif kind in (2, 4):
                print(kind, flush=True)
        time.sleep(0.033)


def fixture(root, output):
    media = root / "media/usr"
    audio = root / "audio/usr"
    libs = media / "lib/x86_64-linux-gnu"
    alibs = audio / "lib/x86_64-linux-gnu"
    modules = audio / "lib/pulse-16.1+dfsg1/modules"
    with tempfile.TemporaryDirectory(dir=root) as tmp, ExitStack() as resources:
        work = Path(tmp)
        env = dict(
            os.environ,
            HOME=tmp,
            XDG_RUNTIME_DIR=tmp,
            DISPLAY=":172",
            XAUTHORITY=str(work / "xauth"),
            PULSE_SERVER=f"unix:{work}/pulse.sock",
            LD_LIBRARY_PATH=":".join(
                map(
                    str,
                    [
                        libs,
                        libs / "blas",
                        libs / "lapack",
                        alibs,
                        alibs / "pulseaudio",
                        modules,
                    ],
                )
            ),
        )

        def run(args, **kw):
            return sp.run(args, env=env, check=True, timeout=20, **kw)

        def child(args, **kw):
            p = sp.Popen(args, env=env, **kw)

            def stop():
                if p.poll() is None:
                    p.terminate()
                    try:
                        p.wait(timeout=3)
                    except sp.TimeoutExpired:
                        p.kill()
                p.wait()

            resources.callback(stop)
            return p

        assert not Path("/tmp/.X11-unix/X172").exists()
        (work / "xauth").touch(mode=0o600)
        run(["xauth", "-q"], input=f"add :172 . {secrets.token_hex(16)}\n", text=True)
        display = child(
            [
                "Xvfb",
                ":172",
                "-screen",
                "0",
                "320x180x24",
                "-auth",
                env["XAUTHORITY"],
                "-nolisten",
                "tcp",
            ]
        )
        config = work / "pulse.pa"
        config.write_text(
            f"load-module module-native-protocol-unix socket={work}/pulse.sock\nload-module module-null-sink sink_name=owned rate=48000 channels=2\n"
        )
        pulse = child(
            [
                audio / "bin/pulseaudio",
                "--daemonize=no",
                "--exit-idle-time=-1",
                "--use-pid-file=no",
                "--disallow-exit",
                "--dl-search-path",
                modules,
                "-nF",
                config,
            ]
        )
        for _ in range(100):
            if (work / "pulse.sock").exists() and Path("/tmp/.X11-unix/X172").exists():
                break
            assert pulse.poll() is None and display.poll() is None
            time.sleep(0.05)
        target = child([sys.executable, __file__, "window"], stdout=sp.PIPE, text=True)
        hwnd = target.stdout.readline().strip()
        tool = media / "bin/xdotool"
        run([tool, "key", "--window", hwnd, "a"])
        run([tool, "click", "--window", hwnd, "1"])
        assert {target.stdout.readline().strip(), target.stdout.readline().strip()} == {
            "2",
            "4",
        }
        print("Private X11 window observed KeyPress and ButtonPress", flush=True)
        tone = child(
            [
                media / "bin/ffmpeg",
                "-nostdin",
                "-v",
                "error",
                "-re",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-f",
                "pulse",
                "-device",
                "owned",
                "test-tone",
            ]
        )
        time.sleep(0.4)
        assert tone.poll() is None
        if str(output) == "serve":
            env.update(
                SUNSHINE_SSH_FIXTURE="1",
                SUNSHINE_TEST_XEVENTS=str(work / "selected-events"),
                SUNSHINE_CAPTURE_SINK="owned",
                SUNSHINE_CAPTURE_DISPLAY=":172",
                SUNSHINE_FFMPEG=str(media / "bin/ffmpeg"),
                SUNSHINE_XDOTOOL=str(tool),
            )
            server = child(
                [
                    root / "sunshine-host",
                    work / "host",
                    "49589",
                    sys.executable,
                    __file__,
                    "window",
                ]
            )
            assert server.wait(timeout=120) == 0
            events = work / "selected-events"
            if events.exists():
                print(
                    "Selected X events " + ",".join(events.read_text().splitlines()),
                    flush=True,
                )
            return
        with output.open("xb") as out:
            run(
                [
                    root / "x11-media",
                    media / "bin/ffmpeg",
                    ":172",
                    env["PULSE_SERVER"],
                    "owned",
                ],
                stdout=out,
            )
        print(f"Private capture size {output.stat().st_size} bytes", flush=True)


if __name__ == "__main__":
    if sys.argv[1] == "window":
        window()
    else:
        fixture(Path(sys.argv[1]), Path(sys.argv[2]))
