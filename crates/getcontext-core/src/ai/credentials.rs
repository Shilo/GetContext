//! API keys in the operating system's credential store, under this user's
//! account: Windows Credential Manager, the macOS Keychain, or the Secret
//! Service on Linux (GNOME Keyring, KWallet and others). The app stores,
//! checks for and deletes a key; reading one happens only to make a request,
//! and the value is never returned to the interface.

use super::{Credential, Secret};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialError {
    /// Not a plausible key: printable ASCII, no spaces, 8 to 512 characters.
    Invalid,
    /// The credential store refused, is locked, or is missing.
    Store,
}

/// The account name every key is stored under, beside its target.
const ACCOUNT: &str = "api-key";

/// Whether `key` looks like an API key. Nothing about the service is checked.
pub fn plausible(key: &str) -> bool {
    (8..=512).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_graphic())
}

pub fn save(credential: Credential, key: &str) -> Result<(), CredentialError> {
    if !plausible(key) {
        return Err(CredentialError::Invalid);
    }
    store::save(credential.target(), key.as_bytes())
}

pub fn load(credential: Credential) -> Result<Option<Secret>, CredentialError> {
    let Some(mut bytes) = store::load(credential.target())? else {
        return Ok(None);
    };
    let secret = std::str::from_utf8(&bytes)
        .ok()
        .filter(|key| plausible(key))
        .map(Secret::new);
    bytes.fill(0);
    secret.map(Some).ok_or(CredentialError::Store)
}

pub fn exists(credential: Credential) -> bool {
    matches!(load(credential), Ok(Some(_)))
}

pub fn delete(credential: Credential) -> Result<(), CredentialError> {
    store::delete(credential.target())
}

#[cfg(windows)]
mod store {
    use super::{ACCOUNT, CredentialError};
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    pub(super) fn save(target: &str, secret: &[u8]) -> Result<(), CredentialError> {
        let target = wide(target);
        let user = wide(ACCOUNT);
        let mut blob = secret.to_vec();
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

    pub(super) fn load(target: &str) -> Result<Option<Vec<u8>>, CredentialError> {
        let target = wide(target);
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
        let bytes = unsafe {
            let record = &*found;
            let bytes = if record.CredentialBlob.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(
                    record.CredentialBlob,
                    record.CredentialBlobSize as usize,
                )
                .to_vec()
            };
            CredFree(found.cast());
            bytes
        };
        Ok(Some(bytes))
    }

    pub(super) fn delete(target: &str) -> Result<(), CredentialError> {
        let target = wide(target);
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
            && unsafe { GetLastError() } != ERROR_NOT_FOUND
        {
            return Err(CredentialError::Store);
        }
        Ok(())
    }
}

/// Generic passwords in the login keychain, with the target as the service.
#[cfg(target_os = "macos")]
mod store {
    use super::{ACCOUNT, CredentialError};
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    /// `errSecItemNotFound` from Security.framework.
    const NOT_FOUND: i32 = -25300;

    pub(super) fn save(target: &str, secret: &[u8]) -> Result<(), CredentialError> {
        set_generic_password(target, ACCOUNT, secret).map_err(|_| CredentialError::Store)
    }

    pub(super) fn load(target: &str) -> Result<Option<Vec<u8>>, CredentialError> {
        match get_generic_password(target, ACCOUNT) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.code() == NOT_FOUND => Ok(None),
            Err(_) => Err(CredentialError::Store),
        }
    }

    pub(super) fn delete(target: &str) -> Result<(), CredentialError> {
        match delete_generic_password(target, ACCOUNT) {
            Err(error) if error.code() != NOT_FOUND => Err(CredentialError::Store),
            _ => Ok(()),
        }
    }
}

/// Items in the Secret Service's default collection, found by their service
/// and account attributes, as `secret-tool` and libsecret name them. Secrets
/// cross D-Bus encrypted with a Diffie-Hellman session key.
#[cfg(target_os = "linux")]
mod store {
    use super::{ACCOUNT, CredentialError};
    use dbus_secret_service::{EncryptionType, Item, SecretService};
    use std::collections::HashMap;

    fn attributes(target: &str) -> HashMap<&str, &str> {
        HashMap::from([("service", target), ("account", ACCOUNT)])
    }

    fn connect() -> Result<SecretService, CredentialError> {
        SecretService::connect(EncryptionType::Dh).map_err(|_| CredentialError::Store)
    }

    fn items<'a>(
        service: &'a SecretService,
        target: &str,
    ) -> Result<Vec<Item<'a>>, CredentialError> {
        let found = service
            .search_items(attributes(target))
            .map_err(|_| CredentialError::Store)?;
        Ok(found.unlocked.into_iter().chain(found.locked).collect())
    }

    pub(super) fn save(target: &str, secret: &[u8]) -> Result<(), CredentialError> {
        let service = connect()?;
        let collection = service
            .get_default_collection()
            .or_else(|_| service.get_any_collection())
            .map_err(|_| CredentialError::Store)?;
        // A locked keyring asks the user to unlock it through the desktop.
        collection
            .ensure_unlocked()
            .map_err(|_| CredentialError::Store)?;
        let label = format!("GetContext API key ({target})");
        collection
            .create_item(&label, attributes(target), secret, true, "text/plain")
            .map(|_| ())
            .map_err(|_| CredentialError::Store)
    }

    pub(super) fn load(target: &str) -> Result<Option<Vec<u8>>, CredentialError> {
        let service = connect()?;
        let Some(item) = items(&service, target)?.into_iter().next() else {
            return Ok(None);
        };
        item.ensure_unlocked().map_err(|_| CredentialError::Store)?;
        item.get_secret()
            .map(Some)
            .map_err(|_| CredentialError::Store)
    }

    pub(super) fn delete(target: &str) -> Result<(), CredentialError> {
        let service = connect()?;
        for item in items(&service, target)? {
            item.ensure_unlocked().map_err(|_| CredentialError::Store)?;
            item.delete().map_err(|_| CredentialError::Store)?;
        }
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod store {
    use super::CredentialError;

    pub(super) fn save(_: &str, _: &[u8]) -> Result<(), CredentialError> {
        Err(CredentialError::Store)
    }

    pub(super) fn load(_: &str) -> Result<Option<Vec<u8>>, CredentialError> {
        Err(CredentialError::Store)
    }

    pub(super) fn delete(_: &str) -> Result<(), CredentialError> {
        Err(CredentialError::Store)
    }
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

    /// Writes, replaces, reads and removes a throwaway key in the real store,
    /// which must be unlocked. CI runs it on every platform; elsewhere it runs
    /// only with `--ignored`, so a local run never touches the user's store.
    #[test]
    #[ignore = "writes to this user's credential store; CI runs it with --ignored"]
    fn round_trips_a_key_through_the_system_store() {
        const TARGET: &str = "intuitive-git-client/test-round-trip";
        store::delete(TARGET).unwrap();
        assert_eq!(store::load(TARGET).unwrap(), None);
        store::save(TARGET, b"sk-test-round-trip-0123").unwrap();
        // Saving again replaces the key instead of adding a second one.
        store::save(TARGET, b"sk-test-round-trip-4567").unwrap();
        assert_eq!(
            store::load(TARGET).unwrap().as_deref(),
            Some(&b"sk-test-round-trip-4567"[..])
        );
        store::delete(TARGET).unwrap();
        assert_eq!(store::load(TARGET).unwrap(), None);
        // Deleting a missing key is not an error.
        store::delete(TARGET).unwrap();
    }
}
