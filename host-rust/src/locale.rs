// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Render product-owned labels from the existing bundled Sunshine language catalogs.
use serde_json::Value;

macro_rules! catalogs {
    ($($name:literal => $label:literal),+) => {
        pub const CHOICES: &[(&str,&str)] = &[$(($name,$label)),+];
        fn data(name: &str) -> Option<&'static str> {
            match name { $($name => Some(include_str!(concat!("../../src_assets/common/assets/web/public/assets/locale/", $name, ".json"))),)+ _ => None }
        }
    }
}
catalogs!(
    "bg" => "Български (Bulgarian)",
    "cs" => "Čeština (Czech)",
    "de" => "Deutsch (German)",
    "en" => "English",
    "en_GB" => "English, United Kingdom",
    "en_US" => "English, United States",
    "es" => "Español (Spanish)",
    "fr" => "Français (French)",
    "hu" => "Magyar (Hungarian)",
    "it" => "Italiano (Italian)",
    "ja" => "日本語 (Japanese)",
    "ko" => "한국어 (Korean)",
    "pl" => "Polski (Polish)",
    "pt" => "Português (Portuguese)",
    "pt_BR" => "Português, Brasileiro (Portuguese, Brazilian)",
    "ru" => "Русский (Russian)",
    "sv" => "svenska (Swedish)",
    "tr" => "Türkçe (Turkish)",
    "uk" => "Українська (Ukranian)",
    "vi" => "Tiếng Việt (Vietnamese)",
    "zh" => "简体中文 (Chinese Simplified)",
    "zh_TW" => "繁體中文 (Chinese Traditional)"
);
/// One immutable translation catalog per host generation. User values are never translated.
pub struct Catalog {
    pub language: String,
    messages: Value,
}
impl Catalog {
    pub fn load(name: &str) -> Self {
        Self {
            language: name.replace('_', "-"),
            messages: if name == "en" {
                Value::Null
            } else {
                data(name)
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or(Value::Null)
            },
        }
    }
    pub fn text<'a>(&'a self, group: &str, key: &str, fallback: &'a str) -> &'a str {
        self.messages
            .get(group)
            .and_then(|g| g.get(key))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
    }
    pub fn label<'a>(&'a self, label: &'a str) -> &'a str {
        let (group, key) = match label {
            "Home" => ("navbar", "home"),
            "Applications" => ("navbar", "applications"),
            "Settings" => ("navbar", "configuration"),
            "Account" => ("navbar", "password"),
            "Sign out" => ("navbar", "logout"),
            "Diagnostics" => ("navbar", "troubleshoot"),
            "PIN pairing" => ("pin", "pin_pairing"),
            "Sign in" => ("welcome", "login"),
            "Welcome" => ("welcome", "greeting"),
            _ => return label,
        };
        self.text(group, key, label)
    }
}
/// Sort names using the Windows user's collation with the legacy base sensitivity.
pub fn compare_names(left: &str, right: &str) -> std::cmp::Ordering {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::{
            CompareStringEx, NORM_IGNORECASE, NORM_IGNORENONSPACE,
        };
        let left: Vec<u16> = left.encode_utf16().collect();
        let right: Vec<u16> = right.encode_utf16().collect();
        let result = unsafe {
            CompareStringEx(
                std::ptr::null(),
                NORM_IGNORECASE | NORM_IGNORENONSPACE,
                left.as_ptr(),
                left.len() as i32,
                right.as_ptr(),
                right.len() as i32,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
        if result != 0 {
            return result.cmp(&2);
        }
    }
    left.to_lowercase().cmp(&right.to_lowercase())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_catalogs_load_and_fall_back_per_label() {
        for (name, _) in CHOICES {
            assert!(serde_json::from_str::<Value>(data(name).unwrap()).is_ok());
        }
        let ko = Catalog::load("ko");
        assert_ne!(ko.label("Home"), "Home");
        assert_eq!(ko.label("File grants"), "File grants");
        assert_eq!(Catalog::load("en_GB").language, "en-GB");
    }
}
