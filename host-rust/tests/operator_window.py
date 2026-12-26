# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Drive two independent loopback peers against the actual Windows operator window."""
import argparse
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import xml.etree.ElementTree as ET

from loopback import ports


def main():
    parser = argparse.ArgumentParser()
    for arg in ("payload", "client"):
        parser.add_argument("--" + arg, type=Path, required=True)
    args = parser.parse_args()
    port = ports()
    url = f"http://127.0.0.1:{port}"
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        legacy = root / "legacy"
        legacy.mkdir()
        (legacy / "sunshine.conf").write_text("sunshine_name = Migrated Fixture\n")
        (legacy / "apps.json").write_text('{"apps":[{"name":"Fixture app"}]}')
        (legacy / "sunshine_state.json").write_text('{"root":{"named_devices":[{"name":"Disabled peer","enabled":"false"}]}}')
        pin = f"{secrets.randbelow(10000):04d}"
        gui = subprocess.Popen(["powershell.exe", "-NoProfile", "-STA", "-File",
                                Path(__file__).with_name("operator-window.ps1").resolve(),
                                args.payload.resolve(), root, str(port)],
                               env=dict(os.environ, SUNSHINE_FIXTURE_PIN=pin, SUNSHINE_FIXTURE_PYTHON=sys.executable))
        try:
            for _ in range(100):
                if gui.poll() is not None:
                    raise RuntimeError("Window exited before host startup")
                try:
                    urllib.request.urlopen(url + "/serverinfo", timeout=1).close()
                    break
                except urllib.error.URLError:
                    time.sleep(0.1)
            with subprocess.Popen([args.client.resolve(), "--pair", f"127.0.0.1:{port}", root/"peer"],
                                  stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as peer:
                try:
                    peer.stdin.write(pin.encode())
                    peer.stdin.close()
                    # Let the real client own the first pending registration.
                    for _ in range(100):
                        if (root / "first-pending").exists():
                            break
                        time.sleep(0.1)
                    with urllib.request.urlopen(url + "/pair?phrase=getservercert&uniqueid=SecondDevice", timeout=35) as r:
                        assert ET.fromstring(r.read()).get("status_code") == "403"
                    assert peer.wait(timeout=10) == 0
                finally:
                    if peer.poll() is None:
                        peer.kill()
            for _ in range(100):
                if (root / "capture-ready").exists():
                    break
                time.sleep(0.1)
            capture = subprocess.run([args.client.resolve(), "--capture-app", f"127.0.0.1:{port}", root/"peer", "1", root/"capture"], capture_output=True, timeout=25)
            (root/"capture-ended").touch()
            assert gui.wait(timeout=80) == 0, (root/"error").read_text() if (root/"error").exists() else "GUI process failed"
            assert capture.returncode == 0
            assert (root/"profile/clients.pem").exists()
            print((root/"window.log").read_text(encoding="utf-8"))
            print("PASS native window two requests, selected decline, cleared PIN, verified enrollment, invalid/save/import/restart/rollback, HTTP health, capture and expired grant")
        finally:
            if gui.poll() is None:
                gui.kill()
            gui.wait()


if __name__ == "__main__":
    main()
