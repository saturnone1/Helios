// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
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
/// Reuse the baseline label for controls with no product-specific English wording.
pub fn label(key: &str) -> &str {
    LABELS["config"][key].as_str().unwrap_or(key)
}
/// Read the legacy English name for a palette, including its spelling and accents.
pub fn theme_label(key: &str) -> &str {
    LABELS["navbar"][key].as_str().unwrap_or(key)
}
/// Describe the concrete limitation for one settings family.
fn reason(group: &str) -> &'static str {
    match group {
        "nv" | "qsv" => {
            "Encoder controls require a successful local hardware encode. Host-wide driver policy controls remain unavailable."
        }
        "vaapi" | "vt" | "vulkan" => {
            "This encoder backend is unavailable in the current Rust host."
        }
        "amd" => "The Rust AMF backend requires Windows.",
        "network" => {
            "The managed host accepts loopback connections. This policy has no runtime editor."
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
pub fn settings(query: &str, windows: bool, locale: &crate::locale::Catalog) -> String {
    let mut body = String::new();
    for group in GROUPS.iter() {
        let mut rows = String::new();
        for key in group.options.keys() {
            if crate::codec::vendors().iter().any(|(vendor, available)| {
                *available && crate::hardware::keys(vendor).contains(&key.as_str())
            }) {
                continue;
            }

            if matches!(
                key.as_str(),
                "sunshine_name"
                    | "keyboard"
                    | "mouse"
                    | "sw_preset"
                    | "sw_tune"
                    | "notify_pre_releases"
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
                    | "lan_encryption_mode"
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
                    || key == "capture"
                    || key == "adapter_name"
                    || key == "output_name"
                    || key == "fp16_sdr_gamma_encoded"
                    || key == "audio_sink"
                    || key == "external_audio"
                    || key == "minimum_fps_target"
                    || key == "always_send_scancodes"))
            {
                continue;
            }
            let english = LABELS["config"][key].as_str().unwrap_or(key);
            let label = locale.text("config", key, english);
            if !key.contains(query)
                && !english.to_lowercase().contains(query)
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
            esc(locale.text("config", group.title.trim_start_matches("config."), title)),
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
        assert!(
            settings("amd_quality", false, &crate::locale::Catalog::load("en"))
                .contains("requires Windows")
        );
        assert!(settings("amd_quality", true, &crate::locale::Catalog::load("en")).is_empty());
        for platform in ["windows", "linux", "macos"] {
            let view = repairs(platform);
            assert!(view.contains(platform));
            assert_eq!(view.matches("Unavailable.").count(), 4);
            assert!(!view.contains("<form"));
        }
    }
}
