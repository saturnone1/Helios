//! Server-rendered application editor and local file selection, preserving an unsaved form.
use super::{admin::esc, catalog::App, preparation};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Component, Path},
};

type Fields = BTreeMap<String, String>;
const DRAFT_KEYS: &[&str] = &[
    "id",
    "revision",
    "name",
    "program",
    "args",
    "directory",
    "output",
    "cover",
    "detached",
    "exclude_global",
    "wait_all",
    "auto_detach",
    "exit_timeout",
    "prepare",
    "undo",
];
/// Convert a stored application into an editable draft without exposing it in a URL.
pub fn draft(id: Option<u32>, revision: u64, app: &App) -> Fields {
    let mut f = Fields::from([
        ("revision".into(), revision.to_string()),
        ("name".into(), app.name.clone()),
        (
            "program".into(),
            app.command.first().cloned().unwrap_or_default(),
        ),
        (
            "args".into(),
            app.command
                .iter()
                .skip(1)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        ("directory".into(), app.directory.clone()),
        ("output".into(), app.output.clone()),
        ("cover".into(), app.cover.clone()),
        ("prepare".into(), preparation::rows(&app.steps, false)),
        ("undo".into(), preparation::rows(&app.steps, true)),
    ]);
    f.insert(
        "detached".into(),
        app.detached
            .iter()
            .map(|args| serde_json::to_string(args).unwrap())
            .collect::<Vec<_>>()
            .join("\n"),
    );
    if let Some(id) = id {
        f.insert("id".into(), id.to_string());
    }
    for (key, enabled) in [("wait_all", app.wait_all), ("auto_detach", app.auto_detach)] {
        if enabled {
            f.insert(key.into(), "on".into());
        }
    }
    f.insert("exit_timeout".into(), app.exit_timeout.to_string());
    if app.exclude_global {
        f.insert("exclude_global".into(), "on".into());
    }
    f
}
fn hidden(key: &str, value: &str) -> String {
    format!("<input type=hidden name='{key}' value='{}'>", esc(value))
}
/// Render the same editor for a saved definition, a new app, and a returned file selection.
pub fn editor(f: &Fields, locale: &crate::locale::Catalog) -> String {
    let val = |k: &str| esc(f.get(k).map(String::as_str).unwrap_or(""));
    let app_label = |key: &str, english: &str| esc(locale.text("apps", key, english));
    let name = app_label("app_name", "Name");
    let save = esc(locale.text("_common", "save", "Save application"));
    let browse = esc(locale.text("_common", "browse", "Browse"));
    let wait = app_label("wait_all", "Wait for all application processes");
    let output = app_label("output_name", "Application output file");
    let prep = app_label("cmd_prep_name", "Preparation commands");
    let detached = app_label("detached_cmds", "Companion commands");
    let mut body = String::from("<form method=post action=/apps>");
    for k in ["id", "revision"] {
        if let Some(v) = f.get(k) {
            body += &hidden(k, v);
        }
    }
    body += &format!(
        "<label>{name}<input required maxlength=128 name=name value='{}'></label>",
        val("name")
    );
    for (key, label) in [
        ("program", "Executable"),
        (
            "directory",
            locale.text("apps", "working_dir", "Working folder"),
        ),
        ("cover", locale.text("apps", "image", "Local PNG cover")),
    ] {
        let label = esc(label);
        body += &format!(
            "<label>{label}<input {} name='{key}' value='{}'></label><button type=submit formaction='/browse/{key}' formnovalidate>{browse} {label}</button>",
            if key == "program" { "required" } else { "" },
            val(key)
        );
    }
    if cfg!(windows) {
        body += &format!(
            "<details><summary>Application lifetime</summary><label><input type=checkbox name=wait_all {}> {wait}</label><label><input type=checkbox name=auto_detach {}> Continue after a launcher exits successfully within five seconds</label><label>Graceful exit timeout (seconds)<input type=number name=exit_timeout min=0 max=30 value='{}'></label><p>Only windows in this application’s process group can be selected. Zero closes the group immediately.</p></details>",
            if f.contains_key("wait_all") {
                "checked"
            } else {
                ""
            },
            if f.contains_key("auto_detach") {
                "checked"
            } else {
                ""
            },
            val("exit_timeout")
        );
    }
    body += &format!(
        "<label>Arguments (one per line)<textarea name=args rows=3>{}</textarea></label><label>{output}<input name=output value='{}'></label><label><input type=checkbox name=exclude_global {}> Exclude global preparation commands</label><details><summary>{prep}</summary><p>Enter one JSON argument array per line. Up to four steps share five seconds. Cleanup runs in reverse order.</p><label>Before launch<textarea name=prepare>{}</textarea></label><label>Cleanup commands<textarea name=undo>{}</textarea></label></details><label>{detached}<textarea name=detached>{}</textarea></label><p>One JSON argument array per line. Companions stay open after playback and close when this host stops.</p><button type=submit>{save}</button></form>",
        val("args"),
        val("output"),
        if f.contains_key("exclude_global") {
            "checked"
        } else {
            ""
        },
        val("prepare"),
        val("undo"),
        val("detached")
    );
    body
}
/// Refuse network paths and reparse-point traversal before enumerating a Windows directory.
pub(crate) fn local_path(path: &Path, profile: &Path) -> io::Result<()> {
    let invalid = || io::Error::other("Choose an accessible local path without symbolic links.");
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(invalid());
    }
    #[cfg(windows)]
    {
        use std::{os::windows::fs::MetadataExt, path::Prefix};
        use windows_sys::Win32::{
            Storage::FileSystem::GetDriveTypeW,
            System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE},
        };
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return Err(invalid());
        };
        let Prefix::Disk(drive) = prefix.kind() else {
            return Err(invalid());
        };
        let root = [u16::from(drive), 58, 92, 0];
        // SAFETY: root is a NUL-terminated drive root valid throughout the call.
        if !matches!(
            unsafe { GetDriveTypeW(root.as_ptr()) },
            DRIVE_FIXED | DRIVE_REMOVABLE
        ) {
            return Err(invalid());
        }
        for ancestor in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
            if fs::symlink_metadata(ancestor)?.file_attributes() & 0x400 != 0 {
                return Err(invalid());
            }
        }
        let _ = profile;
    }
    #[cfg(not(windows))]
    {
        if !path.starts_with(profile)
            || path
                .ancestors()
                .take_while(|p| p.starts_with(profile))
                .any(|p| fs::symlink_metadata(p).map_or(true, |m| m.is_symlink()))
        {
            return Err(invalid());
        }
    }
    Ok(())
}
fn eligible(path: &Path, key: &str) -> bool {
    match key {
        "directory" => path.is_dir(),
        "cover" => {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("png"))
        }
        "program" => {
            path.is_file()
                && (!cfg!(windows)
                    || path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("exe")))
        }
        _ => false,
    }
}
/// Navigate or select a path using POST bodies, returning an editable draft before committing.
pub fn browse(
    key: &str,
    f: &Fields,
    profile: &Path,
    locale: &crate::locale::Catalog,
) -> io::Result<String> {
    if !matches!(key, "program" | "directory" | "cover") {
        return Err(io::Error::other("Unknown selection"));
    }
    let mut draft: Fields = f
        .iter()
        .filter(|(k, _)| DRAFT_KEYS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if f.contains_key("back") {
        return Ok(editor(&draft, locale));
    }
    let absolute_profile = std::path::absolute(profile)?;
    if let Some(v) = f.get("pick") {
        let p = Path::new(v);
        local_path(p, &absolute_profile)?;
        if !eligible(p, key) {
            return Err(io::Error::other("Selection is unavailable."));
        }
        draft.insert(key.into(), v.clone());
        return Ok(editor(&draft, locale));
    }
    let folder = f
        .get("go")
        .or_else(|| f.get("folder"))
        .map(Path::new)
        .unwrap_or(&absolute_profile);
    local_path(folder, &absolute_profile)?;
    let mut body = format!("<form method=post action='/browse/{key}'>");
    for (k, v) in &draft {
        body += &hidden(k, v);
    }
    body += &format!(
        "<label>Local folder<input name=folder value='{}'></label><label>Filter names<input type=search name=filter value='{}'></label><button>Open folder</button><button name=back value=1>Return to editor</button>",
        esc(&folder.to_string_lossy()),
        esc(f.get("filter").map(String::as_str).unwrap_or(""))
    );
    if let Some(parent) = folder.parent() {
        body += &format!(
            "<button name=go value='{}'>Parent folder</button>",
            esc(&parent.to_string_lossy())
        );
    }
    if key == "directory" {
        body += &format!(
            "<button name=pick value='{}'>Use this folder</button>",
            esc(&folder.to_string_lossy())
        );
    }
    let filter = f
        .get("filter")
        .map(|v| v.to_lowercase())
        .unwrap_or_default();
    let mut list = vec![];
    for entry in fs::read_dir(folder)?.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.to_lowercase().contains(&filter) {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() || (!kind.is_dir() && !kind.is_file()) {
            continue;
        }
        if kind.is_dir() || eligible(&path, key) {
            list.push((!kind.is_dir(), name, path));
        }
        if list.len() > 300 {
            break;
        }
    }
    let limited = list.len() > 300;
    list.truncate(300);
    list.sort();
    if limited {
        body += "<p>Showing up to 300 matches. Use the name filter to narrow the list.</p>";
    }
    body += "<ul>";
    for (file, name, path) in list {
        body += &format!(
            "<li><button name='{}' value='{}'>{} {}</button></li>",
            if file { "pick" } else { "go" },
            esc(&path.to_string_lossy()),
            if file { "Select" } else { "Open" },
            esc(&name)
        );
    }
    body += "</ul></form>";
    Ok(body)
}
