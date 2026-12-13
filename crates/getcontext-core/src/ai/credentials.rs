//! API keys in the Windows Credential Manager, under this user's account.
//! The app stores, checks for and deletes a key; reading one happens only
//! to make a request, and the value is never returned to the interface.

use super::{Credential, Secret};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialError {
    /// Not a plausible key: printable ASCII, no spaces, 8 to 512 characters.
    Invalid,
    /// The credential store refused.
    Store,
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// Whether `key` looks like an API key. Nothing about the service is checked.
pub fn plausible(key: &str) -> bool {
    (8..=512).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_graphic())
}

pub fn save(credential: Credential, key: &str) -> Result<(), CredentialError> {
    if !plausible(key) {
        return Err(CredentialError::Invalid);
    }
    let target = wide(credential.target());
    let user = wide("api-key");
    let mut blob = key.as_bytes().to_vec();
    let record = CREDENTIALW {
        Flags: 0,
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_ptr().cast_mut(),
        Comment: null_mut(),
        LastWritten: Default::default(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: null_mut(),
        TargetAlias: null_mut(),
        UserName: user.as_ptr().cast_mut(),
    };
    let written = unsafe { CredWriteW(&record, 0) };
    blob.fill(0);
    if written == 0 {
        Err(CredentialError::Store)
    } else {
        Ok(())
    }
}

pub fn load(credential: Credential) -> Result<Option<Secret>, CredentialError> {
    let target = wide(credential.target());
    let mut found: *mut CREDENTIALW = null_mut();
    if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) } == 0 {
        return if unsafe { GetLastError() } == ERROR_NOT_FOUND {
            Ok(None)
        } else {
            Err(CredentialError::Store)
        };
    }
    // SAFETY: CredReadW succeeded, so `found` points to a record the system
    // allocated, whose blob has `CredentialBlobSize` bytes until CredFree.
    let secret = unsafe {
        let record = &*found;
        let bytes = if record.CredentialBlob.is_null() {
            &[][..]
        } else {
            std::slice::from_raw_parts(record.CredentialBlob, record.CredentialBlobSize as usize)
        };
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|key| plausible(key))
            .map(Secret::new);
        CredFree(found.cast());
        text
    };
    secret.map(Some).ok_or(CredentialError::Store)
}

pub fn exists(credential: Credential) -> bool {
    matches!(load(credential), Ok(Some(_)))
}

pub fn delete(credential: Credential) -> Result<(), CredentialError> {
    let target = wide(credential.target());
    if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
        && unsafe { GetLastError() } != ERROR_NOT_FOUND
    {
        return Err(CredentialError::Store);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_implausible_keys_before_touching_the_store() {
        for key in [
            "",
            "short",
            "has space in it",
            "tab\tinside-key",
            &"x".repeat(513),
            "ключ-ключ-ключ",
        ] {
            assert!(!plausible(key), "{key}");
        }
        assert!(plausible("sk-test-0123456789"));
        assert_eq!(
            save(Credential::DeepSeek, "short"),
            Err(CredentialError::Invalid)
        );
    }
}
