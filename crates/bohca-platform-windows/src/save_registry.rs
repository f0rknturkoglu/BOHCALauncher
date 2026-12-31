//! Safe export and import of game saves stored in the Windows registry.
//!
//! Only `HKEY_CURRENT_USER\Software\<Vendor>...` paths outside sensitive Windows subtrees
//! are permitted (enforced by [`bohca_core::saves::normalize_registry_key`]).
use anyhow::Result;
use bohca_core::saves::normalize_registry_key;
use serde::{Deserialize, Serialize};

const MAX_DEPTH: usize = 16;
const MAX_ENTRIES: usize = 10_000;
const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistryKind {
    None,
    Sz,
    ExpandSz,
    Binary,
    Dword,
    DwordBigEndian,
    MultiSz,
    Qword,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistryEntry {
    pub name: String,
    pub kind: RegistryKind,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistryTree {
    pub path: String,
    pub values: Vec<RegistryEntry>,
    pub subkeys: Vec<RegistryTree>,
}

/// Counts total registry value entries and byte payload size across exported trees.
pub fn count_entries(trees: &[RegistryTree]) -> (usize, u64) {
    let mut entries = 0usize;
    let mut bytes = 0u64;
    for tree in trees {
        entries += tree.values.len();
        bytes += tree
            .values
            .iter()
            .map(|v| v.bytes.len() as u64)
            .sum::<u64>();
        let (sub_entries, sub_bytes) = count_entries(&tree.subkeys);
        entries += sub_entries;
        bytes += sub_bytes;
    }
    (entries, bytes)
}

#[cfg(windows)]
pub use native::{existing_keys, export_key, import_tree};

#[cfg(not(windows))]
pub fn existing_keys(_: &[String]) -> Vec<String> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn export_key(full_path: &str) -> Result<Option<RegistryTree>> {
    anyhow::ensure!(
        normalize_registry_key(full_path).is_some(),
        "unsupported registry key path: {full_path}"
    );
    Ok(None)
}

#[cfg(not(windows))]
pub fn import_tree(tree: &RegistryTree) -> Result<()> {
    anyhow::ensure!(
        normalize_registry_key(&tree.path).is_some(),
        "unsupported registry key path: {}",
        tree.path
    );
    Ok(())
}

#[cfg(windows)]
mod native {
    use super::{
        MAX_BYTES, MAX_DEPTH, MAX_ENTRIES, RegistryEntry, RegistryKind, RegistryTree, Result,
        normalize_registry_key,
    };
    use anyhow::{Context, ensure};
    use winreg::{
        RegKey, RegValue,
        enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, RegType},
    };

    fn from_reg_type(vtype: RegType) -> Option<RegistryKind> {
        match vtype {
            RegType::REG_NONE => Some(RegistryKind::None),
            RegType::REG_SZ => Some(RegistryKind::Sz),
            RegType::REG_EXPAND_SZ => Some(RegistryKind::ExpandSz),
            RegType::REG_BINARY => Some(RegistryKind::Binary),
            RegType::REG_DWORD => Some(RegistryKind::Dword),
            RegType::REG_DWORD_BIG_ENDIAN => Some(RegistryKind::DwordBigEndian),
            RegType::REG_MULTI_SZ => Some(RegistryKind::MultiSz),
            RegType::REG_QWORD => Some(RegistryKind::Qword),
            _ => None,
        }
    }

    fn to_reg_type(kind: RegistryKind) -> RegType {
        match kind {
            RegistryKind::None => RegType::REG_NONE,
            RegistryKind::Sz => RegType::REG_SZ,
            RegistryKind::ExpandSz => RegType::REG_EXPAND_SZ,
            RegistryKind::Binary => RegType::REG_BINARY,
            RegistryKind::Dword => RegType::REG_DWORD,
            RegistryKind::DwordBigEndian => RegType::REG_DWORD_BIG_ENDIAN,
            RegistryKind::MultiSz => RegType::REG_MULTI_SZ,
            RegistryKind::Qword => RegType::REG_QWORD,
        }
    }

    /// Returns the subset of normalized `HKCU\Software\...` keys that currently exist.
    pub fn existing_keys(keys: &[String]) -> Vec<String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let mut found = Vec::new();
        for key in keys {
            if let Some((full, subkey)) = normalize_registry_key(key)
                && hkcu.open_subkey_with_flags(&subkey, KEY_READ).is_ok()
                && !found.contains(&full)
            {
                found.push(full);
            }
        }
        found
    }

    /// Recursively exports a validated `HKCU\Software\...` key, or `Ok(None)` if absent.
    pub fn export_key(full_path: &str) -> Result<Option<RegistryTree>> {
        let (normalized, subkey) = normalize_registry_key(full_path)
            .with_context(|| format!("disallowed registry save path: {full_path}"))?;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey_with_flags(&subkey, KEY_READ) else {
            return Ok(None);
        };
        let mut entries = 0usize;
        let mut bytes = 0usize;
        let tree = read_tree(&key, normalized, 0, &mut entries, &mut bytes)?;
        Ok(Some(tree))
    }

    fn read_tree(
        key: &RegKey,
        path: String,
        depth: usize,
        total_entries: &mut usize,
        total_bytes: &mut usize,
    ) -> Result<RegistryTree> {
        ensure!(depth <= MAX_DEPTH, "registry key nesting exceeds limit");
        let mut values = Vec::new();
        for item in key.enum_values() {
            let (name, value) = item?;
            let Some(kind) = from_reg_type(value.vtype) else {
                continue;
            };
            *total_entries += 1;
            *total_bytes += value.bytes.len();
            ensure!(
                *total_entries <= MAX_ENTRIES,
                "registry save exceeds entry limit"
            );
            ensure!(
                *total_bytes <= MAX_BYTES,
                "registry save exceeds size limit"
            );
            values.push(RegistryEntry {
                name,
                kind,
                bytes: value.bytes.to_vec(),
            });
        }
        values.sort_by(|a, b| a.name.cmp(&b.name));

        let mut names: Vec<String> = key.enum_keys().filter_map(Result::ok).collect();
        names.sort();
        let mut subkeys = Vec::new();
        for name in names {
            let Ok(child) = key.open_subkey_with_flags(&name, KEY_READ) else {
                continue;
            };
            let child_path = format!("{path}\\{name}");
            subkeys.push(read_tree(
                &child,
                child_path,
                depth + 1,
                total_entries,
                total_bytes,
            )?);
        }
        Ok(RegistryTree {
            path,
            values,
            subkeys,
        })
    }

    /// Writes an exported registry tree back under `HKEY_CURRENT_USER`, validating every path.
    pub fn import_tree(tree: &RegistryTree) -> Result<()> {
        let (_, subkey) = normalize_registry_key(&tree.path)
            .with_context(|| format!("disallowed registry save path: {}", tree.path))?;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey_with_flags(&subkey, KEY_WRITE)
            .with_context(|| format!("could not open registry key: {}", tree.path))?;
        for entry in &tree.values {
            let raw = RegValue {
                bytes: entry.bytes.clone().into(),
                vtype: to_reg_type(entry.kind),
            };
            key.set_raw_value(&entry.name, &raw)
                .with_context(|| format!("could not write registry value: {}", entry.name))?;
        }
        for child in &tree.subkeys {
            import_tree(child)?;
        }
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use anyhow::Context;
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS},
    };

    struct TestKeyGuard {
        subkey: String,
    }

    impl Drop for TestKeyGuard {
        fn drop(&mut self) {
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            let _ = hkcu.delete_subkey_all(&self.subkey);
        }
    }

    #[test]
    fn registry_export_and_import_round_trip() -> Result<()> {
        let unique = format!(
            "Software\\BOHCA_Test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let full = format!("HKEY_CURRENT_USER\\{unique}");
        let _guard = TestKeyGuard {
            subkey: unique.clone(),
        };

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (root, _) = hkcu.create_subkey_with_flags(&unique, KEY_ALL_ACCESS)?;
        root.set_value("Player", &"Alice")?;
        root.set_value("Level", &42u32)?;
        root.set_value("Score", &999_999_999_999u64)?;
        root.set_value("Flags", &vec!["one".to_owned(), "two".to_owned()])?;
        let (nested, _) = root.create_subkey_with_flags("Slot1", KEY_ALL_ACCESS)?;
        nested.set_raw_value(
            "Blob",
            &winreg::RegValue {
                vtype: winreg::enums::RegType::REG_BINARY,
                bytes: vec![1, 2, 3, 255].into(),
            },
        )?;

        assert_eq!(
            existing_keys(std::slice::from_ref(&full)),
            vec![full.clone()]
        );
        let exported = export_key(&full)?.context("expected exported tree")?;
        let (count, bytes) = count_entries(std::slice::from_ref(&exported));
        assert_eq!(count, 5);
        assert!(bytes > 0);

        hkcu.delete_subkey_all(&unique)?;
        assert!(export_key(&full)?.is_none());

        import_tree(&exported)?;
        let reexported = export_key(&full)?.context("expected reexported tree")?;
        assert_eq!(exported, reexported);
        Ok(())
    }

    #[test]
    fn registry_rejects_disallowed_paths() {
        for bad in [
            r"HKEY_LOCAL_MACHINE\Software\BOHCA_Test",
            r"HKEY_CURRENT_USER\Software",
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run",
        ] {
            assert!(export_key(bad).is_err());
            assert!(
                import_tree(&RegistryTree {
                    path: bad.to_owned(),
                    values: Vec::new(),
                    subkeys: Vec::new(),
                })
                .is_err()
            );
        }
    }
}
