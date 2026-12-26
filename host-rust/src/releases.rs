// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Read release announcements supplied by the operator in a private offline profile.
use serde::Deserialize;
use std::{io, path::Path};

/// Sunshine Rust release tags use three numeric components and an optional web RC number.
#[derive(Ord, PartialOrd, Eq, PartialEq)]
struct Version([u32; 3], Channel);

#[derive(Ord, PartialOrd, Eq, PartialEq)]
enum Channel {
    Candidate(u32),
    Stable,
}

impl Version {
    fn parse(tag: &str) -> Option<Self> {
        let tag = tag.strip_prefix('v').unwrap_or(tag);
        let (core, channel) = match tag.split_once("-web-rc.") {
            Some((core, rc)) => (core, Channel::Candidate(number(rc)?)),
            None => (tag, Channel::Stable),
        };
        let mut parts = core.split('.');
        let version = [
            number(parts.next()?)?,
            number(parts.next()?)?,
            number(parts.next()?)?,
        ];
        parts.next().is_none().then_some(Self(version, channel))
    }
}

fn number(text: &str) -> Option<u32> {
    if text.is_empty()
        || (text.starts_with('0') && text.len() > 1)
        || !text.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    text.parse().ok()
}

/// Subset of the upstream release list consumed by the management Home page.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    prerelease: bool,
    draft: bool,
}

/// Select the newest published version eligible for this channel, strictly newer than the host.
fn select(data: &[u8], installed: &str, previews: bool) -> io::Result<Option<String>> {
    let current =
        Version::parse(installed).ok_or_else(|| io::Error::other("Invalid installed version"))?;
    let list: Vec<Release> = serde_json::from_slice(data)?;
    Ok(list
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|release| {
            let version = Version::parse(&release.tag_name)?;
            let preview = release.prerelease || matches!(version.1, Channel::Candidate(_));
            (version > current && (!preview || previews)).then_some((version, release.tag_name))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, tag)| tag))
}

/// A missing catalog is the normal offline state. Malformed catalogs get an explicit Home status.
pub fn latest(dir: &Path, previews: bool) -> io::Result<Option<String>> {
    match crate::profile::read_private_file(&dir.join("releases.json"), 256 * 1024) {
        Ok(data) => select(&data, env!("CARGO_PKG_VERSION"), previews),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// RC numbers sort numerically and stable releases supersede RCs of the same version.
    #[test]
    fn compare_channels_and_filter_drafts() {
        let data = br#"[{"tag_name":"v0.2.0-web-rc.12","prerelease":true,"draft":false},{"tag_name":"0.2.0-web-rc.9","prerelease":false,"draft":false},{"tag_name":"0.1.0","prerelease":false,"draft":false},{"tag_name":"8.0.0","prerelease":false,"draft":true}]"#;
        assert_eq!(
            select(data, "0.1.0-web-rc.11", false).unwrap().as_deref(),
            Some("0.1.0")
        );
        assert_eq!(
            select(data, "0.1.0", true).unwrap().as_deref(),
            Some("v0.2.0-web-rc.12")
        );
        assert_eq!(select(data, "0.2.0", true).unwrap(), None);
        assert!(select(b"{}", "0.1.0", true).is_err());
        for tag in [
            "1.2",
            "1.2.0.0",
            "1.02.3",
            "1.2.0-web-rc.+2",
            "1.2.0<script>",
        ] {
            assert!(Version::parse(tag).is_none());
        }
    }
}
