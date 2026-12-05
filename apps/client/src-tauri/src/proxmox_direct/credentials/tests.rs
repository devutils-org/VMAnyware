use super::super::tests::fixture;
use super::*;
use std::{collections::HashMap, sync::atomic::Ordering};

#[derive(Default)]
struct Memory {
    items: HashMap<String, Vec<u8>>,
    locked: bool,
    fail_write: bool,
    fail_delete: bool,
    writes: usize,
    deletes: usize,
}
struct Fake(Arc<Mutex<Memory>>);
impl Store for Fake {
    fn read(&mut self, account: &str) -> Result<Zeroizing<Vec<u8>>, StoreError> {
        let memory = self.0.lock().unwrap();
        if memory.locked {
            return Err(StoreError::Unavailable);
        }
        memory
            .items
            .get(account)
            .cloned()
            .map(Zeroizing::new)
            .ok_or(StoreError::Missing)
    }
    fn write(&mut self, account: &str, secret: &[u8]) -> Result<(), StoreError> {
        let mut memory = self.0.lock().unwrap();
        if memory.locked || memory.fail_write {
            return Err(StoreError::Unavailable);
        }
        memory.writes += 1;
        memory.items.insert(account.into(), secret.to_vec());
        Ok(())
    }
    fn delete(&mut self, account: &str) -> Result<(), StoreError> {
        let mut memory = self.0.lock().unwrap();
        if memory.locked || memory.fail_delete {
            return Err(StoreError::Unavailable);
        }
        memory.deletes += 1;
        if memory.items.remove(account).is_some() {
            Ok(())
        } else {
            Err(StoreError::Missing)
        }
    }
}
fn client(memory: Arc<Mutex<Memory>>) -> DirectProxmox {
    DirectProxmox {
        vault: Vault(Some(Arc::new(Mutex::new(Box::new(Fake(memory)))))),
        ..DirectProxmox::default()
    }
}

#[test]
fn credential_scope_binds_origin_principal_and_trust_without_secret() {
    let a = scope("https://PVE.example:443", "reader@pve!mobile", "").unwrap();
    assert_eq!(
        a,
        scope("https://pve.example/", "reader@pve!mobile", "").unwrap()
    );
    assert_ne!(
        a,
        scope("https://other.example", "reader@pve!mobile", "").unwrap()
    );
    assert_ne!(
        a,
        scope("https://pve.example", "reader@pve!other", "").unwrap()
    );
    let ca = rcgen::generate_simple_self_signed(vec!["localhost".into()])
        .unwrap()
        .cert
        .pem();
    assert_ne!(
        a,
        scope("https://pve.example", "reader@pve!mobile", &ca).unwrap()
    );
    assert_eq!(
        scope("https://pve.example", "reader@pve!mobile", &ca).unwrap(),
        scope(
            "https://pve.example",
            "reader@pve!mobile",
            &ca.replace('\n', "\r\n")
        )
        .unwrap()
    );
    assert!(scope("http://pve.example", "reader@pve!mobile", "").is_err());
    assert!(scope(
        "https://pve.example",
        "reader@pve!mobile",
        "-----BEGIN PRIVATE KEY-----"
    )
    .is_err());
}

#[tokio::test]
async fn saving_requires_verified_connection_and_saved_reconnect_never_exports_secret() {
    let f = fixture("200 OK", None).await;
    let memory = Arc::new(Mutex::new(Memory::default()));
    let state = client(memory.clone());
    let inventory = state
        .connect_credentials(
            &f.endpoint,
            "reader@pve!mobile",
            Zeroizing::new("fixture-secret".into()),
            &f.ca,
            false,
            true,
        )
        .await
        .unwrap();
    assert!(!serde_json::to_string(&inventory)
        .unwrap()
        .contains("fixture-secret"));
    assert_eq!(memory.lock().unwrap().writes, 1);
    let restarted = client(memory.clone());
    let inventory = restarted
        .connect_credentials(
            &f.endpoint,
            "reader@pve!mobile",
            Zeroizing::new(String::new()),
            &f.ca,
            true,
            false,
        )
        .await
        .unwrap();
    assert!(!serde_json::to_string(&inventory)
        .unwrap()
        .contains("fixture-secret"));
    assert_eq!(memory.lock().unwrap().writes, 1);
    assert_eq!(f.calls.load(Ordering::SeqCst), 6);
}

#[tokio::test]
async fn rejected_connection_and_manual_mode_do_not_save() {
    let denied = fixture(
        "401 Unauthorized",
        Some("private response fixture-secret".into()),
    )
    .await;
    let memory = Arc::new(Mutex::new(Memory::default()));
    let state = client(memory.clone());
    let error = state
        .connect_credentials(
            &denied.endpoint,
            "reader@pve!mobile",
            Zeroizing::new("fixture-secret".into()),
            &denied.ca,
            false,
            true,
        )
        .await
        .err()
        .unwrap();
    assert!(!error.contains("fixture-secret"));
    assert_eq!(memory.lock().unwrap().writes, 0);
    let f = fixture("200 OK", None).await;
    state
        .connect_credentials(
            &f.endpoint,
            "reader@pve!mobile",
            Zeroizing::new("fixture-secret".into()),
            &f.ca,
            false,
            false,
        )
        .await
        .unwrap();
    assert_eq!(memory.lock().unwrap().writes, 0);
}

#[tokio::test]
async fn changed_scope_and_locked_store_never_fall_back_or_contact_provider() {
    let f = fixture("200 OK", None).await;
    let memory = Arc::new(Mutex::new(Memory::default()));
    let state = client(memory.clone());
    let key = scope(&f.endpoint, "reader@pve!mobile", &f.ca).unwrap();
    memory
        .lock()
        .unwrap()
        .items
        .insert(key, b"fixture-secret".to_vec());
    for (id, ca) in [
        ("reader@pve!other", f.ca.as_str()),
        ("reader@pve!mobile", ""),
    ] {
        assert!(state
            .connect_credentials(
                &f.endpoint,
                id,
                Zeroizing::new(String::new()),
                ca,
                true,
                false
            )
            .await
            .is_err());
    }
    memory.lock().unwrap().locked = true;
    let error = state
        .connect_credentials(
            &f.endpoint,
            "reader@pve!mobile",
            Zeroizing::new(String::new()),
            &f.ca,
            true,
            false,
        )
        .await
        .err()
        .unwrap();
    assert_eq!(error, UNAVAILABLE);
    assert_ne!(error, MISSING);
    assert_eq!(f.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn storage_failure_does_not_silently_report_saved_connection() {
    let f = fixture("200 OK", None).await;
    let memory = Arc::new(Mutex::new(Memory {
        fail_write: true,
        ..Memory::default()
    }));
    let state = client(memory.clone());
    assert_eq!(
        state
            .connect_credentials(
                &f.endpoint,
                "reader@pve!mobile",
                Zeroizing::new("fixture-secret".into()),
                &f.ca,
                false,
                true
            )
            .await
            .err()
            .unwrap(),
        UNAVAILABLE
    );
    assert!(state.provider(1).is_err());
    assert!(memory.lock().unwrap().items.is_empty());
}

#[tokio::test]
async fn forgetting_requires_consent_and_only_removes_exact_scope() {
    let endpoint = "https://pve.example:8006";
    let memory = Arc::new(Mutex::new(Memory::default()));
    let state = client(memory.clone());
    let key = scope(endpoint, "reader@pve!mobile", "").unwrap();
    let other = scope(endpoint, "reader@pve!other", "").unwrap();
    {
        let mut data = memory.lock().unwrap();
        data.items.insert(key.clone(), b"fixture-secret".to_vec());
        data.items.insert(other.clone(), b"other-fixture".to_vec());
    }
    assert!(state
        .forget_token(endpoint, "reader@pve!mobile", "", false)
        .await
        .is_err());
    assert_eq!(memory.lock().unwrap().deletes, 0);
    state
        .forget_token(endpoint, "reader@pve!mobile", "", true)
        .await
        .unwrap();
    {
        let data = memory.lock().unwrap();
        assert!(!data.items.contains_key(&key));
        assert!(data.items.contains_key(&other));
    }
    state
        .forget_token(endpoint, "reader@pve!mobile", "", true)
        .await
        .unwrap();
    memory.lock().unwrap().fail_delete = true;
    assert!(state
        .forget_token(endpoint, "reader@pve!other", "", true)
        .await
        .is_err());
    assert!(memory.lock().unwrap().items.contains_key(&other));
}
