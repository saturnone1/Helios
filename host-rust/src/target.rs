// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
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
        fn GetAncestor(hwnd: isize, flags: u32) -> isize;
        fn ChildWindowFromPointEx(parent: isize, point: Point, flags: u32) -> isize;
        fn MapWindowPoints(from: isize, to: isize, points: *mut Point, count: u32) -> i32;
        fn GetGUIThreadInfo(thread: u32, info: *mut GuiThreadInfo) -> i32;
        fn AttachThreadInput(from: u32, to: u32, attach: i32) -> i32;
        fn GetKeyboardState(state: *mut u8) -> i32;
        fn SetKeyboardState(state: *const u8) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    #[repr(C)]
    struct GuiThreadInfo {
        size: u32,
        flags: u32,
        active: isize,
        focus: isize,
        capture: isize,
        menu_owner: isize,
        move_size: isize,
        caret: isize,
        caret_rect: [i32; 4],
    }
    /// Per-window pointer and modifier state; entries die with their session via `reset_input`.
    #[derive(Default)]
    struct Session {
        window: usize,
        x: i32,
        y: i32,
        capture: usize,
        held: Vec<u8>,
        /// Input queues joined so the mirrored modifier state stays visible to the target thread.
        attached: Option<(u32, u32)>,
    }
    static SESSIONS: std::sync::Mutex<Vec<Session>> = std::sync::Mutex::new(Vec::new());
    fn with_session<R>(window: usize, f: impl FnOnce(&mut Session) -> R) -> R {
        let mut all = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
        let at = match all.iter().position(|s| s.window == window) {
            Some(at) => at,
            None => {
                all.push(Session {
                    window,
                    ..Session::default()
                });
                all.len() - 1
            }
        };
        f(&mut all[at])
    }
    /// Left/right/generic Shift, Control and Alt.
    fn is_modifier(key: u8) -> bool {
        matches!(key, 0x10..=0x12 | 0xa0..=0xa5)
    }
    /// Mouse-message modifier flags (MK_SHIFT, MK_CONTROL) from the held modifier keys.
    fn mouse_flags(held: &[u8]) -> usize {
        let any = |keys: [u8; 3]| held.iter().any(|k| keys.contains(k));
        (usize::from(any([0x10, 0xa0, 0xa1])) << 2) | (usize::from(any([0x11, 0xa2, 0xa3])) << 3)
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
        /// Accept a descendant only when it is still inside this window and this process.
        fn owned(self, hwnd: isize) -> bool {
            let mut owner = 0;
            unsafe {
                GetWindowThreadProcessId(hwnd, &mut owner);
                owner == self.pid && GetAncestor(hwnd, 2) == self.window as isize
            }
        }
        /// Deepest owned child at a top-level client point, with the point in that child's space.
        fn child_at(self, x: i32, y: i32) -> (isize, i32, i32) {
            let mut current = self.window as isize;
            let mut point = Point { x, y };
            loop {
                let child = unsafe { ChildWindowFromPointEx(current, Point { ..point }, 7) };
                if child == 0 || child == current || !self.owned(child) {
                    return (current, point.x, point.y);
                }
                unsafe { MapWindowPoints(current, child, &mut point, 1) };
                current = child;
            }
        }
        /// Keyboard focus inside this window's input thread; never a window of another process.
        fn key_target(self, thread: u32) -> isize {
            let mut info = unsafe { std::mem::zeroed::<GuiThreadInfo>() };
            info.size = std::mem::size_of::<GuiThreadInfo>() as u32;
            if unsafe { GetGUIThreadInfo(thread, &mut info) } != 0 && self.owned(info.focus) {
                info.focus
            } else {
                self.window as isize
            }
        }
        /// Mirror held modifiers into this window thread's key state so accelerators see Ctrl.
        fn sync_modifiers(self, thread: u32, held: &[u8]) -> io::Result<()> {
            unsafe {
                let me = GetCurrentThreadId();
                // The shared key state survives only while the queues stay attached, so a pressed
                // modifier keeps the attachment until its release clears the state.
                let attached = with_session(self.window, |s| s.attached);
                if thread == me {
                    // Nothing to share with ourselves.
                } else if attached != Some((me, thread)) {
                    if let Some((from, to)) = attached {
                        AttachThreadInput(from, to, 0);
                        with_session(self.window, |s| s.attached = None);
                    }
                    if AttachThreadInput(me, thread, 1) == 0 {
                        return Err(io::Error::last_os_error());
                    }
                    with_session(self.window, |s| s.attached = Some((me, thread)));
                }
                let mut state = [0u8; 256];
                let result = if GetKeyboardState(state.as_mut_ptr()) == 0 {
                    Err(io::Error::last_os_error())
                } else {
                    for key in (0x10..=0x12).chain(0xa0..=0xa5) {
                        state[key] = 0;
                    }
                    for &key in held {
                        state[usize::from(key)] = 0x80;
                        // The generic key is down while either side is.
                        let generic = match key {
                            0xa0 | 0xa1 => 0x10,
                            0xa2 | 0xa3 => 0x11,
                            0xa4 | 0xa5 => 0x12,
                            other => usize::from(other),
                        };
                        state[generic] = 0x80;
                    }
                    if SetKeyboardState(state.as_ptr()) == 0 {
                        Err(io::Error::last_os_error())
                    } else {
                        Ok(())
                    }
                };
                if held.is_empty()
                    && let Some((from, to)) = with_session(self.window, |s| s.attached.take())
                {
                    AttachThreadInput(from, to, 0);
                }
                result
            }
        }
        /// Forget pointer capture and held modifiers for this window, releasing modifiers in it.
        pub fn reset_input(self) {
            let held = with_session(self.window, |s| std::mem::take(&mut s.held));
            let mut owner = 0;
            let thread = unsafe { GetWindowThreadProcessId(self.window as isize, &mut owner) };
            if owner == self.pid && thread != 0 {
                let target = self.key_target(thread);
                for key in held.into_iter().rev() {
                    unsafe {
                        PostMessageW(target, 0x101, usize::from(key), 0xc0000001u32 as isize)
                    };
                }
                let _ = self.sync_modifiers(thread, &[]);
            }
            if let Some((from, to)) = with_session(self.window, |s| s.attached.take()) {
                unsafe { AttachThreadInput(from, to, 0) };
            }
            SESSIONS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|s| s.window != self.window);
        }
        /// Deliver supported key/button transitions to this window after rechecking ownership.
        pub fn deliver(self, event: Input, native_scans: bool) -> io::Result<()> {
            let mut owner = 0;
            let thread = unsafe { GetWindowThreadProcessId(self.window as isize, &mut owner) };
            if owner != self.pid {
                return Err(io::Error::other("target owner changed"));
            }
            let mut dest = self.window as isize;
            let (msg, key, data) = match event {
                Input::Key(k, pressed) => {
                    dest = self.key_target(thread);
                    if is_modifier(k) {
                        let held = with_session(self.window, |s| {
                            s.held.retain(|&h| h != k);
                            if pressed {
                                s.held.push(k);
                            }
                            s.held.clone()
                        });
                        // Make the key state visible before the message can be processed.
                        if pressed {
                            self.sync_modifiers(thread, &held)?;
                        }
                    }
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
                    let (cx, cy) = (scale(x, w, rect[2]) as i32, scale(y, h, rect[3]) as i32);
                    let (child, px, py) = self.child_at(cx, cy);
                    let (held, capture) = with_session(self.window, |s| {
                        (s.x, s.y) = (cx, cy);
                        (mouse_flags(&s.held), s.capture)
                    });
                    // A held button keeps delivering to the child that received its press.
                    let (child, px, py) = if capture != 0 && self.owned(capture as isize) {
                        let mut point = Point { x: cx, y: cy };
                        unsafe {
                            MapWindowPoints(self.window as isize, capture as isize, &mut point, 1)
                        };
                        (capture as isize, point.x, point.y)
                    } else {
                        (child, px, py)
                    };
                    dest = child;
                    (
                        0x200,
                        held | usize::from(capture != 0),
                        ((i64::from(py as i16) << 16) | i64::from(px as u16)) as isize,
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
                Input::Button(1, pressed) => {
                    let (x, y, held, capture) =
                        with_session(self.window, |s| (s.x, s.y, mouse_flags(&s.held), s.capture));
                    let (child, px, py) = if !pressed
                        && capture != 0
                        && self.owned(capture as isize)
                    {
                        let mut point = Point { x, y };
                        unsafe {
                            MapWindowPoints(self.window as isize, capture as isize, &mut point, 1)
                        };
                        (capture as isize, point.x, point.y)
                    } else {
                        self.child_at(x, y)
                    };
                    with_session(self.window, |s| {
                        s.capture = if pressed { child as usize } else { 0 }
                    });
                    dest = child;
                    (
                        if pressed { 0x201 } else { 0x202 },
                        held | usize::from(pressed),
                        ((i64::from(py as i16) << 16) | i64::from(px as u16)) as isize,
                    )
                }
                Input::Button(_, _) => return Err(io::Error::other("unsupported button")),
            };
            if unsafe { PostMessageW(dest, msg, key, data) } == 0 {
                return Err(io::Error::last_os_error());
            }
            if let Input::Key(k, false) = event
                && is_modifier(k)
            {
                let held = with_session(self.window, |s| s.held.clone());
                self.sync_modifiers(thread, &held)?;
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
    /// Nothing is held outside the Windows message path.
    pub fn reset_input(self) {}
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
