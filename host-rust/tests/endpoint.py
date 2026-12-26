# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Check an explicitly selected idle endpoint using only two owned renderers."""

import argparse
import array
import math
import os
from pathlib import Path
import subprocess as sp
import time


def run(build, endpoint):
    helper = build / "process-audio.exe"
    rows = sp.check_output([helper, "--endpoints"]).decode().splitlines()
    [(device, active, name)] = [
        r.split("\t") for r in rows if r.split("\t")[0] == endpoint
    ]
    if active != "0":
        raise RuntimeError("other render sessions already active")
    env = dict(
        os.environ,
        SUNSHINE_AUDIO_ENDPOINT=device,
        SUNSHINE_TEST_RENDER=name,
        SUNSHINE_TEST_ALTERNATE_TONE="1",
    )

    def start(rate):
        p = sp.Popen(
            [build / "examples/tone.exe"],
            env=dict(env, SUNSHINE_TEST_RATE=str(rate)),
            stdout=sp.PIPE,
            stderr=sp.PIPE,
        )
        if p.stdout.readline().strip() != str(p.pid).encode():
            p.wait()
            raise RuntimeError("owned tone failed to start")
        return p

    def stop(p):
        p.terminate()
        p.wait()

    ok = True
    for rate in (44100, 48000):
        p = start(rate)
        try:
            cap = sp.run(
                [helper, str(p.pid), "3"],
                env=env,
                capture_output=True,
                timeout=10,
                check=True,
            )
            samples = array.array("f", cap.stdout)[::2]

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

            a, b, noise = map(amplitude, (440, 880, 1300))
            ok &= min(a, b) > max(0.0001, noise * 8)
            print(
                f"Render rate {rate}, capture frames {len(samples)}, amplitude 440/880/1300 Hz {a:.6f}/{b:.6f}/{noise:.6f}"
            )
            assert len(samples) == 144000
            if rate == 48000:
                guard = sp.Popen(
                    [helper, str(p.pid), "stream"],
                    env=env,
                    stdout=sp.DEVNULL,
                    stderr=sp.PIPE,
                )
                try:
                    time.sleep(0.2)
                    assert guard.poll() is None
                    other = start(rate)
                    try:
                        assert guard.wait(timeout=4) != 0
                        assert b"another active render session" in guard.stderr.read()
                    finally:
                        stop(other)
                    fresh = sp.run(
                        [helper, str(p.pid), "1"],
                        env=env,
                        capture_output=True,
                        check=True,
                        timeout=6,
                    )
                    assert len(fresh.stdout) == 48000 * 8
                    print(
                        "Second owned renderer stopped capture; reopening original endpoint returned 48000 stereo frames"
                    )
                finally:
                    if guard.poll() is None:
                        stop(guard)
        finally:
            stop(p)
    assert ok, "endpoint tone absent"


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("build", type=Path)
    p.add_argument("endpoint")
    args = p.parse_args()
    run(args.build.resolve(), args.endpoint)
