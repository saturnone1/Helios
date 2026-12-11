# Host transfer protocol v1

A host operator starts Sunshine and approves the peer using the existing pairing flow. For each launch the host prints `transfer-session <id>`. The ID is the lowercase SHA-256 of the raw 16-byte launch key. A request requires the pinned client certificate that owns that launch and a running stream for that generation. Grants and operation history expire with the launch. The operator may grant a file or a destination after PLAY through the host's local standard input.

```text
grant-source <id> <absolute file path>
grant-destination <id> <absolute directory path>
grant-move-source <id> <absolute file path>
```

Check for `transfer-grant true`. A new launch starts with empty grants. A grant cannot change during a file operation. Only Windows supports the separately removable source grant. Each command addresses one launch even when the same certificate owns several launches.

Send one HTTP/1.1 POST per request to `/transfer/v1/<command>?session=<id>&op=<nonce>` on the existing paired HTTPS listener. Supply an explicit Content-Length, including zero. The nonce is 32 lowercase hex digits. Fields go in the query, bytes in the body. One operation transfers one regular file. Names are hex-encoded UTF-8 basenames of at most 200 bytes, using letters, numbers, spaces, underscores, dots and hyphens. The host rejects hidden names, reserved devices, trailing dots/spaces, and path components. The client never supplies a host directory. A live session permits one in-progress file and 256 recorded completions, with a 1 GiB per-file limit and 64 KiB chunk limit.

| Command | Fields or body | HTTP 200 response |
| --- | --- | --- |
| capabilities | none | Space-separated supported grant-dependent Move tokens |
| put-begin | name, decimal size, lowercase sha256, optional mode=move | Empty |
| put-chunk | decimal offset, raw body | Empty after write and readback |
| put-commit | none | Verified SHA-256 |
| get-begin | name, optional mode=move | ASCII decimal size |
| get-chunk | decimal offset | Raw bytes up to 65536 |
| get-finish | none | SHA-256 of bytes delivered |
| move-ack | sha256, body exactly durably-committed-delete-source | SHA-256 after source disposition |
| cancel | none | Empty after dropping operation |
| text-from-host | empty body | Plain UTF-8 |
| text-to-host | plain UTF-8 body | Empty |

Clients retry the last chunk at the same offset. Upload retries must carry identical bytes. The same generation and operation ID can replay a successful completion. Start a fresh operation after cancellation. Non-200 replies include a short ASCII reason, including forbidden, invalid, offset, integrity, incomplete, conflict, source-changed, move-unavailable and publication-uncertain. After uncertainty retain the original. Successful native file-manager operations use ordinary remote input without bridge commands.

Windows opens descendants relative to pinned directory handles with reparse traversal disabled. Staging uses a random exclusively created file and handle-relative no-replace rename. A pending deletion removes abandoned stages on ordinary close. An abrupt termination between clearing the disposition and rename can leave a private part file. Linux uses no-follow directory traversal, O_TMPFILE, a no-replace link into the pinned directory, and file and directory fsync. Unsupported filesystems return an error. No transfer overwrites an existing entry.

Copy is the default. Only a Linux destination grant advertises durable-put. Only a Windows removable source grant advertises removable-get. The Windows host denies concurrent write/delete sharing, retains the file identity, issues the digest after all bytes are read, and compares a second full handle-based hash before a consent-bearing acknowledgement can delete the source. It checks the stream stop flag again before setting file disposition. The destination client is responsible for truthful durable acknowledgement and digest verification. An absent acknowledgement preserves the file. Linux host-source deletion and Windows durable-put are unavailable.

Windows accepts only the native plain-text clipboard formats and locale while the clipboard is open. X11 queries the current CLIPBOARD owner on the configured private display, validates its advertised TARGETS and reads bounded UTF8_STRING. An explicit send becomes a selection owner and serves only the posted text. File formats and mixed objects decline both directions. There is no inter-pane flush or polling of clipboard changes. Two panes on one Windows window station or one X display share that OS clipboard, so the most recent native copy on that desktop wins.

## Verification on 2026-12-11

The Windows build used the UCRT64 environment documented in REPORT.ko.md and the following command. It passed rustfmt, Clippy with warnings denied, default tests and release build. Default tests include streaming 65539 distinctively filled bytes through four independent grant sets, replay, cancellation cleanup, collision preservation, Korean filenames, revoked generations, and Windows guarded Move acknowledgement and retained-source checks.

```powershell
C:\msys64\msys2_shell.cmd -defterm -here -no-start -ucrt64 -c "cd host-rust && bash verify.sh"
```

Windows release sunshine-host.exe SHA-256 is 6d3f71e6d03db05ffac02a7426193c4655b5bc6cf289a5a9f3e553851f333989. The isolated Windows clipboard test was also invoked explicitly with cargo test --locked --bin sunshine-host text_clipboard::tests::private_station -- --ignored --exact --test-threads=1. CreateWindowStationW returned Windows error 5 before the fixture accessed the clipboard. Windows Explorer native copy/paste, physical console input and a Windows-host interactive four-pane run were not verified.

The Linux build used Cpp2Rust-Pilot WSL, Rust 1.100.0 and libssl-dev 3.0.13-0ubuntu3.18 extracted into a disposable directory. From host-rust:

```bash
export OPENSSL_STATIC=1 OPENSSL_LIB_DIR=/tmp/item113-deps/root/usr/lib/x86_64-linux-gnu
export OPENSSL_INCLUDE_DIR=/tmp/item113-deps/root/usr/include CFLAGS=-I/tmp/item113-deps/root/usr/include/x86_64-linux-gnu
export CARGO_TARGET_DIR=/tmp/cmake-build-transfer113
cargo fmt --check
cargo clippy --ignore-rust-version --locked --all-targets -- -D warnings
cargo test --locked --ignore-rust-version
cargo build --release --locked --ignore-rust-version --bin sunshine-host
```

The private_selection_formats ignored test ran separately in its own Xauthority-protected Xvfb on :243 with TCP disabled, using --exact x_selection::tests::private_selection_formats --ignored. It verified that the second plain-text write was visible to the next reader, and that an owner offering both UTF8_STRING and text/uri-list survived both explicit commands. Linux file tests also replaced a granted directory path with a symlink and verified that publication remained inside the original directory handle.

Final Linux release SHA-256 is b556ffc02fe601c6b925c874543cd0230bdcf171f142d415fc6fc2fcecd67015. The independent verifier reported four PCManFM copy/move pairs, hash and clipboard-ownership assertions, and mixed-object paste on the earlier corrected xdotool build 25028d2d5f2e5132e0a6720baeea518fedfe275e027389e586cee807db9489ab, built on dirty base 95186a1faa7536ae43472f1aab5101bf992225cd. Subsequent host changes added generation revocation and staged readback and retained the same xdotool path. The host unit tests use real OS files through the command dispatcher. They do not exercise the client window or establish changed-line coverage. The interactive client results belong to the independent workstation fixture.
