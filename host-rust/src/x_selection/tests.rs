// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
use super::*;
/// Run only inside a newly created, authenticated private X server with no previous clipboard owner.
#[test]
#[ignore = "requires the disposable private X server"]
fn private_selection_formats() {
    let s = Selection::open().unwrap();
    assert_eq!(s.owner().unwrap(), 0);
    assert_eq!(command("text-to-host", b"pane A").unwrap(), b"");
    assert_eq!(command("text-from-host", b"").unwrap(), b"pane A");
    assert_eq!(command("text-to-host", b"pane B").unwrap(), b"");
    assert_eq!(command("text-from-host", b"").unwrap(), b"pane B");
    let uri =
        s.c.intern_atom(false, b"text/uri-list")
            .unwrap()
            .reply()
            .unwrap()
            .atom;
    s.c.set_selection_owner(s.win, s.selection, 0u32)
        .unwrap()
        .check()
        .unwrap();
    let owner = s.win;
    let responder = thread::spawn(move || {
        for _ in 0..2 {
            let Event::SelectionRequest(e) = s.c.wait_for_event().unwrap() else {
                panic!("expected targets request");
            };
            assert_eq!(e.target, s.targets);
            s.c.change_property32(
                PropMode::REPLACE,
                e.requestor,
                e.property,
                AtomEnum::ATOM,
                &[s.utf8, uri],
            )
            .unwrap()
            .check()
            .unwrap();
            s.c.send_event(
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
                    property: e.property,
                },
            )
            .unwrap()
            .check()
            .unwrap();
        }
        s
    });
    assert_eq!(command("text-from-host", b""), Err("non-text-clipboard"));
    assert_eq!(
        command("text-to-host", b"discard"),
        Err("non-text-clipboard")
    );
    assert_eq!(responder.join().unwrap().owner().unwrap(), owner);
}
