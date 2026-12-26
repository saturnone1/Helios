# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Characterize packet-sized AMF access units on generated pictures, without desktop capture."""
import hashlib
import json
from pathlib import Path
import random
import re
import subprocess
import sys

ffmpeg, report = map(Path,sys.argv[1:])
w, h, frames, bits = 640, 360, 72, 32000
noise = random.Random(105).randbytes(w*h)
raw = bytearray()
for i in range(frames):
    offset = i*31
    raw.extend(noise[offset:]+noise[:offset])
    raw.extend(bytes([96+i])*(w*h//4))
    raw.extend(bytes([160-i])*(w*h//4))

results = []
for codec, delimiter in [("h264", 9), ("hevc", 35)]:
    for name, extra in [
        ("driver-default", []),
        ("max-au", ["-max_au_size", str(bits)]),
        ("max-au-hrd", ["-max_au_size", str(bits), "-enforce_hrd","1"]),
        ("max-au-hrd-vbv", ["-max_au_size",str(bits),"-enforce_hrd","1","-bufsize",str(bits),"-maxrate","1000k"]),
        ("max-au-hrd-vbv-skip", ["-max_au_size",str(bits),"-enforce_hrd","1","-bufsize",str(bits),"-maxrate","1000k",("-frame_skipping" if codec=="h264" else "-skip_frame"),"1"]),
    ]:
        args = [ffmpeg, "-v","error","-f","rawvideo","-pix_fmt","yuv420p","-s","640x360","-r","30","-i","pipe:0","-c:v",codec+"_amf","-usage","ultralowlatency","-rc","cbr","-b:v","1000k","-bf","0","-g","30",*extra,"-f",codec,"pipe:1"]
        proc=subprocess.run(args,input=raw,capture_output=True,timeout=25)
        if proc.returncode:
            results.append(dict(codec=codec,mode=name,encoder_exit=proc.returncode,detail=proc.stderr.decode(errors="replace")[:600]))
            continue
        data=proc.stdout
        starts=[m.start() for m in re.finditer(b"\x00\x00(?:\x00)?\x01",data) if ((data[m.end()] & 31) if codec=="h264" else ((data[m.end()] >> 1)&63))==delimiter]
        assert starts and starts[0]==0
        sizes=[b-a for a,b in zip(starts,starts[1:]+[len(data)])]
        assert 0 < len(sizes) <= frames, (codec,name,len(sizes),sizes[:9])
        results.append(dict(codec=codec,mode=name,requested_bits=None if not extra else bits,frames=len(sizes),largest_au_bytes=max(sizes),over_4000_bytes=sum(n>bits//8 for n in sizes),coded_sha256=hashlib.sha256(data).hexdigest()))
report.write_text(json.dumps(results,indent=2))
for r in results:
    print(r["codec"],r["mode"],r.get("frames"),r.get("largest_au_bytes"),r.get("over_4000_bytes"),r.get("detail","")[:120])
