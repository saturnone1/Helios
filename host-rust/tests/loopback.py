# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
"""Exercise only child processes, portable settings and private loopback ports."""
import argparse
import concurrent.futures
import contextlib
import http.client
import os
from pathlib import Path
import queue
import random
import secrets
import socket
import subprocess
import tempfile
import threading
import xml.etree.ElementTree as ET

def ports():
    with contextlib.ExitStack() as resources:
        for _ in range(100):
            candidate = resources.enter_context(socket.socket())
            candidate.bind(("127.0.0.1", 0))
            base = candidate.getsockname()[1]
            if base > 65514:
                continue
            try:
                for port in (base-5, base+21):
                    resources.enter_context(socket.socket()).bind(("127.0.0.1", port))
            except OSError:
                continue
            return base
    raise RuntimeError("no port group available")

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--moonlight", type=Path)
    parser.add_argument("--rust-client", type=Path)
    parser.add_argument("--host", type=Path, default=Path("cmake-build-rust/release/sunshine-host.exe"))
    args = parser.parse_args()
    host = args.host.resolve()
    base = ports()
    with tempfile.TemporaryDirectory() as tmp, contextlib.ExitStack() as resources:
        root = Path(tmp)
        (root/"portable.dat").touch()
        def child(argv, **kwargs):
            p=subprocess.Popen(argv,cwd=root,**kwargs)
            def cleanup():
                if p.poll() is None:
                    p.kill()
                p.wait()
            resources.callback(cleanup)
            return p
        server = child([host, root/"profile", str(base)], stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
        events = queue.Queue()
        def read_events():
            for line in server.stdout:
                events.put(line.strip())
        threading.Thread(target=read_events,daemon=True).start()
        def event(prefix):
            value=events.get(timeout=20)
            while (prefix != "serverinfo" and value == "serverinfo") or value.startswith("pair "):
                value=events.get(timeout=20)
            assert value.startswith(prefix), value
            return value
        def command(value):
            server.stdin.write(value+"\n")
            server.stdin.flush()
        def request(path):
            conn=http.client.HTTPConnection("127.0.0.1",base,timeout=35)
            try:
                conn.request("GET",path)
                return ET.fromstring(conn.getresponse().read())
            finally:
                conn.close()
        event("ready ")
        info=request("/serverinfo")
        assert info.findtext("PairStatus")=="0" and info.findtext("ExternalPort")==str(base)
        event("serverinfo")
        for path in ["/launch","/applist","/resume","/cancel","/api/pin","/clipboard"]:
            assert request(path).get("status_code")=="403"
        generator=random.Random(4069)
        for _ in range(64):
            path="/"+generator.randbytes(12).hex()
            assert request(path).get("status_code")=="403"
        with socket.create_connection(("127.0.0.1",base+21)) as rtsp:
            rtsp.sendall(b"PLAY / RTSP/1.0\r\nCSeq: 81\r\n\r\n")
            response=rtsp.makefile("rb").read()
            assert b"454" in response and b"CSeq: 81" in response
        other=child([host,root/"collision",str(base)],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        assert other.wait(timeout=5)!=0
        print("PASS discovery, protected routes, missing RTSP reservation, bind collision",flush=True)
        if args.rust_client:
            wrong = child([args.rust_client.resolve(), "--pair", f"127.0.0.1:{base}", root/"wrong-pin-peer"],
                          stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            wrong.stdin.write(b"2748")
            wrong.stdin.close()
            key = event("pending ").split()[1]
            command("pin " + key + " malformed")
            event("invalid PIN")
            command("pin " + key + " 2749")
            event("decision true")
            assert wrong.wait(timeout=15) != 0
            command("pin " + key + " 2748")
            event("decision false")
            assert not (root/"profile/clients.pem").exists()
            print("PASS real peer rejected incorrect PIN; malformed and stale submissions did not enroll it",flush=True)
        if args.moonlight:
            env=dict(os.environ,QT_QUICK_BACKEND="software",QT_LOGGING_RULES="*.debug=false;*.info=false")
            pin=f"{secrets.randbelow(10000):04d}"
            ml=child([args.moonlight.resolve(),"pair",f"127.0.0.1:{base}","--pin",pin],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            event("serverinfo")
            while True:
                value=events.get(timeout=20)
                if value.startswith("pending "):
                    break
                assert value=="serverinfo",value
            command("pin "+value.split()[1]+" "+pin)
            event("decision true")
            event("authenticated pairchallenge")
            assert (root/"profile/clients.pem").exists()
            print("PASS portable C++ Moonlight PIN and authenticated TLS pairchallenge",flush=True)
            # The desktop CLI waits on a success dialog. Close only this child window.
            import ctypes
            import time
            ui=ctypes.windll.user32
            from ctypes import wintypes
            visit=ctypes.WINFUNCTYPE(wintypes.BOOL,wintypes.HWND,wintypes.LPARAM)
            @visit
            def close_child(hwnd,_):
                pid=wintypes.DWORD()
                ui.GetWindowThreadProcessId(hwnd,ctypes.byref(pid))
                if pid.value==ml.pid and ui.IsWindowVisible(hwnd):
                    ui.PostMessageW(hwnd,0x10,0,0)
                return True
            time.sleep(1)
            ui.EnumWindows(close_child,0)
            try:
                ml.wait(timeout=5)
            except subprocess.TimeoutExpired:
                ml.kill()
                ml.wait()
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            def submit():
                return pool.submit(request,"/pair?phrase=getservercert")
            f=submit()
            key=event("pending ").split()[1]
            assert f.result().get("status_code")=="408"
            command("approve "+key)
            event("decision false")
            a=submit()
            key=event("pending ").split()[1]
            b=submit()
            event("pending ")
            command("approve "+key)
            event("decision true")
            assert a.result().get("status_code")=="501"
            command("quit")
            assert b.result().get("status_code")=="503"
        assert server.wait(timeout=5)==0
        assert (root/"profile/trust.v1").read_text().strip()=="[]"
        for force in (True,False):
            restart=child([host,root/"profile",str(base)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
            assert restart.stdout.readline().startswith("ready ")
            assert request("/serverinfo").findtext("uniqueid")==info.findtext("uniqueid")
            if args.moonlight:
                listing=child([args.moonlight.resolve(),"list",f"127.0.0.1:{base}"],env=env,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
                output,_=listing.communicate(timeout=20)
                assert listing.returncode==0 and b"Desktop" in output
                print("PASS legacy Moonlight list returned Desktop after profile reopen",flush=True)
            if force:
                restart.kill()
            else:
                restart.stdin.close()
            restart.wait(timeout=5)
        print("PASS forced child exit, socket and lock reacquisition, stable UUID")
        print("PASS concurrent admission, timeout, late approval and shutdown")
if __name__=="__main__":
    main()
