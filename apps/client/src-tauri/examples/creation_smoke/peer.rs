//! Generated, bounded localhost provider for current native creation acceptance.
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

#[path = "deletion.rs"]
mod deletion;
#[path = "readiness.rs"]
mod readiness;

pub const SECRET: &str = "owned-native-creation-secret";
const PREFIX: &str = "/api2/json/nodes/owned-node";
#[derive(Default)]
struct Machine {
    readiness: bool,
    deletion: bool,
    recreation: bool,
    retired_verified: bool,
    original_marker: Option<String>,
    reclone_task: Option<String>,
    reclone_reads: usize,
    deleted: bool,
    shutdown_reads: usize,
    delete_reads: usize,
    absence_reads: usize,
    post_delete_inventory_reads: usize,
    snapshot_at: u64,
    running: bool,
    regenerated: bool,
    start_reads: usize,
    network_reads: usize,
    process_reads: [usize; 3],
    processes: [bool; 3],
    snapshot: Option<(String, String)>,
    snapshot_reads: usize,
    invalid: bool,
    requests: Vec<(String, String)>,
    marker: Option<String>,
    clone_reads: usize,
    resources: bool,
    resized: bool,
    resize_reads: usize,
    cloud: Option<BTreeMap<String, String>>,
    mutations: Vec<String>,
}
struct Tasks {
    clone: String,
    resize: String,
    start: String,
    snapshot: String,
    shutdown: String,
    delete: String,
}
pub struct Peer {
    task: tauri::async_runtime::JoinHandle<()>,
    state: Arc<Mutex<Machine>>,
    pub endpoint: String,
    pub ca: String,
    pub definition: String,
}
fn task(kind: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let vmid = if kind == "qmclone" { 9000 } else { 401 };
    format!("UPID:owned-node:00000001:00000002:{now:08X}:{kind}:{vmid}:reader@pve!mobile:")
}
fn form(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let url = reqwest::Url::parse(&format!("https://owned.invalid/?{text}")).ok()?;
    let pairs: Vec<_> = url.query_pairs().into_owned().collect();
    let result: BTreeMap<_, _> = pairs.iter().cloned().collect();
    (pairs.len() == result.len()).then_some(result)
}
impl Machine {
    fn configuration(&self) -> Value {
        let mut config = json!({"digest":if self.snapshot.is_some(){"9".repeat(40)}else if self.cloud.is_some(){"f".repeat(40)}else if self.resized{"e".repeat(40)}else if self.resources{"d".repeat(40)}else{"c".repeat(40)},"template":0,"name":"owned-creation","description":self.marker,"agent":"enabled=1","sockets":1,"cores":if self.resources{2}else{1},"vcpus":if self.resources{2}else{1},"memory":if self.resources{2048}else{1024},"cpulimit":0,"balloon":0,"scsi0":format!("local-lvm:vm-401-disk-0,size={}G",if self.resized{12}else{4}),"ide2":"local-lvm:vm-401-cloudinit,media=cdrom","net0":"virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1"});
        if let Some(fields) = &self.cloud {
            for key in ["net0", "ipconfig0", "citype", "ciupgrade", "sshkeys"] {
                config[key] = json!(fields[key]);
            }
        }
        if let Some((name, _)) = &self.snapshot {
            config["parent"] = json!(name);
        }
        config
    }
    fn handle(
        &mut self,
        method: &str,
        path: &str,
        bytes: &[u8],
        tasks: &Tasks,
        public_key: &str,
    ) -> Option<Value> {
        if self.requests.len() >= 2048 {
            return None;
        }
        self.requests.push((method.into(), path.into()));
        if method == "GET" && !bytes.is_empty() {
            return None;
        }
        let local = path.strip_prefix(PREFIX).unwrap_or(path);
        let cloned = self.marker.is_some() && !self.deleted;
        match (method, local) {
            ("GET", "/api2/json/version") => Some(json!({"version":"owned-creation-fixture"})),
            ("GET", "/api2/json/nodes") => Some(json!([{"node":"owned-node","status":"online"}])),
            ("GET", "/api2/json/cluster/resources?type=vm") => {
                let mut rows = vec![
                    json!({"node":"owned-node","vmid":9000,"type":"qemu","name":"Owned Debian template","status":"stopped","template":1}),
                ];
                if cloned {
                    rows.push(json!({"node":"owned-node","vmid":401,"type":"qemu","name":"owned-creation","status":if self.running{"running"}else{"stopped"},"template":0}));
                }
                Some(json!(rows))
            }
            ("GET", "/storage") => Some(
                json!([{"storage":"local-lvm","enabled":1,"active":1,"content":"images","avail":107374182400_u64}]),
            ),
            ("GET", "/network") => Some(json!([{"iface":"vmbr0","type":"bridge","active":1}])),
            ("GET", "/api2/json/cluster/nextid?vmid=401") if !cloned => {
                if self.deleted {
                    self.absence_reads += 1;
                }
                Some(json!(401))
            }
            ("GET", "/qemu/9000/feature?feature=clone") => Some(json!({"hasFeature":1})),
            ("GET", "/qemu/9000/config?current=1") => Some(
                json!({"digest":"a".repeat(40),"template":1,"agent":"enabled=1","scsi0":"local-lvm:base-9000-disk-0,size=4G","ide2":"local-lvm:vm-9000-cloudinit,media=cdrom","net0":"virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1"}),
            ),
            ("POST", "/qemu/9000/clone") if !cloned => {
                let fields = form(bytes)?;
                if fields.len() != 5
                    || fields.get("newid")?.as_str() != "401"
                    || fields.get("name")?.as_str() != "owned-creation"
                    || fields.get("storage")?.as_str() != "local-lvm"
                    || fields.get("full")?.as_str() != "1"
                {
                    return None;
                }
                let marker = fields.get("description")?;
                if !marker.starts_with("VMAnyware instance ")
                    || !marker.contains("definition-sha256:")
                    || !marker.contains("plan-sha256:")
                {
                    return None;
                }
                if self.deleted {
                    let retired = self.deletion
                        && self.recreation
                        && self.reclone_task.is_none()
                        && self.shutdown_reads >= 2
                        && self.delete_reads >= 3
                        && self.absence_reads >= 3
                        && self.post_delete_inventory_reads >= 2
                        && self.regenerated
                        && self.process_reads.iter().all(|n| *n >= 2)
                        && self.snapshot_reads >= 2
                        && self.mutations
                            == [
                                "clone",
                                "resources",
                                "resize",
                                "cloud-init",
                                "regenerate",
                                "start",
                                "cloud-probe",
                                "packages-install",
                                "packages-verify",
                                "snapshot",
                                "shutdown",
                                "delete",
                            ];
                    let old = self.marker.as_ref()?;
                    if !retired
                        || marker == old
                        || marker.lines().nth(1) != old.lines().nth(1)
                        || marker.lines().nth(2) == old.lines().nth(2)
                    {
                        return None;
                    }
                    self.original_marker = Some(old.clone());
                    self.retired_verified = true;
                    self.deleted = false;
                    self.running = false;
                    self.regenerated = false;
                    self.resources = false;
                    self.resized = false;
                    self.cloud = None;
                    self.snapshot = None;
                    self.snapshot_at = 0;
                    self.processes = [false; 3];
                    self.reclone_task =
                        Some(task("qmclone").replacen(":00000001:", ":00000003:", 1));
                }
                self.marker = Some(marker.clone());
                self.mutations.push("clone".into());
                Some(json!(self.reclone_task.as_ref().unwrap_or(&tasks.clone)))
            }
            ("GET", "/qemu/401/config?current=1") if cloned => Some(self.configuration()),
            ("GET", "/qemu/401/status/current") if cloned => {
                Some(json!({"vmid":401,"status":if self.running{"running"}else{"stopped"}}))
            }
            ("GET", "/qemu/401/pending") if cloned => Some(json!([])),
            ("PUT", "/qemu/401/config") if cloned => {
                let fields = form(bytes)?;
                if fields.contains_key("cores") && !self.resources {
                    let expected: BTreeMap<String, String> = [
                        ("digest", "c".repeat(40)),
                        ("sockets", "1".into()),
                        ("cores", "2".into()),
                        ("vcpus", "2".into()),
                        ("cpulimit", "0".into()),
                        ("memory", "2048".into()),
                        ("balloon", "0".into()),
                    ]
                    .into_iter()
                    .map(|(k, v)| (k.into(), v))
                    .collect();
                    if fields != expected {
                        return None;
                    }
                    self.resources = true;
                    self.mutations.push("resources".into());
                    Some(Value::Null)
                } else if self.resized && self.cloud.is_none() {
                    if fields.len() != 7
                        || fields.get("digest")? != &"e".repeat(40)
                        || fields.get("net0")? != "virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1"
                        || fields.get("ipconfig0")? != "ip=dhcp"
                        || fields.get("citype")? != "nocloud"
                        || fields.get("ciupgrade")? != "0"
                        || fields.get("delete")?
                            != "cicustom,cipassword,ciuser,nameserver,searchdomain"
                    {
                        return None;
                    }
                    let decoded = form(format!("key={}", fields.get("sshkeys")?).as_bytes())?;
                    if decoded.get("key")? != public_key {
                        return None;
                    }
                    self.cloud = Some(fields);
                    self.mutations.push("cloud-init".into());
                    Some(Value::Null)
                } else {
                    None
                }
            }
            ("PUT", "/qemu/401/resize") if self.resources && !self.resized => {
                let expected: BTreeMap<String, String> = [
                    ("digest", "d".repeat(40)),
                    ("disk", "scsi0".into()),
                    ("size", "12G".into()),
                ]
                .into_iter()
                .map(|(k, v)| (k.into(), v))
                .collect();
                if form(bytes)? != expected {
                    return None;
                }
                self.resized = true;
                self.mutations.push("resize".into());
                Some(json!(tasks.resize))
            }
            ("GET", path) if path.starts_with("/tasks/") && path.ends_with("/status") => {
                let encoded = &path[7..path.len() - 7];
                let upid = encoded
                    .replace("%3A", ":")
                    .replace("%40", "@")
                    .replace("%21", "!");
                if self.reclone_task.as_deref() == Some(&upid) {
                    self.reclone_reads += 1;
                    return Some(readiness::task_status(&upid, self.reclone_reads));
                }
                let reads = if upid == tasks.clone && cloned {
                    &mut self.clone_reads
                } else if upid == tasks.resize && self.resized {
                    &mut self.resize_reads
                } else if upid == tasks.start && self.mutations.iter().any(|m| m == "start") {
                    self.start_reads += 1;
                    if self.start_reads >= 2 {
                        self.running = true;
                    }
                    return Some(readiness::task_status(&upid, self.start_reads));
                } else if upid == tasks.snapshot && self.snapshot.is_some() {
                    self.snapshot_reads += 1;
                    return Some(readiness::task_status(&upid, self.snapshot_reads));
                } else if upid == tasks.shutdown && self.mutations.iter().any(|m| m == "shutdown") {
                    self.shutdown_reads += 1;
                    if self.shutdown_reads >= 2 {
                        self.running = false;
                    }
                    return Some(readiness::task_status(&upid, self.shutdown_reads));
                } else if upid == tasks.delete && self.mutations.iter().any(|m| m == "delete") {
                    self.delete_reads += 1;
                    if self.delete_reads >= 2 {
                        self.deleted = true;
                    }
                    return Some(readiness::task_status(&upid, self.delete_reads));
                } else {
                    return None;
                };
                *reads += 1;
                Some(
                    json!({"node":"owned-node","upid":upid,"status":if *reads>=2{"stopped"}else{"running"},"exitstatus":if *reads>=2{Some("OK")}else{None}}),
                )
            }
            _ => self.readiness_route(method, local, bytes, tasks, public_key),
        }
    }
}
impl Peer {
    pub async fn start(
        readiness: bool,
        public_key: Option<String>,
        deletion: bool,
        recreation: bool,
    ) -> Self {
        let certificate = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let ca = certificate.cert.pem();
        let config = tokio_rustls::rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![certificate.cert.der().clone()],
                tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer::from(
                    certificate.signing_key.serialize_der(),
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
        let state = Arc::new(Mutex::new(Machine {
            readiness,
            deletion,
            recreation,
            ..Default::default()
        }));
        let machine = state.clone();
        let public_key = public_key.unwrap_or_else(|| {
            ssh_key::PrivateKey::random(&mut rand::rng(), ssh_key::Algorithm::Ed25519)
                .unwrap()
                .public_key()
                .to_openssh()
                .unwrap()
        });
        let definition=format!("apiVersion: vmanyware.dev/v1\nkind: Environment\nmetadata:\n  name: owned-creation\nspec:\n  image: debian-13\n  resources:\n    cpu: 2\n    memoryMiB: 2048\n    diskGiB: 12\n  provisioning:\n    cloudInit: true\n    sshAuthorizedKeys:\n      - {public_key}\n    packages: []\n  lifecycle:\n    snapshotAfterProvisioning: false\n");
        let definition = if readiness {
            definition
                .replace("packages: []", "packages: [git]")
                .replace(
                    "snapshotAfterProvisioning: false",
                    "snapshotAfterProvisioning: true",
                )
        } else {
            definition
        };
        let task = tauri::async_runtime::spawn(async move {
            let tasks = Tasks {
                clone: task("qmclone"),
                resize: task("resize"),
                start: task("qmstart"),
                snapshot: task("qmsnapshot"),
                shutdown: task("qmshutdown"),
                delete: task("qmdestroy"),
            };
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    break;
                };
                let result=tokio::time::timeout(std::time::Duration::from_secs(5),async {
                    let mut stream=acceptor.accept(socket).await.map_err(|_|())?;
                    let mut bytes=Vec::new();let mut chunk=[0;1024];
                    let end=loop {
                        if let Some(end)=bytes.windows(4).position(|v|v==b"\r\n\r\n") {break end+4;}
                        let n=stream.read(&mut chunk).await.map_err(|_|())?;
                        if n==0 || bytes.len()+n>8192 {return Err(());}
                        bytes.extend_from_slice(&chunk[..n]);
                    };
                    let headers=std::str::from_utf8(&bytes[..end]).map_err(|_|())?;
                    let parts:Vec<_>=headers.lines().next().unwrap_or("").split(' ').collect();
                    if parts.len()!=3 || parts[2]!="HTTP/1.1" {return Err(());}
                    let method=parts[0].to_owned();let path=parts[1].to_owned();
                    if !headers.lines().any(|v|v.split_once(':').is_some_and(|(k,v)|k.eq_ignore_ascii_case("authorization")&&v.trim()==format!("PVEAPIToken=reader@pve!mobile={SECRET}"))) {return Err(());}
                    let length=headers.lines().find_map(|v|v.split_once(':').filter(|(k,_)|k.eq_ignore_ascii_case("content-length")).and_then(|(_,v)|v.trim().parse::<usize>().ok())).unwrap_or(0);
                    if length>8192 {return Err(());}
                    while bytes.len()<end+length {let n=stream.read(&mut chunk).await.map_err(|_|())?;if n==0{return Err(());}bytes.extend_from_slice(&chunk[..n]);}
                    let data=machine.lock().unwrap().handle(&method,&path,&bytes[end..end+length],&tasks,&public_key);
                    let Some(data)=data else {machine.lock().unwrap().invalid=true;return Err(());};
                    let body=json!({"data":data}).to_string();
                    let response=format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len());
                    stream.write_all(response.as_bytes()).await.map_err(|_|())
                }).await;
                if !matches!(result, Ok(Ok(()))) {
                    machine.lock().unwrap().invalid = true;
                }
            }
        });
        Self {
            task,
            state,
            endpoint,
            ca,
            definition,
        }
    }
    pub fn snapshot(&self) -> Value {
        let state = self.state.lock().unwrap();
        let mut expected = if state.readiness {
            vec![
                "clone",
                "resources",
                "resize",
                "cloud-init",
                "regenerate",
                "start",
                "cloud-probe",
                "packages-install",
                "packages-verify",
                "snapshot",
            ]
        } else {
            vec!["clone", "resources", "resize", "cloud-init"]
        };
        if state.deletion {
            expected.extend(["shutdown", "delete"]);
        }
        let recreated = state.reclone_task.is_some();
        if recreated {
            expected.push("clone");
        }
        let deleted = recreated && state.retired_verified
            || !state.deletion
            || (state.deleted
                && !state.running
                && state.shutdown_reads >= 2
                && state.delete_reads >= 3
                && state.absence_reads >= 3
                && state.post_delete_inventory_reads >= 2);
        let ready = if recreated {
            state.retired_verified
                && !state.deleted
                && !state.running
                && state.reclone_reads >= 2
                && !state.resources
                && !state.resized
                && state.cloud.is_none()
                && state.snapshot.is_none()
                && state.marker != state.original_marker
        } else {
            !state.readiness
                || (state.regenerated
                    && (state.running || state.deletion)
                    && state.start_reads >= 2
                    && state.network_reads >= 2
                    && state.process_reads.iter().all(|n| *n >= 2)
                    && state.snapshot_reads >= 2)
        };
        json!({"verified":!state.invalid && state.mutations==expected && state.clone_reads>=2 && state.resize_reads>=2 && ready && deleted,"invalid":state.invalid,"mutations":state.mutations,"cloneReads":state.clone_reads,"resizeReads":state.resize_reads,"startReads":state.start_reads,"networkReads":state.network_reads,"processReads":state.process_reads,"snapshotReads":state.snapshot_reads,"deleted":state.deleted,"recloneReads":state.reclone_reads,"retiredVerified":state.retired_verified,"shutdownReads":state.shutdown_reads,"deleteReads":state.delete_reads,"absenceReads":state.absence_reads,"postDeleteInventoryReads":state.post_delete_inventory_reads,"requests":state.requests})
    }
    pub fn stop(&self) {
        self.task.abort();
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        self.stop();
    }
}
