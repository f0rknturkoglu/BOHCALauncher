//! DPAPI boundary for Amazon's game_entitlements.value only. No login/token
//! store is accessed. Native allocation is cleared and freed exactly once.
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData},
};
struct OwnedBlob(CRYPT_INTEGER_BLOB);
impl OwnedBlob {
    fn bytes(&self) -> Result<&[u8]> {
        ensure!(
            !self.0.pbData.is_null() && (1..=1024 * 1024).contains(&self.0.cbData),
            t!("windows.unexpected_protected_game_metadata")
        );
        // SAFETY: DPAPI allocated cbData bytes and the guard retains ownership.
        Ok(unsafe { std::slice::from_raw_parts(self.0.pbData, self.0.cbData as usize) })
    }
}
impl Drop for OwnedBlob {
    fn drop(&mut self) {
        if !self.0.pbData.is_null() {
            // SAFETY: a successful DPAPI call owns this allocation; each byte is
            // writable, and LocalFree is the documented matching deallocator.
            unsafe {
                for i in 0..self.0.cbData as usize {
                    self.0.pbData.add(i).write_volatile(0);
                }
                let _ = LocalFree(Some(HLOCAL(self.0.pbData.cast())));
            }
        }
    }
}
pub fn unprotect_amazon_entitlement(data: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        (20..=1024 * 1024).contains(&data.len()),
        t!("windows.invalid_protected_game_metadata_size")
    );
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: input remains alive throughout the synchronous call and is not
    // modified by DPAPI. Output is writable; entropy, description and prompts
    // are absent. UI_FORBIDDEN prevents any authentication prompt.
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .context(t!("windows.cannot_read_cached_game_metadata_for"))?;
    let owned = OwnedBlob(output);
    Ok(owned.bytes()?.to_vec())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_user_dpapi_metadata_roundtrip_and_invalid_blob() -> Result<()> {
        use windows::Win32::Security::Cryptography::CryptProtectData;
        let value = br#"{"ProductTitle":"Synthetic fixture"}"#;
        let input = CRYPT_INTEGER_BLOB {
            cbData: value.len() as u32,
            pbData: value.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        // SAFETY: live bounded input and writable output; no entropy or UI.
        unsafe {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }?;
        let protected = OwnedBlob(output);
        assert_eq!(unprotect_amazon_entitlement(protected.bytes()?)?, value);
        assert!(unprotect_amazon_entitlement(&[0; 64]).is_err());
        Ok(())
    }
}
