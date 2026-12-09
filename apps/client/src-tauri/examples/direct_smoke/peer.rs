//! Generated Proxmox-shaped peer. Never accepts an external address or real VM.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
const SECRET: &str = "owned-native-direct-secret";
const PRIVATE: &str = "owned-provider-private-error";
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Inventory,
    Lifecycle,
    LostStart,
}
impl Mode {
    pub(super) fn parse(value: &str) -> Self {
        match value {
            "inventory" => Self::Inventory,
            "lifecycle" => Self::Lifecycle,
            "lost-start" => Self::LostStart,
            _ => panic!("Unknown owned fixture mode"),
        }
    }
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Inventory => "inventory",
            Self::Lifecycle => "lifecycle",
            Self::LostStart => "lost-start",
        }
    }
}
#[derive(Default)]
struct Life {
    running: bool,
    start_posts: usize,
    shutdown_posts: usize,
    start_task: Option<String>,
    shutdown_task: Option<String>,
    start_reads: usize,
    shutdown_reads: usize,
    dropped: usize,
}
pub(super) struct Peer {
    task: Option<tauri::async_runtime::JoinHandle<()>>,
    external: Option<std::path::PathBuf>,
    paths: Arc<Mutex<Vec<(String, String)>>>,
    rejected: Arc<AtomicUsize>,
    tls_rejected: Arc<AtomicUsize>,
    invalid: Arc<AtomicBool>,
    life: Arc<Mutex<Life>>,
    mode: Mode,
    pub(super) endpoint: String,
    pub(super) ca: String,
}
fn task(kind: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    format!("UPID:owned-node:00000001:00000002:{now:08X}:{kind}:201:reader@pve!mobile:")
}
impl Drop for Peer {
    fn drop(&mut self) {
        self.shutdown();
    }
}
impl Peer {
    pub(super) fn shutdown(&self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
    pub(super) fn snapshot(&self) -> serde_json::Value {
        if let Some(root) = &self.external {
            return std::fs::read(root.join("observation.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or(serde_json::Value::Null);
        }
        summary(
            &self.paths,
            &self.rejected,
            &self.tls_rejected,
            &self.invalid,
            &self.life,
            self.mode,
        )
    }
    pub(super) fn verify(&self) -> bool {
        self.snapshot()["verified"] == true
    }
    pub(super) fn external(root: &std::path::Path, mode: Mode) -> Self {
        let config: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("session.json")).expect("Owned session unavailable"),
        )
        .expect("Owned session invalid");
        assert_eq!(config["mode"], mode.name());
        let endpoint = config["endpoint"]
            .as_str()
            .expect("Owned endpoint missing")
            .to_string();
        let url = reqwest::Url::parse(&endpoint).expect("Owned endpoint invalid");
        assert!(
            url.scheme() == "https"
                && url.host_str() == Some("localhost")
                && url.port().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
        );
        Self {
            task: None,
            external: Some(root.to_path_buf()),
            paths: Arc::new(Mutex::new(Vec::new())),
            rejected: Arc::new(AtomicUsize::new(0)),
            tls_rejected: Arc::new(AtomicUsize::new(0)),
            invalid: Arc::new(AtomicBool::new(false)),
            life: Arc::new(Mutex::new(Life::default())),
            mode,
            endpoint,
            ca: config["ca"].as_str().expect("Owned CA missing").to_string(),
        }
    }
    pub(super) async fn start(mode: Mode) -> Self {
        Self::start_observed(mode, None).await
    }
    async fn start_observed(mode: Mode, observation: Option<std::path::PathBuf>) -> Self {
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
        let paths = Arc::new(Mutex::new(Vec::new()));
        let rejected = Arc::new(AtomicUsize::new(0));
        let tls_rejected = Arc::new(AtomicUsize::new(0));
        let invalid = Arc::new(AtomicBool::new(false));
        let life = Arc::new(Mutex::new(Life {
            running: mode == Mode::Inventory,
            ..Default::default()
        }));
        let (seen, auth, tls, bad, machine) = (
            paths.clone(),
            rejected.clone(),
            tls_rejected.clone(),
            invalid.clone(),
            life.clone(),
        );
        let task = tauri::async_runtime::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    break;
                };
                let result=tokio::time::timeout(std::time::Duration::from_secs(5),async {
                    let mut stream=match acceptor.accept(socket).await {Ok(stream)=>stream,Err(_)=>{tls.fetch_add(1,Ordering::SeqCst);return;}};
                    let mut bytes=Vec::new();let mut chunk=[0;1024];let header_end;
                    loop {
                        if let Some(end)=bytes.windows(4).position(|v|v==b"\r\n\r\n") {header_end=end+4;break;}
                        let Ok(n)=stream.read(&mut chunk).await else {bad.store(true,Ordering::SeqCst);return;};
                        if n==0 || bytes.len()+n>8192 {bad.store(true,Ordering::SeqCst);return;}bytes.extend_from_slice(&chunk[..n]);
                    }
                    let Ok(headers)=std::str::from_utf8(&bytes[..header_end]) else {bad.store(true,Ordering::SeqCst);return;};
                    let fields:Vec<_>=headers.lines().next().unwrap_or("").split(' ').collect();
                    if fields.len()!=3 || fields[2]!="HTTP/1.1" {bad.store(true,Ordering::SeqCst);return;}
                    let (method,path)=(fields[0].to_string(),fields[1].to_string());
                    let length=headers.lines().find_map(|line|line.split_once(':').filter(|(k,_)|k.eq_ignore_ascii_case("content-length")).and_then(|(_,v)|v.trim().parse::<usize>().ok())).unwrap_or(0);
                    let authorized=headers.lines().any(|line|line.split_once(':').is_some_and(|(k,v)|k.eq_ignore_ascii_case("authorization")&&v.trim()==format!("PVEAPIToken=reader@pve!mobile={SECRET}")));
                    if length>128 {bad.store(true,Ordering::SeqCst);return;}
                    while bytes.len()<header_end+length {let Ok(n)=stream.read(&mut chunk).await else {bad.store(true,Ordering::SeqCst);return;};if n==0{bad.store(true,Ordering::SeqCst);return;}bytes.extend_from_slice(&chunk[..n]);}
                    let body=&bytes[header_end..];
                    seen.lock().unwrap().push((method.clone(),path.clone()));
                    let mut drop_reply=false;
                    let response={
                        let mut life=machine.lock().unwrap();
                        if !authorized {auth.fetch_add(1,Ordering::SeqCst);Some(("401 Unauthorized",serde_json::json!({"error":PRIVATE})))} else {
                            let data=match (method.as_str(),path.as_str()) {
                                ("GET","/api2/json/version")=>Some(serde_json::json!({"version":"owned-direct-fixture"})),
                                ("GET","/api2/json/nodes")=>Some(serde_json::json!([{"node":"owned-node","status":"online"}])),
                                ("GET","/api2/json/cluster/resources?type=vm")=>Some(serde_json::json!([
                                    {"node":"owned-node","vmid":201,"type":"qemu","name":"Owned direct guest","status":if life.running{"running"}else{"stopped"},"template":0,"maxcpu":2,"maxmem":2147483648_u64},
                                    {"node":"owned-node","vmid":9000,"type":"qemu","name":"Owned template","status":"stopped","template":1}
                                ])),
                                ("GET","/api2/json/nodes/owned-node/qemu/201/config?current=1") if mode!=Mode::Inventory=>Some(serde_json::json!({"digest":"a".repeat(40),"template":0})),
                                ("GET","/api2/json/nodes/owned-node/qemu/201/status/current") if mode!=Mode::Inventory=>Some(serde_json::json!({"vmid":201,"status":if life.running{"running"}else{"stopped"}})),
                                ("POST","/api2/json/nodes/owned-node/qemu/201/status/start") if mode!=Mode::Inventory && body.is_empty() && life.start_posts==0 && !life.running=>{
                                    life.start_posts+=1;let upid=task("qmstart");life.start_task=Some(upid.clone());drop_reply=mode==Mode::LostStart;life.dropped+=usize::from(drop_reply);Some(serde_json::json!(upid))
                                },
                                ("POST","/api2/json/nodes/owned-node/qemu/201/status/shutdown") if mode!=Mode::Inventory && body==b"timeout=60&forceStop=0" && life.shutdown_posts==0 && life.running=>{
                                    life.shutdown_posts+=1;let upid=task("qmshutdown");life.shutdown_task=Some(upid.clone());Some(serde_json::json!(upid))
                                },
                                ("GET",path) if mode!=Mode::Inventory && path.starts_with("/api2/json/nodes/owned-node/tasks/") && path.ends_with("/status")=>{
                                    let encoded=&path["/api2/json/nodes/owned-node/tasks/".len()..path.len()-"/status".len()];
                                    let upid=encoded.replace("%3A",":").replace("%40","@").replace("%21","!");
                                    let (complete,known)=if life.start_task.as_deref()==Some(&upid){life.start_reads+=1;let complete=life.start_reads>=2;if complete{life.running=true;}(complete,true)}else if life.shutdown_task.as_deref()==Some(&upid){life.shutdown_reads+=1;let complete=life.shutdown_reads>=2;if complete{life.running=false;}(complete,true)}else{(false,false)};
                                    if known{Some(serde_json::json!({"node":"owned-node","upid":upid,"status":if complete{"stopped"}else{"running"},"exitstatus":if complete{Some("OK")}else{None}}))}else{None}
                                },
                                _=>None,
                            };
                            data.map(|data|("200 OK",serde_json::json!({"data":data})))
                        }
                    };
                    if let Some(path)=&observation {
                        let data=summary(&seen,&auth,&tls,&bad,&machine,mode);
                        let mut file=tempfile::NamedTempFile::new_in(path.parent().unwrap()).unwrap();
                        std::io::Write::write_all(&mut file,&serde_json::to_vec(&data).unwrap()).unwrap();
                        file.persist(path).unwrap();
                    }
                    if drop_reply {let _=stream.shutdown().await;return;}
                    let Some((status,body))=response else {bad.store(true,Ordering::SeqCst);return;};
                    let body=body.to_string();let response=format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len());if stream.write_all(response.as_bytes()).await.is_err(){bad.store(true,Ordering::SeqCst);}
                }).await;
                if result.is_err() {
                    bad.store(true, Ordering::SeqCst);
                }
            }
        });
        Self {
            task: Some(task),
            external: None,
            paths,
            rejected,
            tls_rejected,
            invalid,
            life,
            mode,
            endpoint,
            ca,
        }
    }
}

fn summary(
    paths: &Mutex<Vec<(String, String)>>,
    rejected: &AtomicUsize,
    tls_rejected: &AtomicUsize,
    invalid: &AtomicBool,
    life: &Mutex<Life>,
    mode: Mode,
) -> serde_json::Value {
    let paths = paths.lock().unwrap();
    let prefix = [
        "/api2/json/version",
        "/api2/json/version",
        "/api2/json/nodes",
        "/api2/json/cluster/resources?type=vm",
        "/api2/json/version",
        "/api2/json/nodes",
        "/api2/json/cluster/resources?type=vm",
        "/api2/json/version",
        "/api2/json/nodes",
        "/api2/json/cluster/resources?type=vm",
    ];
    let base = paths.len() >= 10
        && paths.iter().take(10).all(|(method, _)| method == "GET")
        && paths
            .iter()
            .take(10)
            .map(|(_, path)| path.as_str())
            .eq(prefix)
        && rejected.load(Ordering::SeqCst) == 1
        && tls_rejected.load(Ordering::SeqCst) >= 1
        && !invalid.load(Ordering::SeqCst);
    let life = life.lock().unwrap();
    let verified = base
        && if mode == Mode::Inventory {
            paths.len() == 10 && life.start_posts == 0 && life.shutdown_posts == 0
        } else {
            life.start_posts == 1
                && life.shutdown_posts == 1
                && life.start_reads == 2
                && life.shutdown_reads == 2
                && !life.running
                && life.dropped == usize::from(mode == Mode::LostStart)
        };
    serde_json::json!({"prefixVerified":base,"verified":verified,"startPosts":life.start_posts,"shutdownPosts":life.shutdown_posts,"startTask":life.start_task,"shutdownTask":life.shutdown_task,"startReads":life.start_reads,"shutdownReads":life.shutdown_reads,"running":life.running,"invalid":invalid.load(Ordering::SeqCst),"dropped":life.dropped})
}
pub(super) fn owned_root(value: &str) -> std::path::PathBuf {
    use std::os::unix::fs::MetadataExt;
    let root = std::path::PathBuf::from(value);
    let metadata = std::fs::symlink_metadata(&root).expect("Owned root missing");
    assert!(
        metadata.is_dir()
            && metadata.uid() == unsafe { libc::geteuid() }
            && metadata.mode() & 0o077 == 0
    );
    let root = root.canonicalize().unwrap();
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("vmanyware-direct-restart-"));
    assert_eq!(
        std::fs::read_to_string(root.join("owner")).unwrap(),
        "vmanyware-owned-direct-restart-v1"
    );
    root
}
pub(super) fn serve() {
    use std::io::{BufRead, Write};
    let mode = Mode::parse(&std::env::args().nth(2).expect("Owned peer mode missing"));
    assert!(mode != Mode::Inventory);
    let root = owned_root(&std::env::args().nth(3).expect("Owned peer root missing"));
    let peer = tauri::async_runtime::block_on(Peer::start_observed(
        mode,
        Some(root.join("observation.json")),
    ));
    println!(
        "{}",
        serde_json::json!({"ready":true,"endpoint":peer.endpoint,"ca":peer.ca,"mode":mode.name(),"pid":std::process::id()})
    );
    std::io::stdout().flush().unwrap();
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("Owned peer control closed");
        match line.as_str() {
            "snapshot" => println!("{}", serde_json::json!({"snapshot":peer.snapshot()})),
            "stop" => {
                println!(
                    "{}",
                    serde_json::json!({"stopped":true,"verified":peer.verify()})
                );
                std::io::stdout().flush().unwrap();
                break;
            }
            _ => panic!("Unknown owned peer control"),
        }
        std::io::stdout().flush().unwrap();
    }
    peer.shutdown();
}
