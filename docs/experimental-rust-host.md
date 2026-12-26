# Experimental Rust host

[한국어](experimental-rust-host.ko.md)

[`host-rust/`](../host-rust) is a separate, experimental program that re-implements part of the GameStream host in
Rust. It is not wired into the CMake build or CI, it does not replace the C++ host, and its own notes
([REPORT.ko.md](../host-rust/REPORT.ko.md)) list unfinished and unverified parts. Use the C++ host for real use.

Its management console, rendered from the `host-rust` source in a throwaway profile with made-up data (loopback
addresses only), looks like this. It still shows the Sunshine name, and part of the Korean view is untranslated.

| Home | PIN pairing |
|---|---|
| ![Rust console home](images/rust-console-en-home.png) | ![Rust console PIN pairing](images/rust-console-en-pin.png) |
