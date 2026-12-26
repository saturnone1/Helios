# Helios compared with Sunshine

[한국어](helios-vs-sunshine.ko.md) · [Architecture](architecture.md)

| Area | Sunshine (upstream) | Helios |
|---|---|---|
| Name and icons | Sunshine | Helios in the web UI (English and Korean text, title, icons), tray menu and notifications, Windows shortcut names, Linux launcher name, and the application icons. Internal names, paths, protocol and service names stay as in Sunshine |
| Sign-in screen / before login | Not provided as a setting | Optional hosting on Windows (service) and Linux X11 (session host) |
| Text clipboard exchange | Not in the upstream host | Windows and Linux host-side exchange for paired clients |
| Closed-network use | General-purpose defaults | `sunshine-offline.conf` profile, offline license and notice panel |
| Paired client revocation | Standard behavior | Keep-alive requests re-authorized after revocation, plus session hardening |
| Linux X11 output resize | Not included | Resizes the configured XRandR output |
| Web Home page | Release and update notices | Version, license and notices only (no online release check on Home) |
| Experimental Rust host | None | Separate `host-rust` program, not part of the standard build, incomplete |
| Core host, encoders, platform support | Maintained upstream | Same code base, merged with upstream v2026.1226.45032 |
| Support and releases | LizardByte, official | None from LizardByte. Provided as-is by this fork |
| License | GPL-3.0 | GPL-3.0-only, same LICENSE, upstream notices kept |

"Not provided" and "not included" mean not found in the upstream source at the compared revision. Helios does not
claim better streaming speed, quality or latency than Sunshine, because that has not been measured here.

Platform tables are in [compatibility.md](compatibility.md).
