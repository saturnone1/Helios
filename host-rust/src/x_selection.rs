// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Explicit X11 selection requests on the launch's configured private display.
use std::{
    error::Error,
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{Event, xproto::*},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};
#[cfg(test)]
mod tests;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn display() -> Result<(RustConnection, usize)> {
    let name = std::env::var("SUNSHINE_CAPTURE_DISPLAY")?;
    name.strip_prefix(':')
        .ok_or("private display required")?
        .parse::<u16>()?;
    Ok(x11rb::connect(Some(&name))?)
}
struct Selection {
    c: RustConnection,
    win: u32,
    selection: u32,
    targets: u32,
    utf8: u32,
    prop: u32,
    time: u32,
}
impl Selection {
    /// Acquire a server timestamp before examining the current selection.
    fn open() -> Result<Self> {
        let (c, screen) = display()?;
        let win = c.generate_id()?;
        c.create_window(
            0,
            win,
            c.setup().roots[screen].root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?
        .check()?;
        let atom = |name: &[u8]| -> Result<u32> { Ok(c.intern_atom(false, name)?.reply()?.atom) };
        let (selection, targets, utf8, prop) = (
            atom(b"CLIPBOARD")?,
            atom(b"TARGETS")?,
            atom(b"UTF8_STRING")?,
            atom(b"SUNSHINE_SELECTION")?,
        );
        c.change_property8(PropMode::REPLACE, win, prop, AtomEnum::STRING, &[])?
            .check()?;
        let Event::PropertyNotify(event) = c.wait_for_event()? else {
            return Err("timestamp unavailable".into());
        };
        Ok(Self {
            c,
            win,
            selection,
            targets,
            utf8,
            prop,
            time: event.time,
        })
    }
    fn owner(&self) -> Result<u32> {
        Ok(self.c.get_selection_owner(self.selection)?.reply()?.owner)
    }
    /// Bound selection wait time and property size, rejecting incremental or malformed replies.
    fn read(&self, target: u32, expected: u32) -> Result<GetPropertyReply> {
        self.c
            .convert_selection(self.win, self.selection, target, self.prop, self.time)?
            .check()?;
        let deadline = Instant::now() + Duration::from_millis(400);
        while Instant::now() < deadline {
            if let Some(Event::SelectionNotify(e)) = self.c.poll_for_event()?
                && e.requestor == self.win
                && e.target == target
                && e.selection == self.selection
            {
                if e.property != self.prop {
                    return Err("selection refused".into());
                }
                let r = self
                    .c
                    .get_property(true, self.win, self.prop, expected, 0, 16384)?
                    .reply()?;
                if r.type_ != expected || r.bytes_after != 0 {
                    return Err("invalid representation".into());
                }
                return Ok(r);
            }
            thread::sleep(Duration::from_millis(1));
        }
        Err("selection timeout".into())
    }
    fn plain(&self) -> Result<bool> {
        let r = self.read(self.targets, AtomEnum::ATOM.into())?;
        if r.value_len > 128 {
            return Ok(false);
        }
        let mut utf8 = false;
        for atom in r.value32().ok_or("invalid targets")? {
            let n = self.c.get_atom_name(atom)?.reply()?.name;
            if !matches!(
                n.as_slice(),
                b"TARGETS"
                    | b"MULTIPLE"
                    | b"TIMESTAMP"
                    | b"SAVE_TARGETS"
                    | b"UTF8_STRING"
                    | b"STRING"
                    | b"TEXT"
                    | b"COMPOUND_TEXT"
                    | b"text/plain"
                    | b"text/plain;charset=utf-8"
                    | b"text/plain;charset=UTF-8"
            ) {
                return Ok(false);
            }
            utf8 |= atom == self.utf8;
        }
        Ok(utf8)
    }
    /// Answer reads of text explicitly posted by this host until a new owner takes over.
    fn serve(self, bytes: Vec<u8>) -> Result<()> {
        loop {
            match self.c.wait_for_event()? {
                Event::SelectionClear(_) => return Ok(()),
                Event::SelectionRequest(e)
                    if e.owner == self.win && e.selection == self.selection =>
                {
                    let p = if e.property == 0 {
                        e.target
                    } else {
                        e.property
                    };
                    let property = if e.target == self.targets {
                        self.c.change_property32(
                            PropMode::REPLACE,
                            e.requestor,
                            p,
                            AtomEnum::ATOM,
                            &[self.targets, self.utf8],
                        )?;
                        p
                    } else if e.target == self.utf8 {
                        self.c.change_property8(
                            PropMode::REPLACE,
                            e.requestor,
                            p,
                            self.utf8,
                            &bytes,
                        )?;
                        p
                    } else {
                        0
                    };
                    self.c.send_event(
                        false,
                        e.requestor,
                        EventMask::NO_EVENT,
                        SelectionNotifyEvent {
                            response_type: SELECTION_NOTIFY_EVENT,
                            sequence: 0,
                            time: e.time,
                            requestor: e.requestor,
                            selection: e.selection,
                            target: e.target,
                            property,
                        },
                    )?;
                    self.c.flush()?;
                }
                _ => {}
            }
        }
    }
}
/// Validate all advertised representations before reading or replacing a clipboard owner.
pub fn command(cmd: &str, body: &[u8]) -> std::result::Result<Vec<u8>, &'static str> {
    let s = Selection::open().map_err(|_| "clipboard-unavailable")?;
    let owner = s.owner().map_err(|_| "clipboard-error")?;
    if owner != 0 && !s.plain().map_err(|_| "clipboard-error")? {
        return Err("non-text-clipboard");
    }
    match cmd {
        "text-from-host" if owner != 0 && body.is_empty() => {
            let r = s.read(s.utf8, s.utf8).map_err(|_| "clipboard-error")?;
            if r.format != 8
                || r.value.contains(&0)
                || std::str::from_utf8(&r.value).is_err()
                || s.owner().ok() != Some(owner)
                || !s.plain().unwrap_or(false)
            {
                return Err("clipboard-changed");
            }
            Ok(r.value)
        }
        "text-to-host" if std::str::from_utf8(body).is_ok() && !body.contains(&0) => {
            // Grab only for compare-and-set. No selection conversion waits under the grab.
            s.c.grab_server()
                .map_err(|_| "clipboard-error")?
                .check()
                .map_err(|_| "clipboard-error")?;
            if s.owner().ok() != Some(owner) {
                return Err("clipboard-changed");
            }
            s.c.set_selection_owner(s.win, s.selection, s.time)
                .map_err(|_| "clipboard-error")?
                .check()
                .map_err(|_| "clipboard-error")?;
            if s.owner().ok() != Some(s.win) {
                return Err("clipboard-changed");
            }
            s.c.ungrab_server()
                .map_err(|_| "clipboard-error")?
                .check()
                .map_err(|_| "clipboard-error")?;
            let bytes = body.to_vec();
            thread::spawn(move || {
                let _ = s.serve(bytes);
            });
            Ok(vec![])
        }
        _ => Err("no-text"),
    }
}
