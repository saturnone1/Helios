# Windows PIN and TLS interoperability

This is the first pairing milestone. The current host and subsequent measurements are documented in [GameStream host verification](STREAMING.md).

On 2026-12-11, the Rust host completed GameStream v7 PIN pairing with the Windows Moonlight binary whose SHA-256 is `c178c48f8979c50338fe1b5a4fcd1d3d199e812222e311436bc1c54eceef33c7`. The test used IPv4 loopback and disposable host and portable client directories on Windows 11 Pro build 26200. The release host SHA-256 is `08878e498835efce2c3712d0e179a763ee4c56c11d30999034ebeff2c93d1c6e`. It was built with Rust 1.100.1 for x86_64-pc-windows-gnu and links MSYS2 UCRT64 OpenSSL 3.6.5 through rust-openssl 0.10.82.

The host accepts a private stdin command `pin REQUEST_ID FOUR_DIGITS` for a pending registration. The client proves both knowledge of the PIN-derived AES key and possession of its RSA private key. The host writes the client certificate after verifying that proof. A new TLS connection must present an enrolled certificate. The host profile contains a private key and belongs in a directory accessible only to the fixture operator.

Under the MSYS2 UCRT64 shell and Rust environment described in REPORT.ko.md, run from host-rust:

```sh
bash verify.sh
python tests/loopback.py --moonlight C:/Projects/Workspaces/Display/dist/Moonlight/Moonlight.exe
```

Format and Clippy checks, five unit tests and the release build passed. The legacy client reached mTLS pairchallenge and listed Desktop after host restart using the saved profiles. The fixture also exercised abrupt host termination, rebind, admission timeout and concurrent pending registrations. See [wire test output](evidence/pin-loopback.log). Item 108 independently reported its Rust client completed pairing and returned Desktop ID 1 from a fresh client process. The peer result is operator-reported.

The catalog contains one Desktop entry. Authenticated launch, RTSP sessions, control, capture, encoded audio/video transport and target input have no successful integration path in this build. The installed AMD Radeon Graphics and RX 7900 XTX adapters were enumerated only. Media codecs, hardware encoding, device-loss recovery, latency and multi-session isolation have no measurements here.
