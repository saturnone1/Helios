// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Own the configured application and restrict launcher handoff and shutdown to its process group.
use crate::{catalog::App, target::Target};
use std::{
    io,
    process::{Child, Command, Stdio},
};

pub struct Managed {
    child: Child,
    #[cfg(windows)]
    job: Option<win::Job>,
    #[cfg(windows)]
    wait_all: bool,
    #[cfg(windows)]
    quick: bool,
    timeout: u8,
}
impl Managed {
    /// Start an ordinary executable, or gate its creation on membership in a private job.
    pub fn spawn(
        mut cmd: Command,
        program: &str,
        args: &[String],
        out: Stdio,
        err: Stdio,
        app: &App,
    ) -> io::Result<Self> {
        #[cfg(windows)]
        let grouped = app.wait_all || app.auto_detach || app.exit_timeout > 0;
        #[cfg(windows)]
        let job = if grouped {
            Some(win::Job::new()?)
        } else {
            None
        };
        #[cfg(windows)]
        if grouped {
            let mut gate = Command::new(std::env::current_exe()?);
            if let Some(d) = cmd.get_current_dir() {
                gate.current_dir(d);
            }
            for (key, value) in cmd.get_envs() {
                if let Some(v) = value {
                    gate.env(key, v);
                } else {
                    gate.env_remove(key);
                }
            }
            gate.arg("--owned-application")
                .arg(program)
                .stdin(Stdio::piped());
            cmd = gate;
        } else {
            cmd.stdin(Stdio::null());
        }
        #[cfg(not(windows))]
        {
            let _ = program;
            cmd.stdin(Stdio::null());
        }
        let child = cmd.args(args).stdout(out).stderr(err).spawn()?;
        #[cfg(windows)]
        let mut child = child;
        #[cfg(windows)]
        if let Some(j) = &job {
            use std::io::Write;
            let res = j
                .assign(&child)
                .and_then(|()| child.stdin.take().unwrap().write_all(&[1]));
            if let Err(e) = res {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        }
        Ok(Self {
            child,
            timeout: app.exit_timeout,
            #[cfg(windows)]
            job,
            #[cfg(windows)]
            wait_all: app.wait_all,
            #[cfg(windows)]
            quick: app.auto_detach,
        })
    }
    /// Preserve a short successful handoff only when an owned descendant still exists.
    pub fn running(&mut self) -> io::Result<bool> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(true);
        };
        #[cfg(windows)]
        if let Some(j) = &self.job
            && (self.wait_all || self.quick && status.success())
        {
            return Ok(!j.members()?.is_empty());
        }
        let _ = status;
        Ok(false)
    }
    /// Pin the owner of a visible window before handing its PID to capture and input.
    pub fn target(&mut self) -> io::Result<Target> {
        #[cfg(windows)]
        if self.job.is_some() {
            if self.child.try_wait()?.is_some() && !self.running()? {
                return Err(io::Error::other("Launcher exited."));
            }
            let j = self.job.as_mut().unwrap();
            for pid in j.members()? {
                if let Ok(pin) = j.pin(pid)
                    && let Ok(target) = Target::resolve(pid)
                {
                    j.pin = Some(pin);
                    return Ok(target);
                }
            }
            return Err(io::Error::other("Owned application window unavailable."));
        }
        Target::resolve(self.child.id())
    }
    pub fn has_grace(&self) -> bool {
        self.timeout != 0
    }
    /// Request close on owned windows, then force only this job to stop at its deadline.
    pub fn close(&mut self) {
        #[cfg(windows)]
        if let Some(j) = &self.job {
            if self.timeout > 0 {
                let end =
                    std::time::Instant::now() + std::time::Duration::from_secs(self.timeout.into());
                if let Ok(pids) = j.members() {
                    for pid in pids {
                        if let Ok(_pin) = j.pin(pid)
                            && let Ok(window) = Target::resolve(pid)
                        {
                            window.request_close();
                        }
                    }
                }
                while std::time::Instant::now() < end
                    && j.members().is_ok_and(|ids| !ids.is_empty())
                {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
            }
            j.terminate();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
/// The trusted gate receives a byte only after its parent assigns it to the job.
#[cfg(windows)]
pub fn run_child() -> io::Result<()> {
    use std::io::Read;
    let mut gate = [0];
    std::io::stdin().read_exact(&mut gate)?;
    if gate != [1] {
        return Err(io::Error::other("Application launch cancelled."));
    }
    let mut argv = std::env::args_os().skip(2);
    let program = argv
        .next()
        .ok_or_else(|| io::Error::other("Missing program"))?;
    let start = std::time::Instant::now();
    let status = Command::new(program)
        .args(argv)
        .stdin(Stdio::null())
        .status()?;
    // The gate measures the interval at exit, independently of polling by the host.
    std::process::exit(
        if status.success() && start.elapsed() < std::time::Duration::from_secs(5) {
            0
        } else {
            1
        },
    )
}
#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Foundation::ERROR_MORE_DATA,
        System::{
            JobObjects::*,
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    pub struct Job {
        handle: OwnedHandle,
        pub pin: Option<OwnedHandle>,
    }
    impl Job {
        pub fn new() -> io::Result<Self> {
            unsafe {
                let h = CreateJobObjectW(null(), null());
                if h.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let handle = OwnedHandle::from_raw_handle(h);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    std::mem::size_of_val(&info) as u32,
                ) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(Self { handle, pin: None })
            }
        }
        pub fn assign(&self, child: &Child) -> io::Result<()> {
            if unsafe {
                AssignProcessToJobObject(self.handle.as_raw_handle(), child.as_raw_handle())
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
        pub fn terminate(&self) {
            unsafe {
                TerminateJobObject(self.handle.as_raw_handle(), 1);
            }
        }
        /// Enumerate PID-sized entries following the two DWORD counts in the kernel structure.
        pub fn members(&self) -> io::Result<Vec<u32>> {
            let mut words = 32;
            loop {
                let mut buf = vec![0usize; words];
                if unsafe {
                    QueryInformationJobObject(
                        self.handle.as_raw_handle(),
                        JobObjectBasicProcessIdList,
                        buf.as_mut_ptr().cast(),
                        std::mem::size_of_val(buf.as_slice()) as u32,
                        null_mut(),
                    )
                } != 0
                {
                    let count = unsafe { buf.as_ptr().cast::<u32>().add(1).read() } as usize;
                    let first = 8 / std::mem::size_of::<usize>();
                    let entries = buf
                        .get(first..first + count)
                        .ok_or_else(|| io::Error::other("Invalid process list"))?;
                    return Ok(entries.iter().map(|p| *p as u32).collect());
                }
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(ERROR_MORE_DATA as i32) || words >= 65536 {
                    return Err(e);
                }
                words *= 2;
            }
        }
        pub fn pin(&self, pid: u32) -> io::Result<OwnedHandle> {
            unsafe {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if h.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let handle = OwnedHandle::from_raw_handle(h);
                let mut yes = 0;
                if IsProcessInJob(h, self.handle.as_raw_handle(), &mut yes) == 0 || yes == 0 {
                    return Err(io::Error::other("Application process exited."));
                }
                Ok(handle)
            }
        }
    }
}
