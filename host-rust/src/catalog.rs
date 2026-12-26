// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Profile-owned launch definitions with stable protocol IDs and optimistic editor revisions.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

/// One executable launched directly with its argument vector.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct App {
    pub name: String,
    pub command: Vec<String>,
    pub directory: String,
    /// Optional append-only application stdout/stderr destination.
    #[serde(default)]
    pub output: String,
    /// Absolute local PNG cover selected by the operator.
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub steps: Vec<crate::preparation::Step>,
    #[serde(default)]
    pub exclude_global: bool,
    /// Keep a Windows launcher session while any owned descendant remains.
    #[serde(default)]
    pub wait_all: bool,
    /// Allow a successful short-lived launcher to hand off to an owned descendant.
    #[serde(default)]
    pub auto_detach: bool,
    /// Requested window-close grace period, in seconds.
    #[serde(default)]
    pub exit_timeout: u8,
    /// Non-elevated companions which may outlive the streaming session.
    #[serde(default)]
    pub detached: Vec<Vec<String>>,
}
impl App {
    /// Read only a bounded local raster image. Verify the PNG signature, header and final chunk.
    pub fn cover_png(&self) -> io::Result<Vec<u8>> {
        use std::io::Read;
        let path = Path::new(&self.cover);
        let invalid = || io::Error::other("Expected a local PNG cover of at most 4 MiB.");
        #[cfg(windows)]
        super::app_editor::local_path(path, Path::new(""))?;
        if !path.is_absolute() || !path.is_file() {
            return Err(invalid());
        }
        let mut bytes = vec![];
        fs::File::open(path)?
            .take(4194305)
            .read_to_end(&mut bytes)?;
        if !valid_png(&bytes) {
            return Err(invalid());
        }
        Ok(bytes)
    }
}
/// Limit cover uploads and local covers to PNG raster data.
fn valid_png(bytes: &[u8]) -> bool {
    !(bytes.len() < 45
        || bytes.len() > 4194304
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR")
        || !bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82"))
}
/// A monotonically versioned app list. Deleted IDs are never reassigned.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Catalog {
    /// Active profile file, kept outside the serialized catalog.
    #[serde(skip)]
    filename: String,
    pub revision: u64,
    next: u32,
    pub entries: BTreeMap<u32, App>,
    /// Last committed catalog, preserved for operator rollback.
    #[serde(default)]
    pub previous: Option<BTreeMap<u32, App>>,
}
impl Catalog {
    /// Read an existing catalog or expose the configured legacy command as Desktop.
    #[cfg(test)]
    pub fn open(dir: &Path, command: &[String]) -> io::Result<Self> {
        Self::open_file(dir, command, "web-apps.json")
    }
    /// Load the selected catalog and pin subsequent edits to that generation's file.
    pub fn open_file(dir: &Path, command: &[String], filename: &str) -> io::Result<Self> {
        match fs::read(dir.join(filename)) {
            Ok(bytes) => {
                let mut catalog: Self = serde_json::from_slice(&bytes)?;
                catalog.filename = filename.into();
                Ok(catalog)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self {
                filename: filename.into(),
                revision: 0,
                next: 2,
                previous: None,
                entries: BTreeMap::from([(
                    1,
                    App {
                        name: "Desktop".into(),
                        command: command.to_owned(),
                        directory: String::new(),
                        output: String::new(),
                        cover: String::new(),
                        steps: vec![],
                        exclude_global: false,
                        wait_all: false,
                        auto_detach: false,
                        exit_timeout: 0,
                        detached: vec![],
                    },
                )]),
            }),
            Err(e) => Err(e),
        }
    }
    /// Commit one validated edit to disk before making it visible to clients.
    pub fn edit(
        &mut self,
        dir: &Path,
        revision: u64,
        id: Option<u32>,
        entry: Option<App>,
    ) -> io::Result<()> {
        if self.revision != revision || id.is_some_and(|key| !self.entries.contains_key(&key)) {
            return Err(io::Error::other(
                "Application list changed. Reload and retry.",
            ));
        }
        let mut staged = self.clone();
        if let Some(app) = entry {
            if !app.cover.is_empty() {
                app.cover_png()?;
            }
            if app.exit_timeout > 30
                || (!cfg!(windows) && (app.auto_detach || app.wait_all || app.exit_timeout != 0))
                || app.detached.len() > 4
                || !app
                    .detached
                    .iter()
                    .all(|args| crate::preparation::valid_command(args))
                || app.steps.len() > 4
                || !app.steps.iter().all(|s| s.valid())
                || (!app.output.is_empty()
                    && app.output != "null"
                    && (!Path::new(&app.output).is_absolute()
                        || !Path::new(&app.output).parent().is_some_and(Path::is_dir)
                        || Path::new(&app.output).is_dir()))
                || app.name.trim().is_empty()
                || app.name.len() > 128
                || app.name.chars().any(char::is_control)
                || app
                    .command
                    .first()
                    .is_none_or(|p| !Path::new(p).is_absolute() || !Path::new(p).is_file())
                || (!app.directory.is_empty()
                    && (!Path::new(&app.directory).is_absolute()
                        || !Path::new(&app.directory).is_dir()))
            {
                return Err(io::Error::other(
                    "Enter a name, an existing absolute executable path and an optional working folder.",
                ));
            }
            let key = match id {
                Some(id) => id,
                None => {
                    let key = staged.next;
                    staged.next = key
                        .checked_add(1)
                        .ok_or(io::Error::other("Application IDs exhausted."))?;
                    key
                }
            };
            staged.entries.insert(key, app);
        } else if let Some(key) = id {
            staged.entries.remove(&key);
        } else {
            return Err(io::Error::other("Select an application to delete."));
        }
        self.commit(dir, staged)
    }
    /// Install one uploaded PNG in the private profile and version its application association.
    pub fn upload_cover(&mut self, dir: &Path, rev: u64, id: u32, bytes: &[u8]) -> io::Result<()> {
        if rev != self.revision || !self.entries.contains_key(&id) || !valid_png(bytes) {
            return Err(io::Error::other("Invalid PNG or stale application."));
        }
        let folder = dir.join("uploaded-covers");
        match fs::create_dir(&folder) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            res => res?,
        }
        let m = fs::symlink_metadata(&folder)?;
        if !m.is_dir() {
            return Err(io::Error::other("Invalid cover folder."));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return Err(io::Error::other("Invalid cover folder."));
            }
        }
        let path = folder.join(format!("{}.png", hex::encode(openssl::sha::sha256(bytes))));
        let new = !path.try_exists()?;
        if !new && super::profile::read_private_file(&path, 4194304)? != bytes {
            return Err(io::Error::other(
                "Stored cover does not match its contents.",
            ));
        }
        if new {
            let mut total = bytes.len() as u64;
            for entry in fs::read_dir(&folder)? {
                total = total.saturating_add(entry?.metadata()?.len());
            }
            if total > 32 * 1024 * 1024 {
                return Err(io::Error::other("Cover storage is full."));
            }
            super::profile::replace_bytes(&path, bytes)?;
        }
        let mut staged = self.clone();
        staged.entries.get_mut(&id).unwrap().cover = path.to_string_lossy().into_owned();
        let result = self.commit(dir, staged);
        if new && result.is_err() {
            let _ = fs::remove_file(path);
        }
        result
    }
    /// Copy a current catalog cover by stable ID, or clear the target cover with the same stale-editor check.
    pub fn change_cover(
        &mut self,
        dir: &Path,
        rev: u64,
        id: u32,
        source: Option<u32>,
    ) -> io::Result<()> {
        if rev != self.revision || !self.entries.contains_key(&id) {
            return Err(io::Error::other("Application list changed."));
        }
        if let Some(source) = source {
            let app = self
                .entries
                .get(&source)
                .filter(|_| source != id)
                .ok_or_else(|| io::Error::other("Cover source changed."))?;
            let bytes = app.cover_png()?;
            return self.upload_cover(dir, rev, id, &bytes);
        }
        let mut staged = self.clone();
        staged.entries.get_mut(&id).unwrap().cover.clear();
        self.commit(dir, staged)
    }
    /// Restore the preceding catalog without recycling identifiers or accepting stale forms.
    pub fn restore(&mut self, dir: &Path, revision: u64) -> io::Result<()> {
        if self.revision != revision {
            return Err(io::Error::other(
                "Application list changed. Reload and retry.",
            ));
        }
        let mut staged = self.clone();
        staged.entries = staged
            .previous
            .take()
            .ok_or(io::Error::other("There is no previous application list."))?;
        self.commit(dir, staged)
    }
    fn commit(&mut self, dir: &Path, mut staged: Self) -> io::Result<()> {
        staged.previous = Some(self.entries.clone());
        staged.revision = staged
            .revision
            .checked_add(1)
            .ok_or(io::Error::other("Application revisions exhausted."))?;
        super::profile::replace(
            &dir.join(&self.filename),
            &serde_json::to_string_pretty(&staged)?,
        )?;
        *self = staged;
        Ok(())
    }
    /// Render the authenticated GameStream list using the persisted ID on each row.
    pub fn xml(&self) -> String {
        self.entries.iter().map(|(id,app)|format!("<App><AppTitle>{}</AppTitle><ID>{id}</ID><IsHdrSupported>0</IsHdrSupported></App>",super::admin::esc(&app.name))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Verify stable identities, escaped titles, stale editors and durable rollback on a failed write.
    #[test]
    fn catalog_commit() {
        let mut nonce = [0; 16];
        openssl::rand::rand_bytes(&mut nonce).unwrap();
        let dir = std::env::temp_dir().join(hex::encode(nonce));
        fs::create_dir(&dir).unwrap();
        let mut catalog = Catalog::open(&dir, &[]).unwrap();
        let app = App {
            name: "Demo <&>".into(),
            command: vec![std::env::current_exe().unwrap().display().to_string()],
            directory: String::new(),
            output: String::new(),
            cover: String::new(),
            steps: vec![],
            exclude_global: false,
            wait_all: false,
            auto_detach: false,
            exit_timeout: 0,
            detached: vec![],
        };
        assert!(catalog.edit(&dir, 0, Some(100), Some(app.clone())).is_err());
        assert!(catalog.edit(&dir, 0, None, Some(App::default())).is_err());
        catalog.edit(&dir, 0, None, Some(app.clone())).unwrap();
        assert!(catalog.xml().contains("Demo &lt;&amp;&gt;"));
        assert_eq!(Catalog::open(&dir, &[]).unwrap().entries[&2].name, app.name);
        assert!(catalog.edit(&dir, 0, Some(2), None).is_err());
        assert!(catalog.edit(&dir.join("absent"), 1, Some(2), None).is_err());
        assert_eq!(catalog.revision, 1);
        catalog.edit(&dir, 1, Some(2), None).unwrap();
        catalog.edit(&dir, 2, None, Some(app)).unwrap();
        assert!(!catalog.entries.contains_key(&2));
        assert!(catalog.entries.contains_key(&3));
        fs::remove_dir_all(dir).unwrap();
    }
}
