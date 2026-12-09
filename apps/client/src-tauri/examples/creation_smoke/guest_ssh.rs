//! Owned local SSH acceptance. Never reads a personal key, agent or key store.
#[path = "../../src/ssh/agent/fixture.rs"]
#[allow(dead_code)]
mod fixture;
use crate::ssh;
use russh::keys::HashAlg;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::Duration,
};

pub const PASSPHRASE: &str = "owned-native-ssh-unlock-passphrase";
pub struct OwnedSsh {
    fixture: fixture::Fixture,
    root: PathBuf,
    before_rotation: Mutex<Option<Vec<u8>>>,
    blocked: AtomicUsize,
    probes: AtomicUsize,
    pub identity: ssh::identity::IdentityStore,
    pub hosts: ssh::HostManager,
    pub agents: ssh::AgentManager,
    pub sessions: ssh::SessionManager,
    pub public_key: String,
    pub fingerprint: String,
}
impl OwnedSsh {
    pub async fn start(root: PathBuf) -> Self {
        let identity = ssh::identity::IdentityStore::new(root.join("ssh-identity"));
        let store = identity.clone();
        let public = tauri::async_runtime::spawn_blocking(move || {
            store.create(zeroize::Zeroizing::new(PASSPHRASE.into()))
        })
        .await
        .unwrap()
        .unwrap();
        let public = serde_json::to_value(public).unwrap();
        let public_key = public["publicKey"].as_str().unwrap().to_string();
        let allowed = russh::keys::PublicKey::from_openssh(&public_key).unwrap();
        let fixture =
            fixture::Fixture::with_timeout(allowed, true, None, true, Duration::from_secs(90))
                .await;
        let fingerprint = fixture
            .host_key
            .lock()
            .unwrap()
            .public_key()
            .fingerprint(HashAlg::Sha256)
            .to_string();
        let hosts = ssh::HostManager::new(root.join("ssh-trust"));
        let agents = ssh::AgentManager::new(hosts.clone(), None).with_identity(identity.clone());
        let sessions = ssh::SessionManager::new(agents.clone());
        Self {
            fixture,
            root,
            before_rotation: Mutex::new(None),
            blocked: AtomicUsize::new(0),
            probes: AtomicUsize::new(0),
            identity,
            hosts,
            agents,
            sessions,
            public_key,
            fingerprint,
        }
    }
    pub fn parameters(&self) -> Value {
        json!({"host":"127.0.0.1","port":self.fixture.port,"fingerprint":self.fingerprint,"passphrase":PASSPHRASE})
    }
    pub fn snapshot(&self) -> Value {
        let events = self.fixture.events.lock().unwrap();
        json!({"auth":self.fixture.auth.load(Ordering::SeqCst),"channels":self.fixture.channels.load(Ordering::SeqCst),"connections":self.fixture.connections.load(Ordering::SeqCst),"blockedGuestProbes":self.blocked.load(Ordering::SeqCst),"ownedProbes":self.probes.load(Ordering::SeqCst),"pty":events.iter().filter(|e|matches!(e,fixture::Protocol::Pty(_, _))).count(),"shells":events.iter().filter(|e|matches!(e,fixture::Protocol::Shell)).count(),"resizes":events.iter().filter(|e|matches!(e,fixture::Protocol::Resize(_, _))).count(),"foregroundJob":self.fixture.shells.lock().unwrap().iter().any(|s|s.lock().unwrap().foreground_child().is_some()),"ctrlC":events.iter().any(|e|matches!(e,fixture::Protocol::Data(bytes) if bytes.contains(&3)))})
    }
    async fn idle(&self) -> bool {
        tokio::time::timeout(Duration::from_secs(3), async {
            while self.fixture.connections.load(Ordering::SeqCst) != 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .is_ok()
    }
    pub fn abort(&self) {
        self.sessions.forget_owner("main");
        self.agents.cancel("main");
        self.hosts.forget_owner("main");
        self.fixture.shutdown();
    }
    pub async fn finish(&self) -> bool {
        self.sessions.forget_owner("main");
        self.agents.cancel("main");
        self.hosts.forget_owner("main");
        let idle = self.idle().await;
        let snapshot = self.snapshot();
        let closed = {
            let shells = self.fixture.shells.lock().unwrap();
            shells.len() == 2 && shells.iter().all(|s| s.lock().unwrap().is_closed())
        };
        let trust = std::fs::read(self.root.join("ssh-trust/trust.json")).ok();
        let unchanged = trust.is_some() && *self.before_rotation.lock().unwrap() == trust;
        let encrypted = std::fs::read(self.root.join("ssh-identity/identity.openssh"))
            .ok()
            .and_then(|bytes| russh::keys::PrivateKey::from_openssh(bytes).ok())
            .is_some_and(|key| key.is_encrypted());
        let verified = idle
            && closed
            && unchanged
            && encrypted
            && snapshot["auth"] == 2
            && snapshot["channels"] == 2
            && snapshot["shells"] == 2
            && snapshot["pty"] == 2
            && snapshot["resizes"].as_u64().unwrap_or(0) >= 2
            && snapshot["ctrlC"] == true
            && snapshot["blockedGuestProbes"] == 2
            && snapshot["ownedProbes"].as_u64().unwrap_or(0) >= 4;
        if !verified {
            eprintln!("Owned SSH proof: {snapshot}; idle={idle}, closed={closed}, trust_unchanged={unchanged}, encrypted={encrypted}");
        }
        self.fixture.shutdown();
        verified
    }
}
// The generated guest IP is documentation-only. Deny its automatic probe before
// any socket opens, then delegate every owned endpoint probe to production code.
#[tauri::command(rename = "inspect_ssh_host")]
pub async fn owned_inspect_ssh_host(
    window: tauri::WebviewWindow,
    manager: tauri::State<'_, ssh::HostManager>,
    owned: tauri::State<'_, OwnedSsh>,
    host: String,
    port: u16,
) -> Result<ssh::HostInspection, String> {
    if host != "127.0.0.1" || port != owned.fixture.port {
        if host == "192.0.2.41" && port == 22 {
            owned.blocked.fetch_add(1, Ordering::SeqCst);
        }
        return Err("Owned fixture requires its generated localhost SSH endpoint.".into());
    }
    owned.probes.fetch_add(1, Ordering::SeqCst);
    ssh::inspect_ssh_host(window, manager, host, port).await
}
#[tauri::command]
pub async fn smoke_rotate_host(owned: tauri::State<'_, OwnedSsh>) -> Result<(), String> {
    if !owned.idle().await {
        return Err("Owned SSH connections still active".into());
    }
    let bytes = std::fs::read(owned.root.join("ssh-trust/trust.json"))
        .map_err(|_| "Owned trust unavailable")?;
    *owned.before_rotation.lock().unwrap() = Some(bytes);
    *owned.fixture.host_key.lock().unwrap() = fixture::key();
    Ok(())
}
