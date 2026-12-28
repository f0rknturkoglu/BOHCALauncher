//! The language Windows itself is shown in.

use bohca_core::i18n::Language;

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
