// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Keep the fixture's application and capture processes tied to the host lifetime.
use std::io;

/// Attach this standalone Windows host to its own non-inheritable kill-on-close job.
#[cfg(windows)]
pub fn own_process_tree() -> io::Result<()> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::Win32::System::{JobObjects::*, Threading::GetCurrentProcess};
    // SAFETY: this unnamed job is owned solely by the current fixture host.
    unsafe {
        let job =
            CreateJobObjectW(None, windows::core::PCWSTR::null()).map_err(io::Error::other)?;
        let handle = OwnedHandle::from_raw_handle(job.0);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        )
        .map_err(io::Error::other)?;
        AssignProcessToJobObject(job, GetCurrentProcess()).map_err(io::Error::other)?;
        // The kernel closes this handle on host exit, including forced termination.
        std::mem::forget(handle);
    }
    Ok(())
}
