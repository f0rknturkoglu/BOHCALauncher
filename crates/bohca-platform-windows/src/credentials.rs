//! Small WinCred FFI boundary. Generic credentials belong to the current user.
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use windows::{
    Win32::Security::Credentials::{
        CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW,
        CredDeleteW, CredFree, CredReadW, CredWriteW,
    },
    core::{PCWSTR, PWSTR},
};

fn target(name: &str) -> Result<Vec<u16>> {
    ensure!(
        [
            "steamgriddb",
            "igdb_client_id",
            "igdb_token",
            "steam_key",
            "itch_key",
            "retro_key",
            "itad_key",
        ]
        .contains(&name)
            || [
                "epic_refresh_",
                "native_refresh_",
                "achievements_",
                "pc_sync_"
            ]
            .iter()
            .find_map(|kind| name.strip_prefix(kind))
            .is_some_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())),
        t!("windows.unknown_credential_slot")
    );
    Ok(format!("BOHCA Launcher/{name}")
        .encode_utf16()
        .chain(Some(0))
        .collect())
}

pub fn save(name: &str, value: &str) -> Result<()> {
    let mut target = target(name)?;
    let mut secret = value.trim().as_bytes().to_vec();
    ensure!(
        !secret.is_empty() && secret.len() <= CRED_MAX_CREDENTIAL_BLOB_SIZE as usize,
        t!("windows.enter_a_credential_between_1_and")
    );
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: secret.len() as u32,
        CredentialBlob: secret.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: the UTF-16 target is NUL-terminated; both buffers remain live and
    // correctly sized for the synchronous call. WinCred copies the buffers.
    let result = unsafe { CredWriteW(&credential, 0) };
    secret.fill(0);
    result.context(t!("windows.save_credential_to_windows_credential"))
}

struct OwnedCredential(*mut CREDENTIALW);
impl Drop for OwnedCredential {
    fn drop(&mut self) {
        // SAFETY: only a successful CredReadW allocation is wrapped; freed once.
        unsafe { CredFree(self.0.cast()) };
    }
}

pub fn read(name: &str) -> Result<Option<String>> {
    let target = target(name)?;
    let mut pointer = std::ptr::null_mut();
    // SAFETY: target is NUL-terminated and the output pointer is writable.
    match unsafe {
        CredReadW(
            PCWSTR(target.as_ptr()),
            CRED_TYPE_GENERIC,
            None,
            &mut pointer,
        )
    } {
        Ok(()) => {}
        Err(error) if error.code().0 as u32 == 0x80070490 => return Ok(None),
        Err(error) => return Err(error).context(t!("windows.read_windows_credential_manager")),
    }
    ensure!(
        !pointer.is_null(),
        t!("windows.credential_manager_returned_no")
    );
    let owned = OwnedCredential(pointer);
    // SAFETY: WinCred returned this allocation and the guard retains it.
    let credential = unsafe { &*owned.0 };
    ensure!(
        credential.CredentialBlobSize > 0
            && credential.CredentialBlobSize <= CRED_MAX_CREDENTIAL_BLOB_SIZE
            && !credential.CredentialBlob.is_null(),
        t!("windows.stored_credential_has_an_invalid_size")
    );
    // SAFETY: CredReadW owns the blob and supplies its byte length. The size
    // and non-null pointer were checked; the allocation outlives this slice.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            credential.CredentialBlob,
            credential.CredentialBlobSize as usize,
        )
    };
    Ok(Some(
        std::str::from_utf8(bytes)
            .context(t!("windows.stored_credential_encoding"))?
            .to_owned(),
    ))
}

pub fn remove(name: &str) -> Result<()> {
    let target = target(name)?;
    // SAFETY: target is NUL-terminated and remains live for the synchronous call.
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Ok(()) => Ok(()),
        Err(error) if error.code().0 as u32 == 0x80070490 => Ok(()),
        Err(error) => Err(error).context(t!("windows.remove_windows_credential_manager")),
    }
}
