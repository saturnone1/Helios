//! Read-only descriptions of legacy capabilities without a Rust backend in this build.
use super::admin::esc;
use serde::Deserialize;
use std::sync::LazyLock;

/// Settings grouped using the existing WebUI inventory and English titles.
#[derive(Deserialize)]
struct Group {
    id: String,
    #[serde(rename = "nameKey")]
    title: String,
    options: std::collections::BTreeMap<String, serde_json::Value>,
}
static GROUPS: LazyLock<Vec<Group>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../src_assets/common/assets/web/configs/config_tabs.json"
    ))
    .expect("bundled settings metadata")
});
static LABELS: LazyLock<serde_json::Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../src_assets/common/assets/web/public/assets/locale/en.json"
    ))
    .expect("bundled English labels")
});
/// Describe the concrete limitation for one settings family.
fn reason(group: &str) -> &'static str {
    match group {
        "nv" | "qsv" | "vaapi" | "vt" | "vulkan" => {
            "This Rust media pipeline supports software H.264 and Windows AMD AMF. This encoder backend is unavailable."
        }
        "amd" => "The Rust AMF backend requires Windows.",
        "network" => {
            "The managed host uses its launch-time port and loopback transport policy. This network setting has no runtime editor."
        }
        "files" => {
            "The managed host owns its identity, credentials and state files within its private profile."
        }
        "input" => {
            "The Rust input path currently handles keyboard, pointer position and mouse buttons. This input option has no backing implementation."
        }
        "av" => "The capture or device setting has no corresponding Rust management backend.",
        "general" => {
            "The Rust host has no runtime implementation for this general or service preference."
        }
        _ => "The Rust host has no runtime implementation for this setting.",
    }
}
/// Explain all missing options, with search covering their legacy names and translated labels.
pub fn settings(query: &str, windows: bool) -> String {
    let mut body = String::new();
    for group in GROUPS.iter() {
        let mut rows = String::new();
        for key in group.options.keys() {
            if matches!(
                key.as_str(),
                "sunshine_name"
                    | "keyboard"
                    | "mouse"
                    | "sw_preset"
                    | "sw_tune"
                    | "max_bitrate"
                    | "min_threads"
                    | "encoder"
                    | "ping_timeout"
                    | "packetsize"
                    | "locale"
                    | "hevc_mode"
                    | "av1_mode"
                    | "port"
                    | "bind_address"
                    | "address_family"
                    | "fec_percentage"
                    | "keybindings"
                    | "key_repeat_delay"
                    | "key_repeat_frequency"
                    | "external_ip"
                    | "min_log_level"
                    | "file_apps"
                    | "credentials_file"
                    | "file_state"
                    | "cert"
                    | "pkey"
                    | "log_path"
                    | "stream_audio"
                    | "global_prep_cmd"
                    | "key_rightalt_to_key_win"
            ) || (windows
                && (group.id == "amd"
                    || key == "qp"
                    || key == "high_resolution_scrolling"
                    || key == "adapter_name"
                    || key == "minimum_fps_target"
                    || key == "always_send_scancodes"))
            {
                continue;
            }
            let label = LABELS["config"][key].as_str().unwrap_or(key);
            if !key.contains(query)
                && !label.to_lowercase().contains(query)
                && !group.id.contains(query)
            {
                continue;
            }
            rows += &format!("<li>{} <code>{}</code></li>", esc(label), esc(key));
        }
        if rows.is_empty() {
            continue;
        }
        let title = LABELS["config"][group.title.trim_start_matches("config.")]
            .as_str()
            .unwrap_or(&group.id);
        body += &format!(
            "<details {}><summary>{}</summary><p>{}</p><ul>{rows}</ul></details>",
            if query.is_empty() { "" } else { "open" },
            esc(title),
            reason(&group.id)
        );
    }
    if body.is_empty() {
        body
    } else {
        format!("<section><h2>Unavailable settings</h2>{body}</section>")
    }
}
/// Render platform-specific recovery contracts; unavailable operations never have submit controls.
pub fn repairs(platform: &str) -> String {
    let items = [
        (
            "Service permissions",
            "The local host runs as the signed-in user. OS permission changes are unavailable.",
        ),
        (
            "Virtual input status and license",
            "A compatible Windows driver integration is required.",
        ),
        (
            "Reset display persistence",
            "Requires a display configuration backend and an isolated display test environment.",
        ),
        (
            "Reset portal authorization",
            "Requires the Linux desktop portal capture backend.",
        ),
    ];
    let mut body = format!(
        "<section><h2>Platform recovery</h2><p>Host platform: {}</p>",
        esc(platform)
    );
    for (title, detail) in items {
        body +=
            &format!("<details><summary>{title}</summary><p>Unavailable. {detail}</p></details>");
    }
    body += "</section>";
    body
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Platform stand-ins exercise visibility and failure-only contracts without accessing devices.
    #[test]
    fn unavailable_contracts() {
        assert!(settings("amd_quality", false).contains("requires Windows"));
        assert!(settings("amd_quality", true).is_empty());
        for platform in ["windows", "linux", "macos"] {
            let view = repairs(platform);
            assert!(view.contains(platform));
            assert_eq!(view.matches("Unavailable.").count(), 4);
            assert!(!view.contains("<form"));
        }
    }
}
