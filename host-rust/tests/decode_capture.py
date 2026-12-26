# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Verify moving frames and measured 440 Hz tone from the private Linux capture."""

import array
import hashlib
import math
import subprocess
import sys

ffmpeg, path = sys.argv[1:]


def decode(*args):
    return subprocess.check_output([ffmpeg, "-v", "error", "-i", path, *args, "pipe:1"])


video = decode("-an", "-pix_fmt", "gray", "-f", "rawvideo")
frame_bytes = 320 * 180
assert len(video) % frame_bytes == 0
frames = len(video) // frame_bytes
distinct = len(
    {
        hashlib.sha256(video[i : i + frame_bytes]).digest()
        for i in range(0, len(video), frame_bytes)
    }
)
samples = array.array("h", decode("-vn", "-ac", "1", "-ar", "48000", "-f", "s16le"))


def amplitude(hz):
    return abs(
        sum(
            v
            * complex(
                math.cos(i * hz * math.tau / 48000), math.sin(i * hz * math.tau / 48000)
            )
            for i, v in enumerate(samples)
        )
    ) / len(samples)


target = amplitude(440)
harmonic = amplitude(880)
print(
    f"H.264 frames={frames} distinct={distinct}; Opus mono samples={len(samples)} amplitude440={target:.1f} amplitude880={harmonic:.1f}"
)
assert frames >= 55 and distinct >= 30 and target > 50 and target > harmonic * 8
