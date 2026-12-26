# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Repeat ordinary paired media captures on disposable copies of a synthetic diagnostic profile."""
import argparse
import json
import os
from pathlib import Path
import random
import re
import shutil
import socket
import subprocess
import tempfile
import time
from urllib.request import urlopen


def free_ports():
    for base in random.sample(range(24000, 59000), 80):
        held = []
        try:
            for offset in [-5, 0, 1, 21]:
                s = socket.socket()
                held.append(s)
                s.bind(("127.0.0.1", base + offset))
            return base
        except OSError:
            pass
        finally:
            for s in held:
                s.close()
    raise RuntimeError("No free local port group")


def copy_fixture(checkpoint, dst, base):
    config = json.loads(checkpoint.read_text())
    src = Path(config["root"])
    settings = json.loads((src / "stream-settings.json").read_text())
    media = settings["current"]
    assert media["encoder"] == "amdvce" and media["lan_encryption_mode"] == 1
    for name in ("sunshine-sandbox-v1.lock", "host.id", "hostname", "trust.v1", "identity.pem", media["credentials_file"], media["file_state"], media["pkey"], media["cert"]):
        assert Path(name).name == name
        shutil.copyfile(src / name, dst / name)
    cat = json.loads((src / media["file_apps"]).read_text())
    def relocate(obj):
        if isinstance(obj, dict):
            return {k: relocate(v) for k, v in obj.items()}
        if isinstance(obj, list):
            return [relocate(v) for v in obj]
        if isinstance(obj, str):
            if Path(obj).name == "window_media.py":
                return str(Path(__file__).with_name("window_media.py").resolve())
            return obj.replace(str(src), str(dst)).replace(src.as_posix(), dst.as_posix())
        return obj
    cat = relocate(cat)
    cat["previous"] = None
    settings = relocate(settings)
    settings["previous"] = None
    settings["current"].update(port=base, bind_address="127.0.0.1", address_family="ipv4")
    assert Path(media["file_apps"]).name == media["file_apps"]
    (dst / media["file_apps"]).write_text(json.dumps(cat))
    (dst / "stream-settings.json").write_text(json.dumps(settings))
    for marker in ("sdr-ramp", "ignore-close"):
        (dst / marker).touch()
    if (src / "uploaded-covers").is_dir():
        shutil.copytree(src / "uploaded-covers", dst / "uploaded-covers")
    peer = dst / "peer"
    peer.mkdir()
    original = Path(config["peer"])
    shutil.copyfile(original / "identity.dpapi", peer / "identity.dpapi")
    new = f"127.0.0.1:{base}"
    shutil.copyfile(original / (config["target"].encode().hex() + ".cert"), peer / (new.encode().hex() + ".cert"))
    return peer, new, dst / media["log_path"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("checkpoint", type=Path)
    parser.add_argument("payload", type=Path)
    parser.add_argument("receiver", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--epochs", type=int, default=6)
    args = parser.parse_args()
    launcher = args.payload / "Sunshine-Operator.exe"
    ffmpeg = args.payload / "ffmpeg.exe"
    env = dict(os.environ, SUNSHINE_BROWSER_URL_ONLY="1", SUNSHINE_FFMPEG=str(ffmpeg))
    results = []
    with tempfile.TemporaryDirectory(prefix="sun105-readiness-") as private:
        root = Path(private)
        base = free_ports()
        peer, target, log = copy_fixture(args.checkpoint, root, base)
        for epoch in range(args.epochs):
            with subprocess.Popen([launcher, root, str(base)], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as host:
                try:
                    for _ in range(120):
                        if host.poll() is not None:
                            raise RuntimeError("Disposable launcher exited")
                        try:
                            with urlopen("http://" + target + "/serverinfo", timeout=.25) as res:
                                assert b"<hostname>" in res.read()
                            break
                        except OSError:
                            time.sleep(.1)
                    else:
                        raise RuntimeError("Discovery did not start")
                    for name, flags in [("cold-video", 3), ("warm-audio", 5), ("warm-video", 3)]:
                        output = root / f"capture-{epoch}-{name}"
                        offset = log.stat().st_size
                        start = time.monotonic()
                        process = subprocess.run([args.receiver, "--capture-app", target, peer, "2", output], capture_output=True, env=dict(env, SUN105_MEDIA_FLAGS=str(flags), SUN105_MEDIA_POLICY="7,1"), timeout=35)
                        stderr = process.stderr.decode(errors="replace")
                        cause = re.search(r"RTSP (?:PLAY|SETUP|ANNOUNCE) rejected or out of sequence \(status Some\(\d+\), request \d+\)", stderr)
                        video = output / "video.h264"
                        pcm = output / "audio.s16le"
                        colors = []
                        if video.is_file() and video.stat().st_size:
                            frame = subprocess.run([ffmpeg, "-v", "error", "-xerror", "-i",video,"-frames:v","1","-vf","scale=32:18","-pix_fmt","gray","-f","rawvideo","pipe:1"], capture_output=True, timeout=10)
                            if frame.returncode == 0 and len(frame.stdout) == 576:
                                colors = [frame.stdout[11*32+x] for x in [4,12,20,28]]
                        logtext = log.read_bytes()[offset:].decode(errors="replace")
                        events = re.findall(r"PLAY session S\d+ (?:ready after \d+ ms|failed after \d+ ms: [^\r\n]*)", logtext)
                        passed = process.returncode == 0 and len(colors)==4 and all(b>a+4 for a,b in zip(colors,colors[1:])) and pcm.is_file() and pcm.stat().st_size>0
                        row = dict(epoch=epoch+1,case=name,flags=flags,passed=passed,elapsed_ms=round((time.monotonic()-start)*1000),receiver_exit=process.returncode,reason=cause[0] if cause else None,play_events=events,swatches=colors,pcm_bytes=pcm.stat().st_size if pcm.exists() else 0)
                        results.append(row)
                        args.report.write_text(json.dumps(results,indent=2))
                        print(epoch+1,name,passed,events,flush=True)
                        time.sleep(2.4)
                finally:
                    if host.poll() is None:
                        subprocess.run(["taskkill","/PID",str(host.pid),"/T","/F"],capture_output=True,check=True)
            time.sleep(.5)
    assert all(row["passed"] for row in results)


if __name__ == "__main__":
    main()
