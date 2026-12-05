//! Exact-scope native token storage. Secrets are never returned over IPC.
use super::{DirectProxmox, Inventory, Provider, STALE};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

const UNAVAILABLE:&str="Secure token storage is unavailable or access was denied. Enter the token manually or unlock your device.";
const MISSING: &str =
    "No saved token for this Proxmox address, token ID and certificate. Enter the token manually.";

#[derive(Debug, PartialEq, Eq)]
// Only the iOS backend and isolated fake store construct platform errors.
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
pub(super) enum StoreError {
    Missing,
    Unavailable,
}
pub(super) trait Store: Send {
    fn read(&mut self, account: &str) -> Result<Zeroizing<Vec<u8>>, StoreError>;
    fn write(&mut self, account: &str, secret: &[u8]) -> Result<(), StoreError>;
    fn delete(&mut self, account: &str) -> Result<(), StoreError>;
}

#[derive(Clone)]
pub(super) struct Vault(Option<Arc<Mutex<Box<dyn Store>>>>);
impl Default for Vault {
    fn default() -> Self {
        Self::platform()
    }
}
impl Vault {
    pub fn platform() -> Self {
        #[cfg(all(target_os = "ios", not(test)))]
        {
            Self(Some(Arc::new(Mutex::new(Box::new(ios::IosStore)))))
        }
        #[cfg(not(all(target_os = "ios", not(test))))]
        {
            Self(None)
        }
    }
    pub fn supported(&self) -> bool {
        self.0.is_some()
    }
    fn access<T>(
        &self,
        action: impl FnOnce(&mut dyn Store) -> Result<T, String>,
    ) -> Result<T, String> {
        let store = self.0.as_ref().ok_or(UNAVAILABLE)?;
        let mut store = store
            .try_lock()
            .map_err(|_| "Secure token storage is busy. Try again.")?;
        action(store.as_mut())
    }
    fn read(&self, account: &str) -> Result<Zeroizing<Vec<u8>>, String> {
        self.access(|store| {
            store.read(account).map_err(|error| {
                match error {
                    StoreError::Missing => MISSING,
                    StoreError::Unavailable => UNAVAILABLE,
                }
                .into()
            })
        })
    }
    fn save(&self, account: &str, secret: &[u8]) -> Result<(), String> {
        self.access(|store| {
            store.write(account, secret).map_err(|_| UNAVAILABLE)?;
            let saved = store.read(account).map_err(|_| UNAVAILABLE)?;
            if saved.as_slice() != secret {
                return Err(UNAVAILABLE.into());
            }
            Ok(())
        })
    }
    fn forget(&self, account: &str) -> Result<(), String> {
        self.access(|store| {
            match store.delete(account) {
                Ok(()) | Err(StoreError::Missing) => {}
                Err(_) => return Err(UNAVAILABLE.into()),
            }
            match store.read(account) {
                Err(StoreError::Missing) => Ok(()),
                _ => Err(UNAVAILABLE.into()),
            }
        })
    }
}

fn scope(endpoint: &str, token_id: &str, ca: &str) -> Result<String, String> {
    // Validate exactly the same origin, identity and public certificate as a connection.
    let provider = Provider::new(endpoint, token_id, "scope-validation", ca)?;
    let mut digest = Sha256::new();
    digest.update(b"vmanyware-proxmox-api-token-v1\0");
    digest.update(provider.endpoint.as_str().as_bytes());
    digest.update([0]);
    digest.update(token_id.as_bytes());
    digest.update([0]);
    for word in ca.split_whitespace() {
        digest.update(word.as_bytes());
    }
    Ok(format!("{:x}", digest.finalize()))
}

impl DirectProxmox {
    async fn forget_token(
        &self,
        endpoint: &str,
        token_id: &str,
        ca: &str,
        confirmed: bool,
    ) -> Result<(), String> {
        if !confirmed {
            return Err("Confirm removing the saved token for these connection settings.".into());
        }
        let account = scope(endpoint, token_id, ca)?;
        let vault = self.vault.clone();
        tauri::async_runtime::spawn_blocking(move || vault.forget(&account))
            .await
            .map_err(|_| UNAVAILABLE)?
    }

    pub(super) async fn connect_credentials(
        &self,
        endpoint: &str,
        token_id: &str,
        secret: Zeroizing<String>,
        ca: &str,
        use_saved: bool,
        remember: bool,
    ) -> Result<Inventory, String> {
        if !use_saved && !remember {
            return self.connect(endpoint, token_id, &secret, ca).await;
        }
        let id = self.begin()?;
        if use_saved && (!secret.is_empty() || remember) {
            return Err("Choose either a saved token or a manually entered token.".into());
        }
        if !self.vault.supported() {
            return Err(UNAVAILABLE.into());
        }
        let account = scope(endpoint, token_id, ca)?;
        let vault = self.vault.clone();
        let saved = if use_saved {
            let key = account.clone();
            Some(
                tauri::async_runtime::spawn_blocking(move || vault.read(&key))
                    .await
                    .map_err(|_| UNAVAILABLE)??,
            )
        } else {
            None
        };
        let password = match &saved {
            Some(bytes) => std::str::from_utf8(bytes).map_err(|_| UNAVAILABLE)?,
            None => secret.as_str(),
        };
        let provider = Provider::new(endpoint, token_id, password, ca)?;
        let inventory = provider.inventory(id).await?;
        {
            let session = self.session.lock().map_err(|_| STALE)?;
            if session.generation != id {
                return Err(STALE.into());
            }
        }
        if remember {
            let vault = self.vault.clone();
            let secret = Zeroizing::new(secret.as_bytes().to_vec());
            tauri::async_runtime::spawn_blocking(move || vault.save(&account, &secret))
                .await
                .map_err(|_| UNAVAILABLE)??;
        }
        let mut session = self.session.lock().map_err(|_| STALE)?;
        if session.generation != id {
            return Err(STALE.into());
        }
        session.provider = Some(provider);
        Ok(inventory)
    }
}

#[tauri::command]
pub fn proxmox_token_store_support(state: tauri::State<'_, DirectProxmox>) -> bool {
    state.vault.supported()
}

#[tauri::command]
pub async fn forget_proxmox_token(
    state: tauri::State<'_, DirectProxmox>,
    endpoint: String,
    token_id: String,
    ca_pem: String,
    confirmed: bool,
) -> Result<(), String> {
    state
        .forget_token(&endpoint, &token_id, &ca_pem, confirmed)
        .await
}

#[cfg(target_os = "ios")]
mod ios;
#[cfg(test)]
mod tests;
