//! iOS device-only unlock secret; the app-owned SSH private key stays encrypted.
use super::{password_bounds, public, IdentityStore, PrivateKey, PublicIdentity, Zeroizing};
use crate::device_secret::{Store, StoreError};
use sha2::{Digest, Sha256};
use std::os::unix::ffi::OsStrExt;
#[cfg(target_os = "ios")]
const SERVICE: &str = "dev.vmanyware.client.ssh-unlock.v1";
const UNAVAILABLE: &str =
    "iOS Keychain is unavailable or access was denied. Unlock the device or use the passphrase.";
const MISSING: &str = "No saved unlock secret for this application SSH identity.";
impl IdentityStore {
    fn ios_scope(&self, encrypted: &PrivateKey) -> Result<String, String> {
        let path = self
            .directory
            .canonicalize()
            .map_err(|_| super::UNAVAILABLE)?;
        let mut digest = Sha256::new();
        digest.update(b"vmanyware-ios-ssh-unlock-v1\0");
        digest.update(path.as_os_str().as_bytes());
        digest.update([0]);
        digest.update(public(encrypted)?.fingerprint.as_bytes());
        Ok(format!("{:x}", digest.finalize()))
    }
    pub(in crate::ssh) fn remember_ios_with(
        &self,
        password: Zeroizing<String>,
        store: &mut dyn Store,
    ) -> Result<PublicIdentity, String> {
        let _guard = self.busy.try_lock().map_err(|_| "SSH identity is busy")?;
        password_bounds(&password)?;
        let encrypted = self.read_encrypted()?;
        let key = encrypted
            .decrypt(password.as_bytes())
            .map_err(|_| super::UNLOCK)?;
        let scope = self.ios_scope(&encrypted)?;
        store
            .write(&scope, password.as_bytes())
            .map_err(|_| UNAVAILABLE)?;
        let saved = store.read(&scope).map_err(|_| UNAVAILABLE)?;
        if saved.as_slice() != password.as_bytes() {
            return Err("iOS Keychain did not confirm this saved unlock secret.".into());
        }
        public(&key)
    }
    fn forget_ios_with(&self, confirmed: bool, store: &mut dyn Store) -> Result<(), String> {
        if !confirmed {
            return Err("Confirm forgetting this identity's saved unlock secret.".into());
        }
        let _guard = self.busy.try_lock().map_err(|_| "SSH identity is busy")?;
        let scope = self.ios_scope(&self.read_encrypted()?)?;
        match store.delete(&scope) {
            Ok(()) | Err(StoreError::Missing) => {}
            Err(_) => return Err(UNAVAILABLE.into()),
        }
        match store.read(&scope) {
            Err(StoreError::Missing) => Ok(()),
            _ => Err("iOS Keychain did not confirm forgetting this saved unlock secret.".into()),
        }
    }
    pub(in crate::ssh) fn signing_ios_with(
        &self,
        store: &mut dyn Store,
    ) -> Result<PrivateKey, String> {
        let _guard = self.busy.try_lock().map_err(|_| "SSH identity is busy")?;
        let encrypted = self.read_encrypted()?;
        let scope = self.ios_scope(&encrypted)?;
        let secret = store.read(&scope).map_err(|error| match error {
            StoreError::Missing => MISSING,
            StoreError::Unavailable => UNAVAILABLE,
        })?;
        if secret.len() > 1024 {
            return Err(UNAVAILABLE.into());
        }
        let password = std::str::from_utf8(&secret).map_err(|_| super::UNLOCK)?;
        password_bounds(password)?;
        encrypted
            .decrypt(password)
            .map_err(|_| "Saved unlock secret does not match this application SSH identity.".into())
    }
    #[cfg(target_os = "ios")]
    pub fn remember(&self, password: Zeroizing<String>) -> Result<PublicIdentity, String> {
        self.remember_ios_with(password, &mut crate::device_secret::IosStore::new(SERVICE))
    }
    #[cfg(target_os = "ios")]
    pub fn forget(&self, confirmed: bool) -> Result<(), String> {
        self.forget_ios_with(confirmed, &mut crate::device_secret::IosStore::new(SERVICE))
    }
    #[cfg(target_os = "ios")]
    pub fn unlock_system(&self) -> Result<PublicIdentity, String> {
        public(&self.signing_system()?)
    }
    #[cfg(target_os = "ios")]
    pub(in crate::ssh) fn signing_system(&self) -> Result<PrivateKey, String> {
        self.signing_ios_with(&mut crate::device_secret::IosStore::new(SERVICE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeStore {
        entries: HashMap<String, Vec<u8>>,
        calls: usize,
        unavailable: bool,
        retain_deleted: bool,
        corrupt_write: bool,
    }
    impl Store for FakeStore {
        fn read(&mut self, account: &str) -> Result<Zeroizing<Vec<u8>>, StoreError> {
            self.calls += 1;
            if self.unavailable {
                return Err(StoreError::Unavailable);
            }
            self.entries
                .get(account)
                .cloned()
                .map(Zeroizing::new)
                .ok_or(StoreError::Missing)
        }
        fn write(&mut self, account: &str, secret: &[u8]) -> Result<(), StoreError> {
            self.calls += 1;
            if self.unavailable {
                return Err(StoreError::Unavailable);
            }
            self.entries.insert(
                account.into(),
                if self.corrupt_write {
                    vec![0]
                } else {
                    secret.to_vec()
                },
            );
            Ok(())
        }
        fn delete(&mut self, account: &str) -> Result<(), StoreError> {
            self.calls += 1;
            if self.unavailable {
                return Err(StoreError::Unavailable);
            }
            if !self.retain_deleted {
                self.entries.remove(account);
            }
            Ok(())
        }
    }
    fn password() -> Zeroizing<String> {
        Zeroizing::new("generated fixture passphrase 42".into())
    }
    #[test]
    fn ios_unlock_reopens_scoped_identity_and_forgets_only_its_secret() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("identity");
        let identity = IdentityStore::new(path.clone());
        let public = identity.create(password()).unwrap();
        let ciphertext = std::fs::read(path.join("identity.openssh")).unwrap();
        let mut vault = FakeStore::default();
        assert_eq!(
            identity
                .remember_ios_with(password(), &mut vault)
                .unwrap()
                .fingerprint,
            public.fingerprint
        );
        let reopened = IdentityStore::new(path.clone());
        assert_eq!(
            super::public(&reopened.signing_ios_with(&mut vault).unwrap())
                .unwrap()
                .fingerprint,
            public.fingerprint
        );
        let other = IdentityStore::new(root.path().join("other"));
        other.create(password()).unwrap();
        assert_eq!(other.signing_ios_with(&mut vault).unwrap_err(), MISSING);
        let calls = vault.calls;
        assert!(identity.forget_ios_with(false, &mut vault).is_err());
        assert_eq!(vault.calls, calls);
        identity.forget_ios_with(true, &mut vault).unwrap();
        identity.forget_ios_with(true, &mut vault).unwrap();
        assert_eq!(identity.signing_ios_with(&mut vault).unwrap_err(), MISSING);
        assert_eq!(
            identity.unlock(password()).unwrap().fingerprint,
            public.fingerprint
        );
        assert_eq!(
            std::fs::read(path.join("identity.openssh")).unwrap(),
            ciphertext
        );
    }
    #[test]
    fn ios_unlock_rejects_bad_password_busy_store_and_false_persistence() {
        let root = tempfile::tempdir().unwrap();
        let identity = IdentityStore::new(root.path().join("identity"));
        identity.create(password()).unwrap();
        let mut vault = FakeStore::default();
        assert!(identity
            .remember_ios_with(
                Zeroizing::new("wrong fixture passphrase 42".into()),
                &mut vault
            )
            .is_err());
        assert_eq!(vault.calls, 0);
        let guard = identity.busy.lock().unwrap();
        assert!(identity.signing_ios_with(&mut vault).is_err());
        assert_eq!(vault.calls, 0);
        drop(guard);
        vault.corrupt_write = true;
        assert!(identity.remember_ios_with(password(), &mut vault).is_err());
        vault.corrupt_write = false;
        identity.remember_ios_with(password(), &mut vault).unwrap();
        vault.retain_deleted = true;
        assert!(identity.forget_ios_with(true, &mut vault).is_err());
        vault.unavailable = true;
        assert_eq!(
            identity.signing_ios_with(&mut vault).unwrap_err(),
            UNAVAILABLE
        );
        assert!(identity.remember_ios_with(password(), &mut vault).is_err());
        assert!(identity.forget_ios_with(true, &mut vault).is_err());
    }
    #[test]
    fn ios_unlock_rejects_corrupt_saved_secrets_and_changed_identity() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("identity");
        let identity = IdentityStore::new(path.clone());
        identity.create(password()).unwrap();
        let scope = identity
            .ios_scope(&identity.read_encrypted().unwrap())
            .unwrap();
        let mut vault = FakeStore::default();
        for bytes in [
            vec![255; 20],
            vec![b'x'; 1025],
            b"wrong fixture passphrase 42".to_vec(),
        ] {
            vault.entries.insert(scope.clone(), bytes);
            assert!(identity.signing_ios_with(&mut vault).is_err());
        }
        identity.remember_ios_with(password(), &mut vault).unwrap();
        std::fs::remove_file(path.join("identity.openssh")).unwrap();
        identity.create(password()).unwrap();
        assert_ne!(
            identity
                .ios_scope(&identity.read_encrypted().unwrap())
                .unwrap(),
            scope
        );
        assert_eq!(identity.signing_ios_with(&mut vault).unwrap_err(), MISSING);
    }
}
