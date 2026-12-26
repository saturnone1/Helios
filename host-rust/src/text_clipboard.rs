// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Explicit one-shot text commands. Only plain text representations are eligible.
#[cfg(windows)]
pub fn command(cmd: &str, body: &[u8]) -> Result<Vec<u8>, &'static str> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::{DataExchange::*, Memory::*},
        UI::WindowsAndMessaging::*,
    };
    struct Window(windows_sys::Win32::Foundation::HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }
    struct Clipboard;
    impl Drop for Clipboard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }
    let input = std::str::from_utf8(body).map_err(|_| "invalid")?;
    if input.contains('\0') {
        return Err("invalid");
    }
    // Keep the clipboard open across format inspection and the single read or write.
    unsafe {
        let class: Vec<_> = "STATIC\0".encode_utf16().collect();
        let window = Window(CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        ));
        if window.0.is_null() || OpenClipboard(window.0) == 0 {
            return Err("clipboard-busy");
        }
        let _locked = Clipboard;
        let mut fmt = 0;
        loop {
            windows_sys::Win32::Foundation::SetLastError(0);
            fmt = EnumClipboardFormats(fmt);
            if fmt == 0 {
                if windows_sys::Win32::Foundation::GetLastError() != 0 {
                    return Err("clipboard-error");
                }
                break;
            }
            if !matches!(fmt, 1 | 7 | 13 | 16) {
                return Err("non-text-clipboard");
            }
        }
        match cmd {
            "text-from-host" if body.is_empty() => {
                let h = GetClipboardData(13);
                if h.is_null() {
                    return Err("no-text");
                }
                let n = GlobalSize(h) / 2;
                if n > crate::transfer::CHUNK + 1 {
                    return Err("size-limit");
                }
                let p = GlobalLock(h).cast::<u16>();
                if p.is_null() {
                    return Err("clipboard-error");
                }
                let raw = std::slice::from_raw_parts(p, n);
                let text = raw
                    .iter()
                    .position(|c| *c == 0)
                    .and_then(|end| String::from_utf16(&raw[..end]).ok());
                GlobalUnlock(h);
                let bytes = text.ok_or("invalid")?.into_bytes();
                if bytes.len() > crate::transfer::CHUNK {
                    return Err("size-limit");
                }
                Ok(bytes)
            }
            "text-to-host" => {
                let wide: Vec<_> = input.encode_utf16().chain(Some(0)).collect();
                let h = GlobalAlloc(GMEM_MOVEABLE, 2 * wide.len());
                if h.is_null() {
                    return Err("clipboard-error");
                }
                let p = GlobalLock(h).cast::<u16>();
                if p.is_null() {
                    GlobalFree(h);
                    return Err("clipboard-error");
                }
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                GlobalUnlock(h);
                if EmptyClipboard() == 0 || SetClipboardData(13, h).is_null() {
                    GlobalFree(h);
                    return Err("clipboard-error");
                }
                Ok(vec![])
            }
            _ => Err("invalid"),
        }
    }
}
#[cfg(all(windows, test))]
mod tests;
#[cfg(not(windows))]
pub use crate::x_selection::command;
