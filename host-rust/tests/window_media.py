# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Measure WGC and process loopback on this fixture's own moving HWND and tone."""

import argparse
import array
import ctypes
import hashlib
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def target(root):
    import tkinter as tk

    if (root / "slow-window").exists():
        import time
        time.sleep(1.5)
    if (root / "absent-window").exists():
        import time
        time.sleep(12)
        return
    display_test = (root / "monitor-pattern").exists()
    if display_test:
        ctypes.windll.user32.SetProcessDPIAware()
    gui = tk.Tk()
    def close_window():
        ignoring = (root / "ignore-close").exists()
        with (root / "close-request.txt").open("a", encoding="utf-8") as out:
            print("ignored" if ignoring else "closed", os.getpid(), file=out)
        if not ignoring:
            gui.destroy()

    gui.protocol("WM_DELETE_WINDOW", close_window)
    gui.title("Sunshine owned capture fixture")
    canvas = tk.Canvas(gui, width=320, height=180, bg="#302040")
    canvas.pack()
    bar = canvas.create_rectangle(0, 0, 40, 180, fill="orange")

    ramp = (root / "sdr-ramp").exists()
    if ramp:
        for index, shade in enumerate((32, 80, 144, 208)):
            color = f"#{shade:02x}{shade:02x}{shade:02x}"
            canvas.create_rectangle(index * 80, 0, (index + 1) * 80, 180, fill=color, outline="")
    if os.getenv("SUNSHINE_APP_ID"):
        import json
        keys = ("APP_ID", "APP_NAME", "CLIENT_WIDTH", "CLIENT_HEIGHT", "CLIENT_FPS", "CLIENT_HDR", "CLIENT_GCMAP", "CLIENT_HOST_AUDIO", "CLIENT_ENABLE_SOPS", "CLIENT_AUDIO_CONFIGURATION")
        (root / "launch-env.json").write_text(json.dumps({k: os.getenv("SUNSHINE_" + k) for k in keys}))

    def animate(frame):
        canvas.coords(bar, (frame * 7) % 280, 0, (frame * 7) % 280 + 40, 180)
        gui.after(30, animate, frame + 1)

    if display_test:
        gui.overrideredirect(True)
        gui.attributes("-topmost", True)
        width, height = gui.winfo_screenwidth(), gui.winfo_screenheight()
        gui.geometry(f"{width}x{height}+0+0")
        canvas.configure(bg="#785028", borderwidth=0, highlightthickness=0)
        canvas.pack(fill="both", expand=True)
        canvas.itemconfigure(bar, fill="#285078", outline="")

        def animate(frame):
            canvas.coords(bar, 0, 0, width * (2 + frame % 12) // 16, height)
            gui.after(65, animate, frame + 1)

        gui.after(12000, gui.destroy)
        (root / "screen-size").write_text(f"{width}x{height}")
    elif (root / "resize").exists():

        def resize():
            gui.geometry("480x270")
            gui.after(
                100,
                lambda: (root / f"resized-{os.getpid()}").write_text(
                    f"{gui.winfo_width()}x{gui.winfo_height()}"
                ),
            )

        gui.after(2000, resize)
    animate(0)
    gui.update()
    hwnd = int(gui.wm_frame(), 0)
    from ctypes import wintypes

    ui = ctypes.windll.user32
    class MonitorInfo(ctypes.Structure):
        _fields_ = [("size", wintypes.DWORD), ("bounds", wintypes.RECT), ("work", wintypes.RECT), ("flags", wintypes.DWORD), ("device", wintypes.WCHAR * 32)]
    ui.MonitorFromWindow.argtypes = [wintypes.HWND, wintypes.DWORD]
    ui.MonitorFromWindow.restype = wintypes.HANDLE
    ui.GetMonitorInfoW.argtypes = [wintypes.HANDLE, ctypes.POINTER(MonitorInfo)]
    info = MonitorInfo()
    info.size = ctypes.sizeof(info)
    if ui.GetMonitorInfoW(ui.MonitorFromWindow(hwnd, 0), ctypes.byref(info)):
        (root / "fixture-output.txt").write_text(info.device)
    proc_type = ctypes.WINFUNCTYPE(
        ctypes.c_ssize_t, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM
    )
    ui.SetWindowLongPtrW.argtypes = [wintypes.HWND, ctypes.c_int, ctypes.c_void_p]
    ui.SetWindowLongPtrW.restype = ctypes.c_void_p
    ui.CallWindowProcW.argtypes = [
        ctypes.c_void_p,
        wintypes.HWND,
        wintypes.UINT,
        wintypes.WPARAM,
        wintypes.LPARAM,
    ]
    ui.CallWindowProcW.restype = ctypes.c_ssize_t

    @proc_type
    def observe(window, message, wparam, lparam):
        if (
            message in (0x100, 0x101, 0x200, 0x201, 0x202)
            and (root / "measure-events").exists()
        ):
            with (root / "target-events.txt").open("a") as log:
                log.write(f"{message}\\n")
        if message in (0x100, 0x101, 0x201, 0x202) and (root / "measure-owned-input").exists():
            with (root / "owned-input.txt").open("a", encoding="ascii") as log:
                log.write(f"{message} {int(wparam)}\n")
        if (message, wparam, lparam) in ((0x100, 65, 1), (0x201, 1, 65537)):
            print(f"target {message}", flush=True)
        return ui.CallWindowProcW(original, window, message, wparam, lparam)

    original = ui.SetWindowLongPtrW(hwnd, -4, ctypes.cast(observe, ctypes.c_void_p))
    assert original
    if (root / "tone-path").exists():
        subprocess.Popen(
            [(root / "tone-path").read_text()],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    print(hwnd, flush=True)
    gui.mainloop()


def measure(ffmpeg, build):
    with tempfile.TemporaryDirectory() as tmp:
        child = subprocess.Popen(
            [sys.executable, __file__, "--target", tmp],
            stdout=subprocess.PIPE,
            text=True,
        )
        try:
            hwnd = int(child.stdout.readline())
            pid = ctypes.c_ulong()
            ctypes.windll.user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            assert pid.value == child.pid
            for msg, key, data in ((0x100, 65, 1), (0x201, 1, 65537)):
                assert ctypes.windll.user32.PostMessageW(hwnd, msg, key, data)
                assert child.stdout.readline().strip() == f"target {msg}"
            print("Owned HWND received WM_KEYDOWN and WM_LBUTTONDOWN", flush=True)
            tone = subprocess.Popen(
                [build / "examples/tone.exe"], stdout=subprocess.PIPE, text=True
            )
            try:
                ready = tone.stdout.readline().strip()
                assert ready.isdecimal()
                print("WASAPI render endpoint opened", flush=True)
                audio = subprocess.run(
                    [build / "process-audio.exe", ready, "2"],
                    capture_output=True,
                    timeout=10,
                )
            finally:
                tone.terminate()
                tone.wait()
            if audio.returncode:
                print("Audio error:", audio.stderr.decode(errors="replace"), flush=True)
            else:
                opus = subprocess.run(
                    [
                        ffmpeg,
                        "-v",
                        "error",
                        "-f",
                        "f32le",
                        "-ar",
                        "48000",
                        "-ac",
                        "2",
                        "-i",
                        "pipe:0",
                        "-c:a",
                        "libopus",
                        "-f",
                        "opus",
                        "pipe:1",
                    ],
                    input=audio.stdout,
                    capture_output=True,
                    check=True,
                ).stdout
                pcm = subprocess.run(
                    [
                        ffmpeg,
                        "-v",
                        "error",
                        "-i",
                        "pipe:0",
                        "-f",
                        "s16le",
                        "-ac",
                        "1",
                        "pipe:1",
                    ],
                    input=opus,
                    capture_output=True,
                    check=True,
                ).stdout
                samples = array.array("h", pcm)

                def power(freq):
                    return abs(
                        sum(
                            x
                            * complex(
                                math.cos(i * freq * math.tau / 48000),
                                math.sin(i * freq * math.tau / 48000),
                            )
                            for i, x in enumerate(samples)
                        )
                    ) / len(samples)

                at_tone = power(440)
                print(
                    f"Opus decoded samples={len(samples)} amplitude440={at_tone:.2f} amplitude880={power(880):.2f}",
                    flush=True,
                )
                tone_detected = at_tone > 10 and at_tone > 8 * power(880)
            successes = 0
            for encoder in ("h264_amf", "libx264"):
                encoded = subprocess.run(
                    [build / "window-video.exe", ffmpeg, str(hwnd), "30", encoder],
                    capture_output=True,
                    timeout=20,
                )
                log = encoded.stderr.decode(errors="replace")
                for line in log.splitlines():
                    if any(
                        tag in line.lower()
                        for tag in (
                            "adapter",
                            "device name",
                            "radeon",
                            "error",
                            "failed",
                        )
                    ):
                        print(line)
                if encoded.returncode:
                    print(f"{encoder}: unavailable", flush=True)
                    continue
                frames = subprocess.run(
                    [
                        ffmpeg,
                        "-v",
                        "error",
                        "-f",
                        "h264",
                        "-i",
                        "pipe:0",
                        "-pix_fmt",
                        "gray",
                        "-f",
                        "rawvideo",
                        "pipe:1",
                    ],
                    input=encoded.stdout,
                    capture_output=True,
                    check=True,
                ).stdout
                size = 320 * 180
                distinct = len(
                    {
                        hashlib.sha256(frames[n : n + size]).digest()
                        for n in range(0, len(frames), size)
                    }
                )
                print(
                    f"{encoder}: decoded {len(frames) // size} frames, {distinct} distinct",
                    flush=True,
                )
                assert len(frames) == 30 * size and distinct >= 5
                successes += 1
            assert successes and audio.returncode == 0 and tone_detected
        finally:
            child.terminate()
            child.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", type=Path)
    parser.add_argument("--ffmpeg", type=Path)
    parser.add_argument("--build", type=Path)
    args = parser.parse_args()
    if args.target:
        target(args.target)
    else:
        measure(args.ffmpeg, args.build)
