// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Direct, non-elevated preparation and cleanup commands owned by an application launch.
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// A completed preparation step is undone when its owned application ends.
#[derive(Clone, Debug, PartialEq, Default, Deserialize, Serialize)]
pub struct Step {
    pub prepare: Vec<String>,
    pub undo: Vec<String>,
}

/// Validate a direct command used by preparation, cleanup and companion processes.
pub fn valid_command(args: &[String]) -> bool {
    args.first()
        .is_some_and(|p| Path::new(p).is_absolute() && Path::new(p).is_file())
        && args.len() <= 64
}
impl Step {
    /// Permit an empty undo command when preparation needs no cleanup.
    pub fn valid(&self) -> bool {
        valid_command(&self.prepare) && (self.undo.is_empty() || valid_command(&self.undo))
    }
}
/// Parse rows of JSON argument arrays. Blank undo rows mean that the step requires no cleanup.
pub fn parse(before: &str, after: &str) -> io::Result<Vec<Step>> {
    let before: Vec<_> = before.lines().collect();
    let after: Vec<_> = after.lines().collect();
    if before.len() > 4 || after.len() > before.len() {
        return Err(io::Error::other(
            "Supply at most four paired preparation and cleanup rows.",
        ));
    }
    let mut steps = Vec::new();
    for (i, row) in before.iter().enumerate() {
        let undo = after
            .get(i)
            .filter(|row| !row.trim().is_empty())
            .map(|r| serde_json::from_str(r))
            .transpose()?
            .unwrap_or_default();
        let step = Step {
            prepare: serde_json::from_str(row)?,
            undo,
        };
        if !step.valid() {
            return Err(io::Error::other(
                "Each command must begin with an existing absolute executable path.",
            ));
        }
        steps.push(step);
    }
    Ok(steps)
}
/// Render argument vectors in the same row format accepted by the editor.
pub fn rows(steps: &[Step], undo: bool) -> String {
    steps
        .iter()
        .map(|s| {
            let args = if undo { &s.undo } else { &s.prepare };
            if args.is_empty() {
                String::new()
            } else {
                serde_json::to_string(args).expect("string arguments")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
/// Run a command without shell interpretation and enforce a shared deadline for its phase.
fn run(
    args: &[String],
    cwd: &str,
    end: Instant,
    env: &crate::launch::LaunchEnvironment,
) -> io::Result<()> {
    if args.is_empty() {
        return Ok(());
    }
    let mut cmd = Command::new(&args[0]);
    cmd.envs(env)
        .args(&args[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !cwd.is_empty() {
        cmd.current_dir(cwd);
    }
    let mut child = cmd.spawn()?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                return Err(io::Error::other(
                    "Application preparation or cleanup failed.",
                ));
            }
            Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(15)),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                other?;
                return Err(io::Error::other(
                    "Application preparation or cleanup timed out.",
                ));
            }
        }
    }
}
/// Roll back completed steps in reverse order on normal shutdown or partial launch failure.
pub struct Prepared {
    undo: Vec<Vec<String>>,
    cwd: String,
    env: crate::launch::LaunchEnvironment,
}
impl Prepared {
    pub fn start(
        steps: &[Step],
        cwd: &str,
        env: &crate::launch::LaunchEnvironment,
    ) -> io::Result<Self> {
        let mut prepared = Self {
            env: env.clone(),
            undo: vec![],
            cwd: cwd.into(),
        };
        let end = Instant::now() + Duration::from_secs(5);
        for step in steps {
            run(&step.prepare, cwd, end, env)?;
            prepared.undo.push(step.undo.clone());
        }
        Ok(prepared)
    }
}
impl Drop for Prepared {
    fn drop(&mut self) {
        let end = Instant::now() + Duration::from_secs(5);
        for undo in self.undo.iter().rev() {
            if run(undo, &self.cwd, end, &self.env).is_err() {
                super::events::record_at(4, "Application cleanup failed", None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Keep argument boundaries and reject missing executables, extra cleanup rows and malformed arrays.
    #[test]
    fn validation_and_failed_rollback() {
        let exe = std::env::current_exe().unwrap().display().to_string();
        let before = serde_json::to_string(&vec![&exe, "--list"]).unwrap();
        let steps = parse(&before, &before).unwrap();
        assert_eq!(steps.len(), 1);
        assert!(parse("", &before).is_err());
        assert!(parse("not JSON", "").is_err());
        assert!(parse("[\"relative-app\"]", "").is_err());
        assert!(
            parse(
                &std::iter::repeat_n(before.as_str(), 5)
                    .collect::<Vec<_>>()
                    .join("\n"),
                ""
            )
            .is_err()
        );
        let failure = Step {
            prepare: vec![exe, "--unknown-test-switch".into()],
            undo: vec![],
        };
        let mut mixed = steps;
        mixed.push(failure);
        assert!(Prepared::start(&mixed, "", &Default::default()).is_err());
    }
}
