// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
use super::*;
use windows_sys::Win32::{
    Foundation::SetLastError,
    System::{DataExchange::*, Memory::*, StationsAndDesktops::*},
};
/// Execute alone in its own process. Create a private noninteractive station before any clipboard operation.
#[test]
#[ignore = "changes test process window station; run as a single exact test"]
fn private_station() {
    unsafe {
        let mut token = [0; 16];
        openssl::rand::rand_bytes(&mut token).unwrap();
        let name: Vec<_> = format!("SunshineTest{}\0", hex::encode(token))
            .encode_utf16()
            .collect();
        SetLastError(0);
        let station = CreateWindowStationW(name.as_ptr(), 0, 0x37f, std::ptr::null());
        assert!(!station.is_null(), "{}", std::io::Error::last_os_error());
        assert_ne!(SetProcessWindowStation(station), 0);
        let desktop = CreateDesktopW(
            name.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            0xF01FF,
            std::ptr::null(),
        );
        assert!(!desktop.is_null());
        assert_ne!(SetThreadDesktop(desktop), 0);
        assert_eq!(GetProcessWindowStation(), station);
        assert_eq!(command("text-to-host", b"pane A").unwrap(), b"");
        assert_eq!(command("text-from-host", b"").unwrap(), b"pane A");
        command("text-to-host", b"pane B").unwrap();
        assert_eq!(command("text-from-host", b"").unwrap(), b"pane B");
        assert_ne!(OpenClipboard(std::ptr::null_mut()), 0);
        let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 32);
        assert!(!h.is_null());
        assert!(!SetClipboardData(15, h).is_null());
        assert_ne!(CloseClipboard(), 0);
        let seq = GetClipboardSequenceNumber();
        assert_eq!(command("text-from-host", b""), Err("non-text-clipboard"));
        assert_eq!(
            command("text-to-host", b"discard"),
            Err("non-text-clipboard")
        );
        assert_eq!(GetClipboardSequenceNumber(), seq);
        assert_ne!(IsClipboardFormatAvailable(15), 0);
        assert_ne!(IsClipboardFormatAvailable(13), 0);
    }
}
