//! What is known about where a game keeps its saves.
use serde::{Deserialize, Serialize};

/// One place, as a path with placeholders such as `<winDocuments>` and with wildcards.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveRule {
    pub path: String,
    /// Only for copies from this store, named as in the Ludusavi manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameSaves {
    /// Every name the game is known by, reduced by [`title_key`].
    pub titles: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steam: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gog: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<SaveRule>,
    /// Some or all saves lie in the Windows registry.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub registry: bool,
    /// Normalized `HKEY_CURRENT_USER\Software\...` save keys eligible for backup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registry_keys: Vec<String>,
}

const DISALLOWED_REGISTRY_PREFIXES: &[&str] = &[
    "software\\microsoft\\windows",
    "software\\microsoft\\windows nt",
    "software\\policies",
    "software\\classes",
    "software\\clients",
    "software\\registeredapplications",
];

/// Validates and normalizes a Windows registry save key path.
/// Only `HKEY_CURRENT_USER\Software\<Vendor>...` paths outside sensitive Windows subtrees
/// are accepted. Returns `(full_path, subkey)`.
pub fn normalize_registry_key(raw: &str) -> Option<(String, String)> {
    if raw.contains('\0') {
        return None;
    }
    let normalized = raw.trim().replace('/', "\\");
    let parts: Vec<&str> = normalized
        .split('\\')
        .filter(|part| !part.is_empty())
        .collect();
    let (hive, rest) = parts.split_first()?;
    if !hive.eq_ignore_ascii_case("HKEY_CURRENT_USER") && !hive.eq_ignore_ascii_case("HKCU") {
        return None;
    }
    // Require at least `Software\<Vendor>` so we never touch the whole Software hive.
    if rest.len() < 2 || !rest[0].eq_ignore_ascii_case("Software") {
        return None;
    }
    if rest.iter().any(|part| *part == ".." || *part == ".") {
        return None;
    }
    let subkey = rest.join("\\");
    // Programs of 32 bits have a second tree with the same keys in it.
    let lower = format!("{}\\", subkey.to_ascii_lowercase());
    let lower = lower.replacen("software\\wow6432node\\", "software\\", 1);
    // A key above a disallowed one would bring it along.
    if DISALLOWED_REGISTRY_PREFIXES.iter().any(|prefix| {
        let prefix = format!("{prefix}\\");
        lower.starts_with(&prefix) || prefix.starts_with(&lower)
    }) {
        return None;
    }
    Some((format!("HKEY_CURRENT_USER\\{subkey}"), subkey))
}

/// Reduces a title to its letters and digits, so that punctuation and ™ do not matter.
pub fn title_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_registry_key_accepts_safe_hkcu_software_keys() {
        assert_eq!(
            normalize_registry_key("HKEY_CURRENT_USER/Software/Vendor/Game/"),
            Some((
                "HKEY_CURRENT_USER\\Software\\Vendor\\Game".to_owned(),
                "Software\\Vendor\\Game".to_owned()
            ))
        );
        assert_eq!(
            normalize_registry_key(r"hkcu\software\Acme"),
            Some((
                "HKEY_CURRENT_USER\\software\\Acme".to_owned(),
                "software\\Acme".to_owned()
            ))
        );
    }

    #[test]
    fn normalize_registry_key_accepts_games_beside_disallowed_keys() {
        for raw in [
            r"HKEY_CURRENT_USER\Software\Microsoft\Microsoft Games\Halo",
            r"HKEY_CURRENT_USER\Software\Microsoft\WindowsGame",
            r"HKEY_CURRENT_USER\Software\Wow6432Node\Vendor\Game",
        ] {
            assert!(normalize_registry_key(raw).is_some(), "should accept {raw}");
        }
    }

    #[test]
    fn normalize_registry_key_rejects_unsafe_or_foreign_keys() {
        for raw in [
            r"HKEY_LOCAL_MACHINE\Software\Vendor\Game",
            r"HKLM\Software\Vendor\Game",
            r"HKEY_CURRENT_USER\Software",
            r"HKEY_CURRENT_USER\Environment",
            r"HKEY_CURRENT_USER\Software\..\System",
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run",
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows NT\CurrentVersion\Winlogon",
            r"hkcu/software/microsoft/windows nt",
            r"HKEY_CURRENT_USER\Software\Microsoft",
            r"HKEY_CURRENT_USER\Software\Wow6432Node",
            r"HKEY_CURRENT_USER\Software\Wow6432Node\Microsoft\Windows\CurrentVersion\Run",
            r"HKEY_CURRENT_USER\Software\Policies\Microsoft",
            r"HKEY_CURRENT_USER\Software\Classes\exefile",
            r"HKEY_CURRENT_USER\Software\Clients\Mail",
            r"HKEY_CURRENT_USER\Software\RegisteredApplications",
            "HKEY_CURRENT_USER\\Software\\Bad\0Key",
        ] {
            assert_eq!(normalize_registry_key(raw), None, "should reject {raw}");
        }
    }
}
