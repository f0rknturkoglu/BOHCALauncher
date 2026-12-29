//! The language Windows itself is shown in.

use bohca_core::i18n::Language;

/// The country that Windows is set to, with two letters.
#[cfg(windows)]
pub fn system_country() -> Option<String> {
    use windows::Win32::Globalization::GetUserDefaultGeoName;
    let mut name = [0_u16; 16];
    // SAFETY: Windows writes at most the length of `name`, which outlives the call.
    let written = unsafe { GetUserDefaultGeoName(&mut name) };
    let length = usize::try_from(written).ok()?.checked_sub(1)?;
    let name = String::from_utf16_lossy(name.get(..length)?).to_uppercase();
    // Regions of several countries have a number instead.
    (name.len() == 2 && name.bytes().all(|b| b.is_ascii_uppercase())).then_some(name)
}

#[cfg(not(windows))]
pub fn system_country() -> Option<String> {
    None
}

#[cfg(windows)]
pub fn system_language() -> Language {
    use windows::Win32::Globalization::{
        GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES,
    };
    let mut name = [0_u16; 85];
    // SAFETY: Windows writes at most the length of `name`, which outlives the call.
    let written = unsafe {
        LCIDToLocaleName(
            u32::from(GetUserDefaultUILanguage()),
            Some(&mut name),
            LOCALE_ALLOW_NEUTRAL_NAMES,
        )
    };
    let length = usize::try_from(written).unwrap_or_default();
    let tag = name.get(..length.saturating_sub(1)).unwrap_or_default();
    Language::from_tag(&String::from_utf16_lossy(tag))
}

#[cfg(not(windows))]
pub fn system_language() -> Language {
    Language::from_tag(&std::env::var("LANG").unwrap_or_default())
}
