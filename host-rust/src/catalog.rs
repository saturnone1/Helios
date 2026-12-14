//! Profile-owned launch definitions with stable protocol IDs and optimistic editor revisions.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

/// One executable launched directly with its argument vector.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct App {
    pub name: String,
    pub command: Vec<String>,
    pub directory: String,
}
/// A monotonically versioned app list. Deleted IDs are never reassigned.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Catalog {
    pub revision: u64,
    next: u32,
    pub entries: BTreeMap<u32, App>,
}
impl Catalog {
    /// Read an existing catalog or expose the configured legacy command as Desktop.
    pub fn open(dir: &Path, command: &[String]) -> io::Result<Self> {
        match fs::read(dir.join("web-apps.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self {
                revision: 0,
                next: 2,
                entries: BTreeMap::from([(
                    1,
                    App {
                        name: "Desktop".into(),
                        command: command.to_owned(),
                        directory: String::new(),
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
            if app.name.trim().is_empty()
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
        staged.revision = staged
            .revision
            .checked_add(1)
            .ok_or(io::Error::other("Application revisions exhausted."))?;
        super::profile::replace(
            &dir.join("web-apps.json"),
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
