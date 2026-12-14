//! Platform selection for a locally launched fixture; never accept a wire-supplied target.
use std::io;
#[derive(Clone, Copy)]
pub struct Target {
    pub pid: u32,
    pub window: usize,
}

#[cfg(windows)]
mod windows {
    use super::*;
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        size: u32,
        bounds: [i32; 4],
        work: [i32; 4],
        flags: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            callback: unsafe extern "system" fn(isize, isize) -> i32,
            param: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn MapVirtualKeyExW(code: u32, kind: u32, layout: isize) -> u32;
        fn GetKeyboardLayout(thread: u32) -> isize;
        fn GetForegroundWindow() -> isize;
        fn WindowFromPoint(point: Point) -> isize;
        fn GetWindowRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
        fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
        fn GetMonitorInfoW(handle: isize, info: *mut MonitorInfo) -> i32;
        fn GetClientRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    }
    impl Target {
        /// Check the owned window is actually exposed before opening a fixture monitor source.
        pub fn exposed(self) -> bool {
            let mut rect = [0; 4];
            if unsafe { GetWindowRect(self.window as isize, &mut rect) } == 0 {
                return false;
            }
            let mut info = MonitorInfo {
                size: std::mem::size_of::<MonitorInfo>() as u32,
                bounds: [0; 4],
                work: [0; 4],
                flags: 0,
            };
            let monitor = unsafe { MonitorFromWindow(self.window as isize, 0) };
            if monitor == 0
                || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0
                || rect != info.bounds
            {
                return false;
            }
            let [l, t, r, b] = rect;
            if r <= l || b <= t {
                return false;
            }
            [
                (l, t),
                (r - 1, t),
                (l, b - 1),
                (r - 1, b - 1),
                ((l + r) / 2, (t + b) / 2),
            ]
            .iter()
            .all(|&(x, y)| {
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(WindowFromPoint(Point { x, y }), &mut pid);
                }
                pid == self.pid
            })
        }
        /// Only the selected HWND may receive new monitor-session input.
        pub fn focused(self) -> bool {
            unsafe { GetForegroundWindow() == self.window as isize }
        }
        /// Select the visible top-level window created by the launched process.
        pub fn resolve(pid: u32) -> io::Result<Self> {
            unsafe extern "system" fn visit(window: isize, ctx: isize) -> i32 {
                // SAFETY: EnumWindows calls synchronously while target is alive.
                let target = unsafe { &mut *(ctx as *mut Target) };
                let mut owner = 0;
                unsafe {
                    GetWindowThreadProcessId(window, &mut owner);
                }
                if owner == target.pid && unsafe { IsWindowVisible(window) } != 0 {
                    target.window = window as usize;
                    0
                } else {
                    1
                }
            }
            let mut t = Self { pid, window: 0 };
            unsafe {
                EnumWindows(visit, &mut t as *mut Self as isize);
            }
            if t.window == 0 {
                return Err(io::Error::other("application window unavailable"));
            }
            Ok(t)
        }
        /// Ask only the still-owned top-level window to close.
        pub fn request_close(self) {
            let mut owner = 0;
            unsafe {
                GetWindowThreadProcessId(self.window as isize, &mut owner);
                if owner == self.pid {
                    PostMessageW(self.window as isize, 0x10, 0, 0);
                }
            }
        }
        /// Deliver supported key/button transitions to this window after rechecking ownership.
        pub fn deliver(self, event: Input, native_scans: bool) -> io::Result<()> {
            let mut owner = 0;
            let thread = unsafe { GetWindowThreadProcessId(self.window as isize, &mut owner) };
            if owner != self.pid {
                return Err(io::Error::other("target owner changed"));
            }
            let (msg, key, data) = match event {
                Input::Key(k, pressed) => {
                    let mut bits = if pressed { 1 } else { 0xc0000001u32 };
                    if native_scans {
                        // MAPVK_VK_TO_VSC_EX yields the target layout's scan byte and E0/E1 prefix.
                        let scan =
                            unsafe { MapVirtualKeyExW(k.into(), 4, GetKeyboardLayout(thread)) };
                        bits |= (scan & 255) << 16;
                        if scan >> 8 == 0xe0 {
                            bits |= 1 << 24;
                        }
                    }
                    (
                        if pressed { 0x100 } else { 0x101 },
                        usize::from(k),
                        bits as isize,
                    )
                }
                Input::Position(x, y, w, h) => {
                    let mut rect = [0; 4];
                    if unsafe { GetClientRect(self.window as isize, &mut rect) } == 0 {
                        return Err(io::Error::last_os_error());
                    }
                    let scale = |v: u16, range: u16, size: i32| {
                        i64::from(v) * i64::from(size.saturating_sub(1).max(0))
                            / i64::from(range.max(1))
                    };
                    (
                        0x200,
                        0,
                        ((scale(y, h, rect[3]) << 16) | scale(x, w, rect[2])) as isize,
                    )
                }
                Input::Wheel(amount, horizontal) => {
                    let mut rect = [0; 4];
                    if unsafe { GetWindowRect(self.window as isize, &mut rect) } == 0 {
                        return Err(io::Error::last_os_error());
                    }
                    let coords = ((rect[1] as u16 as u32) << 16) | (rect[0] as u16 as u32);
                    (
                        if horizontal { 0x20e } else { 0x20a },
                        usize::from(amount as u16) << 16,
                        coords as isize,
                    )
                }
                Input::Button(1, pressed) => (
                    if pressed { 0x201 } else { 0x202 },
                    usize::from(pressed),
                    65537,
                ),
                Input::Button(_, _) => return Err(io::Error::other("unsupported button")),
            };
            if unsafe { PostMessageW(self.window as isize, msg, key, data) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }
}
/// Restricted application-level key and button events.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Key(u8, bool),
    Button(u8, bool),
    #[cfg(windows)]
    Wheel(i16, bool),
    Position(u16, u16, u16, u16),
}

#[cfg(not(windows))]
impl Target {
    /// Match a launched process's window on the explicit private X display.
    pub fn resolve(pid: u32) -> io::Result<Self> {
        use std::process::Command;
        let display = std::env::var("SUNSHINE_CAPTURE_DISPLAY").map_err(io::Error::other)?;
        let xdotool =
            std::env::var_os("SUNSHINE_XDOTOOL").ok_or(io::Error::other("missing xdotool"))?;
        if display
            .strip_prefix(':')
            .and_then(|s| s.parse::<u16>().ok())
            .is_none()
        {
            return Err(io::Error::other("invalid private display"));
        }
        let out = Command::new(xdotool)
            .env("DISPLAY", display)
            .args(["search", "--onlyvisible", "--pid", &pid.to_string()])
            .output()?;
        let window = std::str::from_utf8(&out.stdout)
            .ok()
            .and_then(|s| s.lines().next())
            .and_then(|s| s.parse().ok())
            .ok_or(io::Error::other("application window unavailable"))?;
        Ok(Self { pid, window })
    }
    /// Send the transition directly to the PID-selected private X window.
    pub fn deliver(self, event: Input, _native_scans: bool) -> io::Result<()> {
        if Self::resolve(self.pid)?.window != self.window {
            return Err(io::Error::other("target changed"));
        }
        if let Input::Position(x, y, w, h) = event {
            let status = std::process::Command::new(
                std::env::var_os("SUNSHINE_XDOTOOL").ok_or(io::Error::other("missing xdotool"))?,
            )
            .env(
                "DISPLAY",
                std::env::var("SUNSHINE_CAPTURE_DISPLAY").map_err(io::Error::other)?,
            )
            .args([
                "mousemove",
                "--window",
                &self.window.to_string(),
                &(u32::from(x) * 319 / u32::from(w)).to_string(),
                &(u32::from(y) * 179 / u32::from(h)).to_string(),
            ])
            .status()?;
            return if status.success() {
                Ok(())
            } else {
                Err(io::Error::other("target motion failed"))
            };
        }
        let (cmd, key) = match event {
            Input::Key(key @ (b'A'..=b'Z' | b'0'..=b'9'), down) => (
                if down { "keydown" } else { "keyup" },
                (key.to_ascii_lowercase() as char).to_string(),
            ),
            Input::Key(0x11 | 0xa2 | 0xa3, down) => (
                if down { "keydown" } else { "keyup" },
                "Control_L".to_owned(),
            ),
            Input::Button(button @ 1..=3, down) => (
                if down { "mousedown" } else { "mouseup" },
                button.to_string(),
            ),
            _ => return Err(io::Error::other("unsupported input")),
        };
        let status = std::process::Command::new(
            std::env::var_os("SUNSHINE_XDOTOOL").ok_or(io::Error::other("missing xdotool"))?,
        )
        .env(
            "DISPLAY",
            std::env::var("SUNSHINE_CAPTURE_DISPLAY").map_err(io::Error::other)?,
        )
        .args([cmd, "--window", &self.window.to_string(), &key])
        .status()?;
        if !status.success() {
            return Err(io::Error::other("window delivery failed"));
        }
        Ok(())
    }
}
