# License, source and notices

[한국어](license-and-notices.ko.md)

- Helios is licensed under **GPL-3.0-only**; see [LICENSE](../LICENSE) (identical to upstream's text).
- Upstream copyright and license notices are retained. This is a modified version of Sunshine; the changes are listed
  in [NOTICE](../NOTICE) and recorded commit by commit in the Git history. Files written for this fork carry an SPDX
  `GPL-3.0-only` header.
- Third-party components and their licenses: [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) and, for the Rust
  program, [host-rust/THIRD_PARTY_LICENSES.md](../host-rust/THIRD_PARTY_LICENSES.md).
- **If you receive or distribute a Helios binary:** the complete corresponding source is the Git revision of
  [saturnone1/Helios](https://github.com/saturnone1/Helios) that the binary was built from. Anyone who distributes
  a binary must offer that source under section 6 of the GPL (for example, ship the source archive with it or link
  to the exact tag, and keep this offer valid), and must keep LICENSE, NOTICE and the third-party notices with it.
  Binaries may also contain FFmpeg and other libraries under their own terms; see the notices file.
- **Check before you distribute a binary.** The default FFmpeg bundle this build links is configured with
  `--enable-gpl` and static x264 and x265, so the binary is a GPL work. The licenses of some bundled libraries and
  of the FFmpeg bundle you actually use were not fully verified, and `libvirtualhid` includes source-available
  parts that are not open source. Read the "Verified" column of [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)
  and the texts in [licenses/third-party](../licenses/third-party), and check your own build, first.
- Names: Sunshine and its logo belong to their owners. Helios uses its own name and icon and does not use the
  Sunshine logo as its brand. Moonlight, NVIDIA, AMD, Intel, Windows, Steam and other names appear only to describe
  compatibility.
