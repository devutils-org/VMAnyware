use super::*;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const SECRET: &str = "fixture-secret";

pub(super) struct Fixture {
    pub(super) endpoint: String,
    pub(super) ca: String,
    pub(super) calls: Arc<AtomicUsize>,
    pub(super) paths: Arc<Mutex<Vec<String>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(super) async fn fixture(status: &'static str, override_body: Option<String>) -> Fixture {
    fixture_with_delay(status, override_body, Duration::ZERO).await
}

pub(super) async fn fixture_with_delay(
    status: &'static str,
    override_body: Option<String>,
    delay: Duration,
) -> Fixture {
    fixture_impl(status, override_body, delay, None).await
}

pub(super) async fn fixture_with_routes(
    status: &'static str,
    routes: std::collections::HashMap<String, String>,
    delay: Duration,
) -> Fixture {
    fixture_impl(status, None, delay, Some(routes)).await
}

async fn fixture_impl(
    status: &'static str,
    override_body: Option<String>,
    delay: Duration,
    routes: Option<std::collections::HashMap<String, String>>,
) -> Fixture {
    let key = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let ca = key.cert.pem();
    let config = tokio_rustls::rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(
            vec![key.cert.der().clone()],
            tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer::from(
                key.signing_key.serialize_der(),
            )
            .into(),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!(
        "https://localhost:{}",
        listener.local_addr().unwrap().port()
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let paths = Arc::new(Mutex::new(Vec::new()));
    let seen_paths = paths.clone();
    let task = tokio::spawn(async move {
        loop {
            let (socket, _) = listener.accept().await.unwrap();
            let Ok(mut stream) = acceptor.accept(socket).await else {
                continue;
            };
            let mut request = Vec::new();
            while !request.windows(4).any(|s| s == b"\r\n\r\n") {
                let mut chunk = [0; 1024];
                let n = stream.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..n]);
                assert!(request.len() < 8192);
            }
            let request = String::from_utf8(request).unwrap();
            assert!(request.starts_with("GET /api2/json/"));
            assert!(request
                .to_ascii_lowercase()
                .contains("authorization: pveapitoken=reader@pve!mobile=fixture-secret\r\n"));
            seen.fetch_add(1, Ordering::SeqCst);
            let path = request.split_whitespace().nth(1).unwrap();
            seen_paths.lock().unwrap().push(path.to_string());
            let body = routes.as_ref().and_then(|routes| routes.get(path)).cloned().or_else(|| override_body.clone()).unwrap_or_else(|| {
                if path.starts_with("/api2/json/version") { r#"{"data":{"version":"9.2.2"}}"#.into() }
                else if path.starts_with("/api2/json/nodes") { r#"{"data":[{"node":"pve","status":"online","cpu":0.125,"maxcpu":8,"mem":4294967296,"maxmem":17179869184,"disk":10737418240,"maxdisk":107374182400,"uptime":3600}]}"#.into() }
                else {
                    assert_eq!(path, "/api2/json/cluster/resources?type=vm");
                    r#"{"data":[{"vmid":201,"node":"pve","name":"debian","status":"running","type":"qemu","template":0,"maxcpu":2,"maxmem":2147483648},{"vmid":101,"node":"pve","status":"stopped","type":"lxc","template":true}]}"#.into()
                }
            });
            let headers = if status.starts_with("302") {
                "Location: https://example.invalid/\r\n"
            } else {
                ""
            };
            let response = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}", body.len());
            tokio::time::sleep(delay).await;
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    Fixture {
        endpoint,
        ca,
        calls,
        paths,
        task,
    }
}

#[tokio::test]
async fn direct_inventory_uses_only_proxmox_gets_and_keeps_secret_native() {
    let fixture = fixture("200 OK", None).await;
    let state = DirectProxmox::default();
    let inventory = state
        .connect(&fixture.endpoint, "reader@pve!mobile", SECRET, &fixture.ca)
        .await
        .unwrap();
    assert_eq!(inventory.version, "9.2.2");
    assert_eq!(inventory.nodes[0].node, "pve");
    assert_eq!(inventory.nodes[0].cpu, Some(0.125));
    assert_eq!(inventory.nodes[0].maxcpu, Some(8));
    assert_eq!(inventory.nodes[0].maxmem, Some(17179869184));
    assert_eq!(inventory.nodes[0].uptime, Some(3600));
    assert_eq!(inventory.machines.len(), 2);
    assert_eq!(inventory.machines[0].vmid, 101);
    assert!(inventory.machines[0].template);
    let serialized = serde_json::to_string(&inventory).unwrap();
    assert!(!serialized.contains(SECRET));
    assert!(!serialized.contains("reader@pve"));
    assert!(serialized.contains("\"type\":\"lxc\""));
    state.refresh(inventory.connection_id).await.unwrap();
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 6);
    state.begin().unwrap();
    assert_eq!(
        state.refresh(inventory.connection_id).await.err().unwrap(),
        STALE
    );
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 6);
}

#[tokio::test]
async fn direct_inventory_rejects_untrusted_ca_and_wrong_hostname() {
    let fixture = fixture("200 OK", None).await;
    for (endpoint, ca) in [
        (fixture.endpoint.clone(), ""),
        (
            fixture.endpoint.replace("localhost", "127.0.0.1"),
            fixture.ca.as_str(),
        ),
    ] {
        let provider = Provider::new(&endpoint, "reader@pve!mobile", SECRET, ca).unwrap();
        assert!(provider
            .inventory(1)
            .await
            .err()
            .unwrap()
            .contains("Cannot securely reach"));
    }
    assert_eq!(fixture.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn direct_inventory_auth_errors_and_redirects_do_not_leak_or_follow() {
    for (status, expected) in [
        ("401 Unauthorized", "rejected the token"),
        ("403 Forbidden", "lacks permission"),
        ("302 Found", "redirected"),
        ("500 Error", "could not complete"),
    ] {
        let fixture = fixture(status, Some(format!("private provider body {SECRET}"))).await;
        let state = DirectProxmox::default();
        let error = state
            .connect(&fixture.endpoint, "reader@pve!mobile", SECRET, &fixture.ca)
            .await
            .err()
            .unwrap();
        assert!(error.contains(expected));
        assert!(!error.contains(SECRET));
        assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);
        assert!(state.provider(1).is_err());
    }
}

#[tokio::test]
async fn direct_inventory_rejects_malformed_and_oversized_responses() {
    for body in [
        "not JSON".into(),
        r#"{"data":null}"#.into(),
        "x".repeat(LIMIT + 1),
    ] {
        let fixture = fixture("200 OK", Some(body)).await;
        let state = DirectProxmox::default();
        assert!(state
            .connect(&fixture.endpoint, "reader@pve!mobile", SECRET, &fixture.ca)
            .await
            .is_err());
        assert!(state.provider(1).is_err());
    }
}

#[test]
fn direct_configuration_rejects_unsafe_addresses_tokens_and_ca() {
    for endpoint in [
        "http://pve:8006",
        "https://user:pass@pve:8006",
        "https://pve/path",
        "https://pve/?token=secret",
        "https://pve/#fragment",
    ] {
        assert!(Provider::new(endpoint, "reader@pve!mobile", SECRET, "").is_err());
    }
    for id in [
        "reader",
        "@pve!mobile",
        "reader@!mobile",
        "reader@@pve!mobile",
        "reader@pve!a!b",
        "reader@pve!",
        "reader@pve!a\r\n",
    ] {
        assert!(Provider::new("https://pve:8006", id, SECRET, "").is_err());
    }
    for secret in ["", " secret", "secret\n", "secret\t"] {
        assert!(Provider::new("https://pve:8006", "reader@pve!mobile", secret, "").is_err());
    }
    assert!(Provider::new(
        "https://pve:8006",
        "reader@pve!mobile",
        SECRET,
        "-----BEGIN PRIVATE KEY-----"
    )
    .is_err());
}

#[tokio::test]
async fn failed_reconnect_invalidates_previous_connection() {
    let fixture = fixture("200 OK", None).await;
    let state = DirectProxmox::default();
    let inventory = state
        .connect(&fixture.endpoint, "reader@pve!mobile", SECRET, &fixture.ca)
        .await
        .unwrap();
    assert!(state
        .connect("http://invalid", "bad", "bad", "")
        .await
        .is_err());
    assert_eq!(
        state.refresh(inventory.connection_id).await.err().unwrap(),
        STALE
    );
}

#[tokio::test]
async fn superseded_connect_does_not_restore_old_credentials() {
    let fixture = fixture_with_delay("200 OK", None, Duration::from_millis(30)).await;
    let state = Arc::new(DirectProxmox::default());
    let old = state.clone();
    let endpoint = fixture.endpoint.clone();
    let ca = fixture.ca.clone();
    let request = tokio::spawn(async move {
        old.connect(&endpoint, "reader@pve!mobile", SECRET, &ca)
            .await
    });
    tokio::time::timeout(Duration::from_secs(2), async {
        while fixture.calls.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    state.begin().unwrap();
    assert_eq!(request.await.unwrap().err().unwrap(), STALE);
    assert!(state.provider(2).is_err());
}

#[test]
fn node_capacity_is_optional_and_implausible_figures_are_dropped() {
    let mut bare: Node = serde_json::from_str(r#"{"node":"pve","status":"online"}"#).unwrap();
    bare.sanitize();
    assert!(bare.cpu.is_none() && bare.maxmem.is_none() && bare.uptime.is_none());
    let mut odd: Node = serde_json::from_str(
        r#"{"node":"pve","status":"online","cpu":3.5,"mem":9,"maxmem":4,"disk":1,"maxdisk":2}"#,
    )
    .unwrap();
    odd.sanitize();
    assert!(odd.cpu.is_none() && odd.mem.is_none() && odd.maxmem.is_none());
    assert_eq!((odd.disk, odd.maxdisk), (Some(1), Some(2)));
}
