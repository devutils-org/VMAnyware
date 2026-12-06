use super::*;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

#[derive(Clone, Copy)]
enum Reply {
    Accepted,
    Lost,
    Forbidden,
    WrongTask,
    FailedTask,
    MissingSnapshot,
    RamSnapshot,
    IncompleteSnapshot,
    WrongDescription,
    ExistingSnapshot,
    UnsupportedSnapshot,
    RestoreConfigRam,
    RestoreConfigIncomplete,
    RestoreConfigMismatch,
    WrongCloneOwner,
    RunningClone,
    LockedClone,
    UnsafeCloneTemplate,
    AutostartCloneTemplate,
    AutostartCloneTarget,
    LostResources,
    UnchangedResources,
    LostDiskResponse,
    WrongDiskTask,
    UnchangedDisk,
    ForeignDiskVolume,
    OversizedDisk,
    AlreadySizedDisk,
    LostCloudInit,
    UnchangedCloudInit,
    ExtraNetwork,
    ForeignCloudInit,
    ChangedDuringSeed,
    SeedForbidden,
    WrongSeedNetwork,
    LostRegeneration,
    UnexpectedRegeneration,
    BadRegeneratedSeed,
    ChangedSeedPreview,
    LostFirstStart,
    WrongFirstStartTask,
    FailedFirstStart,
    StoppedAfterStart,
    ChangedAfterStart,
    ForeignAfterStart,
    GuestWrongMac,
    GuestDuplicateMac,
    GuestAmbiguousIpv4,
    GuestNetworkForbidden,
    ChangedDuringNetwork,
    GuestPaused,
    LostCloudProbe,
    InvalidProbePid,
    WaitingCloudProbe,
    DirtyCloudProbe,
    TruncatedCloudProbe,
    LostPackageInstall,
    LostPackageVerify,
    FailedPackageInstall,
    WrongPackageVerification,
    EmptyPackages,
    RequestedPostSnapshot,
    LostPostSnapshot,
    WrongPostSnapshotTask,
    MissingPostSnapshot,
    RamPostSnapshot,
    IncompletePostSnapshot,
    ChangedPostSnapshotConfig,
    FailedPostSnapshot,
}
#[derive(Clone, Copy, Default)]
enum DeletionCase {
    #[default]
    Normal,
    Protected,
    MissingOwner,
    ForeignOwner,
    DuplicateInventory,
    OversizedInventory,
    Ha,
    Replication,
    MissingAudit,
    RevokedAudit,
    ManagementChanged,
    ConfigChanged,
    SnapshotOnlyDisk,
    SnapshotForeign,
    SnapshotIncomplete,
    HostPath,
    UnknownSpecial,
    OversizedScope,
}
#[derive(Default)]
struct DeletionFixture {
    denied_mutation: bool,
    denied_visibility: bool,
    lost_reply: bool,
    wrong_task: bool,
    failed_task: bool,
    remaining_volume: bool,
    missing_preserved: bool,
    refused_absence: bool,
    deleted: bool,
    task_reads: usize,
    active: bool,
    case: DeletionCase,
    config_reads: usize,
    permission_reads: usize,
    ha_reads: usize,
}
struct Fixture {
    endpoint: String,
    ca: String,
    posts: Arc<AtomicUsize>,
    resource_puts: Arc<AtomicUsize>,
    resize_puts: Arc<AtomicUsize>,
    cloud_puts: Arc<AtomicUsize>,
    seed_reads: Arc<AtomicUsize>,
    regeneration_puts: Arc<AtomicUsize>,
    first_start_posts: Arc<AtomicUsize>,
    first_start_upid: String,
    network_reads: Arc<AtomicUsize>,
    network_bad: Arc<AtomicBool>,
    network_reply: Arc<std::sync::Mutex<Option<Reply>>>,
    probe_execs: Arc<AtomicUsize>,
    probe_reads: Arc<AtomicUsize>,
    package_installs: Arc<AtomicUsize>,
    package_verifications: Arc<AtomicUsize>,
    empty_packages: bool,
    post_snapshot_requested: bool,
    post_snapshot_posts: Arc<AtomicUsize>,
    post_snapshot_upid: String,
    bad_seed: Arc<AtomicBool>,
    disk_size: Arc<std::sync::atomic::AtomicU64>,
    resize_upid: String,
    pending_resources: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    changed: Arc<AtomicBool>,
    env_visible: Arc<AtomicBool>,
    env_foreign: Arc<AtomicBool>,
    env_stopped: Arc<AtomicBool>,
    env_forbidden: Arc<AtomicBool>,
    deletion_fixture: Arc<std::sync::Mutex<DeletionFixture>>,
    delete_requests: Arc<AtomicUsize>,
    delete_upid: String,
    task: tokio::task::JoinHandle<()>,
    upid: String,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn fixture(reply: Reply, kind: MachineKind, action: Action) -> Fixture {
    let env_visible = Arc::new(AtomicBool::new(true));
    let visible = env_visible.clone();
    let env_foreign = Arc::new(AtomicBool::new(false));
    let foreign = env_foreign.clone();
    let env_stopped = Arc::new(AtomicBool::new(false));
    let stopped = env_stopped.clone();
    let env_forbidden = Arc::new(AtomicBool::new(false));
    let forbidden = env_forbidden.clone();
    let deletion_fixture = Arc::new(std::sync::Mutex::new(DeletionFixture::default()));
    let deletion_state = deletion_fixture.clone();
    let delete_requests = Arc::new(AtomicUsize::new(0));
    let deletions = delete_requests.clone();
    let delete_upid = format!(
        "UPID:pve:00000009:00000002:{:08X}:qmdestroy:401:reader@pve!mobile:",
        now()
    );
    let deletion_task = delete_upid.clone();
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
    let posts = Arc::new(AtomicUsize::new(0));
    let seen = posts.clone();
    let resource_puts = Arc::new(AtomicUsize::new(0));
    let puts = resource_puts.clone();
    let resize_puts = Arc::new(AtomicUsize::new(0));
    let resized = resize_puts.clone();
    let cloud_puts = Arc::new(AtomicUsize::new(0));
    let clouds = cloud_puts.clone();
    let seed_reads = Arc::new(AtomicUsize::new(0));
    let seeds = seed_reads.clone();
    let regeneration_puts = Arc::new(AtomicUsize::new(0));
    let regenerations = regeneration_puts.clone();
    let first_start_posts = Arc::new(AtomicUsize::new(0));
    let starts = first_start_posts.clone();
    let network_reads = Arc::new(AtomicUsize::new(0));
    let networks = network_reads.clone();
    let network_reply = Arc::new(std::sync::Mutex::new(None));
    let network_mode = network_reply.clone();
    let network_bad = Arc::new(AtomicBool::new(false));
    let bad_network = network_bad.clone();
    let probe_execs = Arc::new(AtomicUsize::new(0));
    let probes = probe_execs.clone();
    let probe_reads = Arc::new(AtomicUsize::new(0));
    let process_reads = probe_reads.clone();
    let package_installs = Arc::new(AtomicUsize::new(0));
    let installs = package_installs.clone();
    let package_verifications = Arc::new(AtomicUsize::new(0));
    let verifications = package_verifications.clone();
    let first_started = Arc::new(AtomicBool::new(false));
    let first_start_upid = format!(
        "UPID:pve:00000001:00000002:{:08X}:qmstart:401:reader@pve!mobile:",
        now()
    );
    let start_task = first_start_upid.clone();
    let post_snapshot_posts = Arc::new(AtomicUsize::new(0));
    let post_snapshots = post_snapshot_posts.clone();
    let post_snapshot_upid = format!(
        "UPID:pve:00000001:00000002:{:08X}:qmsnapshot:401:reader@pve!mobile:",
        now()
    );
    let post_snapshot_task = post_snapshot_upid.clone();
    let post_snapshot_identity = Arc::new(std::sync::Mutex::new(None::<(String, String)>));
    let bad_seed = Arc::new(AtomicBool::new(false));
    let invalid_seed = bad_seed.clone();
    let cloud_settings = Arc::new(std::sync::Mutex::new(
        None::<std::collections::HashMap<String, String>>,
    ));
    let disk_size = Arc::new(std::sync::atomic::AtomicU64::new(
        if matches!(reply, Reply::OversizedDisk) {
            80
        } else if matches!(reply, Reply::AlreadySizedDisk) {
            40
        } else {
            4
        },
    ));
    let size = disk_size.clone();
    let resize_upid = format!(
        "UPID:pve:00000001:00000002:{:08X}:resize:401:reader@pve!mobile:",
        now()
    );
    let resize_task = resize_upid.clone();
    let pending_resources = Arc::new(AtomicBool::new(false));
    let pending = pending_resources.clone();
    let applied = Arc::new(AtomicBool::new(false));
    let running = Arc::new(AtomicBool::new(action == Action::Shutdown));
    let power = running.clone();
    let changed = Arc::new(AtomicBool::new(false));
    let change = changed.clone();
    let upid = format!(
        "UPID:pve:00000001:00000002:{:08X}:{}:201:reader@pve!mobile:",
        now(),
        action.task_kind(&kind)
    );
    let task_id = upid.clone();
    let clone_marker = Arc::new(std::sync::Mutex::new(String::new()));
    let task = tokio::spawn(async move {
        let mut reads = 0;
        let mut resize_reads = 0;
        let mut start_reads = 0;
        let mut install_reads = 0;
        let mut verify_reads = 0;
        let mut post_snapshot_reads = 0;
        loop {
            let (socket, _) = listener.accept().await.unwrap();
            let Ok(mut stream) = acceptor.accept(socket).await else {
                continue;
            };
            let mut request = Vec::new();
            let header_end = loop {
                let mut chunk = [0; 1024];
                let n = stream.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break None;
                }
                request.extend_from_slice(&chunk[..n]);
                assert!(request.len() < 8192);
                if let Some(pos) = request.windows(4).position(|v| v == b"\r\n\r\n") {
                    break Some(pos + 4);
                }
            };
            let Some(header_end) = header_end else {
                continue;
            };
            let headers = String::from_utf8_lossy(&request[..header_end]).to_string();
            assert!(headers
                .to_lowercase()
                .contains("authorization: pveapitoken=reader@pve!mobile=fixture-secret\r\n"));
            let length = headers
                .lines()
                .find_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            while request.len() < header_end + length {
                let mut chunk = [0; 1024];
                let n = stream.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..n]);
            }
            let mut tokens = headers.split_whitespace();
            let method = tokens.next().unwrap();
            let path = tokens.next().unwrap();
            let status = if power.load(Ordering::SeqCst) {
                "running"
            } else {
                "stopped"
            };
            let route = match kind {
                MachineKind::Qemu => "qemu",
                MachineKind::Lxc => "lxc",
            };
            let mut http = "200 OK";
            let body = if method == "PUT" {
                if path == "/api2/json/nodes/pve/qemu/401/cloudinit" {
                    assert_eq!(&request[header_end..], b"");
                    regenerations.fetch_add(1, Ordering::SeqCst);
                    if matches!(reply, Reply::LostRegeneration) {
                        continue;
                    }
                    if matches!(reply, Reply::BadRegeneratedSeed) {
                        invalid_seed.store(true, Ordering::SeqCst);
                    }
                    serde_json::json!({"data":if matches!(reply,Reply::UnexpectedRegeneration){serde_json::json!("unexpected-task")}else{serde_json::Value::Null}})
                } else if path == "/api2/json/nodes/pve/qemu/401/resize" {
                    let form: std::collections::HashMap<String, String> =
                        reqwest::Url::parse(&format!(
                            "https://form.invalid/?{}",
                            String::from_utf8_lossy(&request[header_end..])
                        ))
                        .unwrap()
                        .query_pairs()
                        .into_owned()
                        .collect();
                    assert_eq!(form.len(), 3);
                    assert_eq!(form.get("disk").map(String::as_str), Some("scsi0"));
                    assert_eq!(form.get("size").map(String::as_str), Some("40G"));
                    assert_eq!(form.get("digest"), Some(&"d".repeat(40)));
                    resized.fetch_add(1, Ordering::SeqCst);
                    if !matches!(reply, Reply::UnchangedDisk) {
                        size.store(40, Ordering::SeqCst);
                    }
                    if matches!(reply, Reply::LostDiskResponse) {
                        continue;
                    }
                    serde_json::json!({"data":if matches!(reply,Reply::WrongDiskTask){resize_task.replace(":401:",":999:")}else{resize_task.clone()}})
                } else {
                    assert_eq!(action, Action::Create);
                    assert_eq!(path, "/api2/json/nodes/pve/qemu/401/config");
                    let form: std::collections::HashMap<String, String> =
                        reqwest::Url::parse(&format!(
                            "https://form.invalid/?{}",
                            String::from_utf8_lossy(&request[header_end..])
                        ))
                        .unwrap()
                        .query_pairs()
                        .into_owned()
                        .collect();
                    if form.contains_key("net0") {
                        assert_eq!(form.len(), 7);
                        assert_eq!(form.get("digest"), Some(&"d".repeat(40)));
                        assert_eq!(
                            form.get("net0").unwrap(),
                            "virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1"
                        );
                        assert_eq!(form.get("ipconfig0").unwrap(), "ip=dhcp");
                        assert_eq!(form.get("citype").unwrap(), "nocloud");
                        assert_eq!(form.get("ciupgrade").unwrap(), "0");
                        assert_eq!(
                            form.get("delete").unwrap(),
                            "cicustom,cipassword,ciuser,nameserver,searchdomain"
                        );
                        let decoded = reqwest::Url::parse(&format!(
                            "https://form.invalid/?keys={}",
                            form.get("sshkeys").unwrap()
                        ))
                        .unwrap();
                        let key = decoded.query_pairs().next().unwrap().1.into_owned();
                        assert!(key.starts_with("ssh-ed25519 "));
                        assert_eq!(key.split_whitespace().count(), 2);
                        clouds.fetch_add(1, Ordering::SeqCst);
                        if !matches!(reply, Reply::UnchangedCloudInit) {
                            *cloud_settings.lock().unwrap() = Some(form);
                        }
                        if matches!(reply, Reply::LostCloudInit) {
                            continue;
                        }
                    } else {
                        assert_eq!(form.len(), 7);
                        for (key, value) in [
                            ("digest", "c".repeat(40)),
                            ("sockets", "1".into()),
                            ("cores", "4".into()),
                            ("vcpus", "4".into()),
                            ("cpulimit", "0".into()),
                            ("memory", "8192".into()),
                            ("balloon", "0".into()),
                        ] {
                            assert_eq!(form.get(key), Some(&value));
                        }
                        puts.fetch_add(1, Ordering::SeqCst);
                        if !matches!(reply, Reply::UnchangedResources) {
                            applied.store(true, Ordering::SeqCst);
                        }
                        if matches!(reply, Reply::LostResources) {
                            continue;
                        }
                    }
                    serde_json::json!({"data":null})
                }
            } else if method == "POST" {
                if action == Action::Create && path == "/api2/json/nodes/pve/qemu/401/snapshot" {
                    let form: std::collections::HashMap<String, String> =
                        reqwest::Url::parse(&format!(
                            "https://form.invalid/?{}",
                            String::from_utf8_lossy(&request[header_end..])
                        ))
                        .unwrap()
                        .query_pairs()
                        .into_owned()
                        .collect();
                    let marker = clone_marker.lock().unwrap().clone();
                    let instance = marker
                        .lines()
                        .next()
                        .unwrap()
                        .strip_prefix("VMAnyware instance ")
                        .unwrap();
                    assert_eq!(form.len(), 3);
                    assert_eq!(form["vmstate"], "0");
                    assert_eq!(form["snapname"], format!("vma-{instance}"));
                    assert_eq!(
                        form["description"],
                        format!("{marker}\nPost-provisioning disk snapshot")
                    );
                    *post_snapshot_identity.lock().unwrap() =
                        Some((form["snapname"].clone(), form["description"].clone()));
                    post_snapshots.fetch_add(1, Ordering::SeqCst);
                    if matches!(reply, Reply::LostPostSnapshot) {
                        continue;
                    }
                    serde_json::json!({"data":if matches!(reply,Reply::WrongPostSnapshotTask){post_snapshot_task.replace(":401:",":999:")}else{post_snapshot_task.clone()}})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/agent/exec"
                {
                    let body: serde_json::Value =
                        serde_json::from_slice(&request[header_end..]).unwrap();
                    if body["command"][0] == "/usr/bin/timeout" {
                        let args = body["command"].as_array().unwrap();
                        let verify = args[2] == "60";
                        assert_eq!(args[0], "/usr/bin/timeout");
                        assert_eq!(
                            &args[args.len() - 2..],
                            &[
                                serde_json::json!("build-essential"),
                                serde_json::json!("git")
                            ]
                        );
                        if verify {
                            assert_eq!(args.len(), 9);
                            assert_eq!(args[1], "--kill-after=5");
                            assert_eq!(args[3], "/bin/sh");
                            assert_eq!(args[4], "-c");
                            assert!(args[5].as_str().unwrap().contains("/usr/bin/dpkg-query"));
                            assert!(args[5].as_str().unwrap().contains("${declaration#*=}"));
                            verifications.fetch_add(1, Ordering::SeqCst);
                            if matches!(reply, Reply::LostPackageVerify) {
                                continue;
                            }
                            serde_json::json!({"data":{"pid":44}})
                        } else {
                            assert_eq!(args.len(), 12);
                            assert_eq!(args[1], "--kill-after=30");
                            assert_eq!(args[2], "900");
                            assert_eq!(args[3], "/usr/bin/env");
                            assert_eq!(args[4], "DEBIAN_FRONTEND=noninteractive");
                            assert_eq!(args[5], "APT_LISTCHANGES_FRONTEND=none");
                            assert_eq!(args[6], "/bin/sh");
                            assert_eq!(args[7], "-c");
                            assert!(args[8]
                                .as_str()
                                .unwrap()
                                .contains("--no-remove --no-install-recommends install -- \"$@\""));
                            installs.fetch_add(1, Ordering::SeqCst);
                            if matches!(reply, Reply::LostPackageInstall) {
                                continue;
                            }
                            serde_json::json!({"data":{"pid":43}})
                        }
                    } else {
                        assert_eq!(
                            body,
                            serde_json::json!({"command":["/usr/bin/cloud-init","status","--format","json"]})
                        );
                        probes.fetch_add(1, Ordering::SeqCst);
                        if matches!(reply, Reply::LostCloudProbe) {
                            continue;
                        }
                        serde_json::json!({"data":{"pid":if matches!(reply,Reply::InvalidProbePid){0}else{42}}})
                    }
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/status/start"
                {
                    assert_eq!(&request[header_end..], b"");
                    starts.fetch_add(1, Ordering::SeqCst);
                    first_started.store(true, Ordering::SeqCst);
                    if matches!(reply, Reply::LostFirstStart) {
                        continue;
                    }
                    serde_json::json!({"data":if matches!(reply,Reply::WrongFirstStartTask){start_task.replace(":401:",":999:")}else{start_task.clone()}})
                } else {
                    if action == Action::Create {
                        assert_eq!(path, "/api2/json/nodes/pve/qemu/201/clone");
                        let form: std::collections::HashMap<String, String> =
                            reqwest::Url::parse(&format!(
                                "https://form.invalid/?{}",
                                String::from_utf8_lossy(&request[header_end..])
                            ))
                            .unwrap()
                            .query_pairs()
                            .into_owned()
                            .collect();
                        assert_eq!(form.get("newid").map(String::as_str), Some("401"));
                        assert_eq!(form.get("name").map(String::as_str), Some("kernel-lab"));
                        assert_eq!(form.get("storage").map(String::as_str), Some("local-lvm"));
                        assert_eq!(form.get("full").map(String::as_str), Some("1"));
                        assert_eq!(form.len(), 5);
                        let marker = form.get("description").unwrap();
                        assert!(
                            marker.starts_with("VMAnyware instance ")
                                && marker.contains("definition-sha256:")
                                && marker.contains("plan-sha256:")
                        );
                        *clone_marker.lock().unwrap() = marker.clone();
                    } else if action == Action::Restore {
                        assert_eq!(
                            path,
                            format!(
                                "/api2/json/nodes/pve/{route}/201/snapshot/before-work/rollback"
                            )
                        );
                        assert_eq!(&request[header_end..], b"start=0");
                    } else if action == Action::Snapshot {
                        assert_eq!(path, format!("/api2/json/nodes/pve/{route}/201/snapshot"));
                        let form: std::collections::HashMap<String, String> =
                            reqwest::Url::parse(&format!(
                                "https://form.invalid/?{}",
                                String::from_utf8_lossy(&request[header_end..])
                            ))
                            .unwrap()
                            .query_pairs()
                            .into_owned()
                            .collect();
                        assert_eq!(
                            form.get("snapname").map(String::as_str),
                            Some("before-work")
                        );
                        assert_eq!(
                            form.get("description").map(String::as_str),
                            Some("Before & after + work")
                        );
                        assert_eq!(
                            form.get("vmstate").map(String::as_str),
                            if kind == MachineKind::Qemu {
                                Some("0")
                            } else {
                                None
                            }
                        );
                        assert_eq!(form.len(), if kind == MachineKind::Qemu { 3 } else { 2 });
                    } else {
                        assert_eq!(
                            path,
                            format!(
                                "/api2/json/nodes/pve/{route}/201/status/{}",
                                action.suffix()
                            )
                        );
                        assert_eq!(
                            &request[header_end..],
                            if action == Action::Shutdown {
                                b"timeout=60&forceStop=0".as_slice()
                            } else {
                                b""
                            }
                        );
                    }
                    seen.fetch_add(1, Ordering::SeqCst);
                    if matches!(reply, Reply::Forbidden) {
                        http = "403 Forbidden";
                        serde_json::json!({"error":"private failure fixture-secret"})
                    } else {
                        if action != Action::Snapshot {
                            power.store(action == Action::Start, Ordering::SeqCst);
                        }
                        if matches!(reply, Reply::Lost) {
                            continue;
                        }
                        let id = if matches!(reply, Reply::WrongTask) {
                            task_id.replace(":201:", ":202:")
                        } else {
                            task_id.clone()
                        };
                        serde_json::json!({"data":id})
                    }
                }
            } else if method == "DELETE" {
                assert_eq!(
                    path,
                    "/api2/json/nodes/pve/qemu/401?purge=0&destroy-unreferenced-disks=0"
                );
                assert_eq!(&request[header_end..], b"");
                deletions.fetch_add(1, Ordering::SeqCst);
                let mut state = deletion_state.lock().unwrap();
                state.deleted = true;
                if state.lost_reply {
                    continue;
                }
                serde_json::json!({"data":if state.wrong_task {deletion_task.replace(":401:",":999:")}else{deletion_task.clone()}})
            } else {
                assert_eq!(method, "GET");
                let deletion_active = deletion_state.lock().unwrap().active;
                if deletion_active
                    && path.starts_with("/api2/json/access/permissions?path=%2Fstorage%2F")
                {
                    let state = deletion_state.lock().unwrap();
                    let storage = if path.ends_with("local-lvm") {
                        "local-lvm"
                    } else if path.ends_with("local") {
                        "local"
                    } else {
                        panic!("unexpected storage visibility path")
                    };
                    serde_json::json!({"data":{format!("/storage/{storage}"):if state.denied_visibility {serde_json::json!({})}else{serde_json::json!({"Datastore.Allocate":0})}}})
                } else if deletion_active
                    && (path
                        == "/api2/json/nodes/pve/storage/local-lvm/content?content=images%2Ciso"
                        || path
                            == "/api2/json/nodes/pve/storage/local/content?content=images%2Ciso")
                {
                    let state = deletion_state.lock().unwrap();
                    let mut rows: Vec<_> = if path.contains("/storage/local/") {
                        vec![serde_json::json!({"volid":"local:iso/debian.iso"})]
                    } else {
                        ["vm-401-disk-0","vm-401-cloudinit","vm-401-disk-1","vm-401-fleece","vm-401-state-before-work","vm-401-disk-orphan","vm-401-disk-old"].iter().enumerate().filter(|(index,_)|!state.deleted||*index>=5||(*index==0&&state.remaining_volume)).map(|(_,name)|serde_json::json!({"volid":format!("local-lvm:{name}"),"vmid":777,"format":"raw"})).collect()
                    };
                    if state.deleted && state.missing_preserved {
                        rows.retain(|row| row["volid"] != "local-lvm:vm-401-disk-orphan");
                    }
                    serde_json::json!({"data":rows})
                } else if deletion_active && path == "/api2/json/cluster/nextid?vmid=401" {
                    let state = deletion_state.lock().unwrap();
                    if !state.deleted || state.refused_absence {
                        http = "500 Internal Server Error";
                        serde_json::json!({"error":"private fixture-secret"})
                    } else {
                        serde_json::json!({"data":401})
                    }
                } else if deletion_active
                    && path.contains(":qmdestroy:401:")
                    && path.ends_with("/status")
                {
                    let mut state = deletion_state.lock().unwrap();
                    state.task_reads += 1;
                    serde_json::json!({"data":{"node":"pve","upid":deletion_task,"status":if state.task_reads==1{"running"}else{"stopped"},"exitstatus":if state.failed_task{"private fixture-secret"}else{"OK"}}})
                } else if deletion_active
                    && path == "/api2/json/access/permissions?path=%2Fvms%2F401"
                {
                    let mut state = deletion_state.lock().unwrap();
                    state.permission_reads += 1;
                    if matches!(state.case, DeletionCase::MissingAudit)
                        || (matches!(state.case, DeletionCase::RevokedAudit)
                            && state.permission_reads >= 3)
                    {
                        serde_json::json!({"data":{}})
                    } else {
                        serde_json::json!({"data":{"/vms/401":if state.denied_mutation {serde_json::json!({"VM.Audit":0})}else{serde_json::json!({"VM.Audit":0,"VM.Allocate":0})}}})
                    }
                } else if deletion_active && path == "/api2/json/cluster/ha/resources" {
                    let mut state = deletion_state.lock().unwrap();
                    state.ha_reads += 1;
                    serde_json::json!({"data":if matches!(state.case,DeletionCase::Ha)||(matches!(state.case,DeletionCase::ManagementChanged)&&state.ha_reads>=2){serde_json::json!([{"sid":"vm:401","state":"disabled"}])}else{serde_json::json!([{"sid":"vm:777","private":"fixture-secret"}])}})
                } else if deletion_active && path == "/api2/json/cluster/replication" {
                    let state = deletion_state.lock().unwrap();
                    serde_json::json!({"data":if matches!(state.case,DeletionCase::Replication){serde_json::json!([{"id":"401-0","guest":401,"disable":1,"remove_job":"full"}])}else{serde_json::json!([])}})
                } else if deletion_active
                    && path
                        == "/api2/json/nodes/pve/storage/local-lvm/content?content=images&vmid=401"
                {
                    let state = deletion_state.lock().unwrap();
                    let mut rows:Vec<_>=["vm-401-disk-0","vm-401-cloudinit","vm-401-disk-1","vm-401-fleece","vm-401-state-before-work","vm-401-disk-orphan","vm-401-disk-old"].iter().map(|name|serde_json::json!({"volid":format!("local-lvm:{name}"),"vmid":401,"format":"raw","private":"fixture-secret"})).collect();
                    if matches!(state.case, DeletionCase::MissingOwner) {
                        rows[0].as_object_mut().unwrap().remove("vmid");
                    }
                    if matches!(state.case, DeletionCase::ForeignOwner) {
                        rows[0]["vmid"] = serde_json::json!(777);
                    }
                    if matches!(state.case, DeletionCase::DuplicateInventory) {
                        rows.push(rows[0].clone());
                    }
                    if matches!(state.case, DeletionCase::OversizedInventory) {
                        rows=(0..1025).map(|id|serde_json::json!({"volid":format!("local-lvm:vm-401-disk-{id}"),"vmid":401,"format":"raw"})).collect();
                    }
                    serde_json::json!({"data":rows})
                } else if deletion_active && path == "/api2/json/nodes/pve/qemu/401/snapshot" {
                    let state = deletion_state.lock().unwrap();
                    serde_json::json!({"data":[{"name":"current"},{"name":"before-work","description":"Before work","snaptime":1700000000,"vmstate":1,"snapstate":if matches!(state.case,DeletionCase::SnapshotIncomplete){Some("prepare")}else{None}}]})
                } else if deletion_active
                    && path == "/api2/json/nodes/pve/qemu/401/snapshot/before-work/config"
                {
                    let state = deletion_state.lock().unwrap();
                    let mut config = serde_json::json!({"template":0,"description":clone_marker.lock().unwrap().clone(),"scsi0":"local-lvm:vm-401-disk-0,size=40G","ide2":"local-lvm:vm-401-cloudinit,media=cdrom","vmstate":"local-lvm:vm-401-state-before-work","private":"fixture-secret"});
                    if matches!(state.case, DeletionCase::SnapshotForeign) {
                        config["description"] = serde_json::json!("other instance");
                    }
                    if matches!(state.case, DeletionCase::SnapshotOnlyDisk) {
                        config["scsi1"] = serde_json::json!("local-lvm:vm-401-disk-old,size=4G");
                    }
                    serde_json::json!({"data":config})
                } else if path == "/api2/json/version" {
                    serde_json::json!({"data":{"version":"9.2.2"}})
                } else if path == "/api2/json/nodes" {
                    serde_json::json!({"data":[{"node":"pve","status":"online"}]})
                } else if path == "/api2/json/cluster/resources?type=vm" {
                    let mut machines = vec![
                        serde_json::json!({"node":"pve","vmid":201,"type":route,"name":"fixture guest","status":status,"template":if action==Action::Create{1}else{0}}),
                    ];
                    if action == Action::Create
                        && !clone_marker.lock().unwrap().is_empty()
                        && visible.load(Ordering::SeqCst)
                        && !deletion_state.lock().unwrap().deleted
                    {
                        machines.push(serde_json::json!({"node":"pve","vmid":401,"type":"qemu","name":"kernel-lab","status":if stopped.load(Ordering::SeqCst){"stopped"}else{"running"},"template":0}));
                    }
                    serde_json::json!({"data":machines})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/feature?feature=snapshot"
                {
                    serde_json::json!({"data":{"hasFeature":1}})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/snapshot"
                {
                    let identity = post_snapshot_identity.lock().unwrap();
                    if let Some((name, description)) = identity
                        .as_ref()
                        .filter(|_| !matches!(reply, Reply::MissingPostSnapshot))
                    {
                        serde_json::json!({"data":[{"name":"current"},{"name":name,"description":description,"snaptime":now(),"vmstate":if matches!(reply,Reply::RamPostSnapshot){1}else{0},"snapstate":if matches!(reply,Reply::IncompletePostSnapshot){Some("prepare")}else{None}}]})
                    } else {
                        serde_json::json!({"data":[{"name":"current"}]})
                    }
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/agent/exec-status?pid=43"
                {
                    install_reads += 1;
                    if install_reads == 1 {
                        serde_json::json!({"data":{"exited":0}})
                    } else {
                        serde_json::json!({"data":{"exited":1,"exitcode":if matches!(reply,Reply::FailedPackageInstall){1}else{0},"out-data":"","err-data":"","out-truncated":0,"err-truncated":0}})
                    }
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/agent/exec-status?pid=44"
                {
                    verify_reads += 1;
                    if verify_reads == 1 {
                        serde_json::json!({"data":{"exited":false}})
                    } else {
                        serde_json::json!({"data":{"exited":true,"exitcode":0,"out-data":if matches!(reply,Reply::WrongPackageVerification){"private fixture-secret"}else{"VMANYWARE_PACKAGES_VERIFIED\n"},"err-data":"","out-truncated":0,"err-truncated":0}})
                    }
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/agent/exec-status?pid=42"
                {
                    let count = process_reads.fetch_add(1, Ordering::SeqCst);
                    if count == 0 {
                        serde_json::json!({"data":{"exited":0}})
                    } else {
                        let mut report = clean_cloud_report();
                        if matches!(reply, Reply::WaitingCloudProbe) {
                            report["status"] = serde_json::json!("running");
                            report["extended_status"] = serde_json::json!("running");
                        }
                        if matches!(reply, Reply::DirtyCloudProbe) {
                            report["recoverable_errors"] =
                                serde_json::json!({"private":["fixture-secret"]});
                        }
                        serde_json::json!({"data":{"exited":true,"exitcode":0,"out-data":report.to_string(),"out-truncated":if matches!(reply,Reply::TruncatedCloudProbe){1}else{0},"err-truncated":0}})
                    }
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/agent/network-get-interfaces"
                {
                    let reply = network_mode.lock().unwrap().unwrap_or(reply);
                    networks.fetch_add(1, Ordering::SeqCst);
                    if bad_network.load(Ordering::SeqCst)
                        || matches!(reply, Reply::GuestNetworkForbidden)
                    {
                        http = "403 Forbidden";
                        serde_json::json!({"error":"private failure fixture-secret"})
                    } else {
                        if matches!(reply, Reply::ChangedDuringNetwork) {
                            change.store(true, Ordering::SeqCst);
                        }
                        let mac = if matches!(reply, Reply::GuestWrongMac) {
                            "02:00:00:00:99:99"
                        } else {
                            "02:00:00:00:04:01"
                        };
                        let mut interfaces = serde_json::json!([{"name":"lo","hardware-address":"00:00:00:00:00:00","ip-addresses":[{"ip-address":"127.0.0.1","ip-address-type":"ipv4","prefix":8}]},{"name":"ens18","hardware-address":mac,"ip-addresses":[{"ip-address":"192.0.2.41","ip-address-type":"ipv4","prefix":24},{"ip-address":"fe80::1","ip-address-type":"ipv6","prefix":64}]}]);
                        if matches!(reply, Reply::GuestDuplicateMac) {
                            interfaces.as_array_mut().unwrap().push(serde_json::json!({"name":"ens19","hardware-address":mac,"ip-addresses":[]}));
                        }
                        if matches!(reply, Reply::GuestAmbiguousIpv4) {
                            interfaces[1]["ip-addresses"].as_array_mut().unwrap().push(serde_json::json!({"ip-address":"192.0.2.42","ip-address-type":"ipv4","prefix":24}));
                        }
                        serde_json::json!({"data":{"result":interfaces}})
                    }
                } else if action == Action::Create
                    && path.starts_with("/api2/json/nodes/pve/qemu/401/cloudinit/dump?type=")
                {
                    seeds.fetch_add(1, Ordering::SeqCst);
                    if matches!(reply, Reply::SeedForbidden) {
                        http = "403 Forbidden";
                        serde_json::json!({"error":"private failure fixture-secret"})
                    } else if path.ends_with("type=user") {
                        let fields = cloud_settings.lock().unwrap();
                        let encoded = &fields.as_ref().unwrap()["sshkeys"];
                        let url =
                            reqwest::Url::parse(&format!("https://form.invalid/?keys={encoded}"))
                                .unwrap();
                        let key = url.query_pairs().next().unwrap().1.into_owned();
                        let mut data = serde_json::json!({"hostname":"kernel-lab","manage_etc_hosts":true,"fqdn":"kernel-lab.example.test","users":["default"],"ssh_authorized_keys":[format!("{key} preview comment")],"chpasswd":{"expire":false},"package_upgrade":false});
                        if invalid_seed.load(Ordering::SeqCst)
                            && !matches!(reply, Reply::ChangedSeedPreview)
                        {
                            data["password"] = serde_json::json!("private fixture-secret");
                        }
                        let suffix = if invalid_seed.load(Ordering::SeqCst)
                            && matches!(reply, Reply::ChangedSeedPreview)
                        {
                            "# changed valid preview\n"
                        } else {
                            ""
                        };
                        serde_json::json!({"data":format!("#cloud-config\n{}{suffix}",serde_norway::to_string(&data).unwrap())})
                    } else {
                        assert!(path.ends_with("type=network"));
                        if matches!(reply, Reply::ChangedDuringSeed) {
                            change.store(true, Ordering::SeqCst);
                        }
                        serde_json::json!({"data":format!("version: 1\nconfig:\n  - type: physical\n    name: eth0\n    mac_address: '{}'\n    subnets:\n      - type: dhcp4\n  - type: nameserver\n    address: [192.0.2.53]\n    search: [example.test]\n",if matches!(reply,Reply::WrongSeedNetwork){"02:00:00:00:99:99"}else{"02:00:00:00:04:01"})})
                    }
                } else if action == Action::Create && path == "/api2/json/nodes/pve/storage" {
                    serde_json::json!({"data":[{"storage":"local-lvm","enabled":1,"active":1,"content":"images","avail":107374182400_u64}]})
                } else if action == Action::Create && path == "/api2/json/nodes/pve/network" {
                    serde_json::json!({"data":[{"iface":"vmbr0","type":"bridge","active":1}]})
                } else if action == Action::Create && path == "/api2/json/cluster/nextid?vmid=401" {
                    serde_json::json!({"data":401})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/201/feature?feature=clone"
                {
                    serde_json::json!({"data":{"hasFeature":1}})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/201/config?current=1"
                {
                    let mut config = serde_json::json!({"digest":if change.load(Ordering::SeqCst){"b".repeat(40)}else{"a".repeat(40)},"template":1,"scsi0":"local-lvm:base-201-disk-0,size=4G","ide2":"local-lvm:vm-201-cloudinit,media=cdrom"});
                    if matches!(reply, Reply::AutostartCloneTemplate) {
                        config["onboot"] = serde_json::json!(1);
                    }
                    if matches!(reply, Reply::UnsafeCloneTemplate) {
                        config["hostpci0"] = serde_json::json!("00:01.0");
                    }
                    serde_json::json!({"data":config})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/config?current=1"
                    && forbidden.load(Ordering::SeqCst)
                {
                    http = "403 Forbidden";
                    serde_json::json!({"error":"private fixture-secret"})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/config?current=1"
                {
                    let mut config = serde_json::json!({"digest":if change.load(Ordering::SeqCst)||(first_started.load(Ordering::SeqCst)&&matches!(reply,Reply::ChangedAfterStart)){"e".repeat(40)}else if applied.load(Ordering::SeqCst){"d".repeat(40)}else{"c".repeat(40)},"sockets":1,"cores":if applied.load(Ordering::SeqCst){4}else{1},"vcpus":if applied.load(Ordering::SeqCst){4}else{1},"memory":if applied.load(Ordering::SeqCst){"8192"}else{"1024"},"cpulimit":0,"balloon":0,"name":"kernel-lab","template":0,"description":if matches!(reply,Reply::WrongCloneOwner)||foreign.load(Ordering::SeqCst){"foreign".into()}else{clone_marker.lock().unwrap().clone()}});
                    if first_started.load(Ordering::SeqCst)
                        && matches!(reply, Reply::ForeignAfterStart)
                    {
                        config["description"] = serde_json::json!("foreign");
                    }
                    if let Some((name, _)) = post_snapshot_identity.lock().unwrap().as_ref() {
                        config["parent"] = serde_json::json!(name);
                        config["digest"] = serde_json::json!("f".repeat(40));
                        if matches!(reply, Reply::ChangedPostSnapshotConfig) {
                            config["cores"] = serde_json::json!(99);
                        }
                    }
                    config["ide2"] = serde_json::json!(format!(
                        "local-lvm:vm-{}-cloudinit,media=cdrom",
                        if matches!(reply, Reply::ForeignCloudInit) {
                            999
                        } else {
                            401
                        }
                    ));
                    config["net0"] =
                        serde_json::json!("virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1");
                    config["ciuser"] = serde_json::json!("inherited-user");
                    config["nameserver"] = serde_json::json!("192.0.2.53");
                    if matches!(reply, Reply::ExtraNetwork) {
                        config["net1"] = serde_json::json!("virtio=02:00:00:00:04:02,bridge=vmbr0");
                    }
                    if let Some(fields) = cloud_settings.lock().unwrap().as_ref() {
                        for key in ["net0", "ipconfig0", "citype", "ciupgrade", "sshkeys"] {
                            config[key] = serde_json::json!(fields[key]);
                        }
                        for key in [
                            "ciuser",
                            "cipassword",
                            "cicustom",
                            "nameserver",
                            "searchdomain",
                        ] {
                            config.as_object_mut().unwrap().remove(key);
                        }
                    }
                    config["scsi0"] = serde_json::json!(format!(
                        "local-lvm:vm-{}-disk-0,size={}G",
                        if matches!(reply, Reply::ForeignDiskVolume) {
                            999
                        } else {
                            401
                        },
                        size.load(Ordering::SeqCst)
                    ));
                    if matches!(reply, Reply::AutostartCloneTarget) {
                        config["onboot"] = serde_json::json!(1);
                    }
                    if matches!(reply, Reply::LockedClone) {
                        config["lock"] = serde_json::json!("clone");
                    }
                    if deletion_active {
                        let mut state = deletion_state.lock().unwrap();
                        state.config_reads += 1;
                        config["unused0"] = serde_json::json!("local-lvm:vm-401-disk-1");
                        config["ide0"] = serde_json::json!("local:iso/debian.iso,media=cdrom");
                        config["special-sections"] = serde_json::json!({"fleecing":{"fleecing-images":"local-lvm:vm-401-fleece"}});
                        config["private"] = serde_json::json!("fixture-secret");
                        if matches!(state.case, DeletionCase::OversizedScope) {
                            config["private-large"] = serde_json::json!("x".repeat(512 * 1024));
                        }
                        if matches!(state.case, DeletionCase::Protected) {
                            config["protection"] = serde_json::json!(1);
                        }
                        if matches!(state.case, DeletionCase::ConfigChanged)
                            && state.config_reads >= 3
                        {
                            config["digest"] = serde_json::json!("8".repeat(40));
                        }
                        if matches!(state.case, DeletionCase::HostPath) {
                            config["scsi0"] = serde_json::json!("/dev/private-path");
                        }
                        if matches!(state.case, DeletionCase::UnknownSpecial) {
                            config["special-sections"] =
                                serde_json::json!({"unknown":{"private":"fixture-secret"}});
                        }
                    }
                    serde_json::json!({"data":config})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/pending"
                {
                    serde_json::json!({"data":if pending.load(Ordering::SeqCst){serde_json::json!([{"key":"memory","value":"1024","pending":"2048"}])}else{serde_json::json!([])}})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/401/status/current"
                {
                    serde_json::json!({"data":{"vmid":401,"qmpstatus":if matches!(reply,Reply::GuestPaused){"paused"}else if first_started.load(Ordering::SeqCst){"running"}else{"stopped"},"status":if !stopped.load(Ordering::SeqCst) && (matches!(reply,Reply::RunningClone)||(first_started.load(Ordering::SeqCst)&&!matches!(reply,Reply::StoppedAfterStart))){"running"}else{"stopped"}}})
                } else if path == format!("/api2/json/nodes/pve/{route}/201/config?current=1") {
                    serde_json::json!({"data":{"digest":if change.load(Ordering::SeqCst){"b".repeat(40)}else{"a".repeat(40)}}})
                } else if path == format!("/api2/json/nodes/pve/{route}/201/status/current") {
                    serde_json::json!({"data":{"vmid":201,"status":status}})
                } else if path
                    == format!("/api2/json/nodes/pve/{route}/201/feature?feature=snapshot")
                {
                    serde_json::json!({"data":{"hasFeature":if matches!(reply,Reply::UnsupportedSnapshot){0}else{1}}})
                } else if path == format!("/api2/json/nodes/pve/{route}/201/snapshot") {
                    let exists = action == Action::Restore
                        || seen.load(Ordering::SeqCst) > 0
                        || matches!(
                            reply,
                            Reply::ExistingSnapshot
                                | Reply::RestoreConfigRam
                                | Reply::RestoreConfigIncomplete
                                | Reply::RestoreConfigMismatch
                        );
                    if !exists || matches!(reply, Reply::MissingSnapshot) {
                        serde_json::json!({"data":[{"name":"current"}]})
                    } else {
                        serde_json::json!({"data":[{"name":"before-work","description":if matches!(reply,Reply::WrongDescription){"Different"}else{"Before & after + work"},"snaptime":if action == Action::Restore || matches!(reply, Reply::ExistingSnapshot | Reply::RestoreConfigRam | Reply::RestoreConfigIncomplete | Reply::RestoreConfigMismatch){1700000000}else{now()},"vmstate":if matches!(reply,Reply::RamSnapshot){1}else{0},"snapstate":if matches!(reply,Reply::IncompleteSnapshot){Some("prepare")}else{None}}]})
                    }
                } else if path
                    == format!("/api2/json/nodes/pve/{route}/201/snapshot/before-work/config")
                {
                    {
                        let mut saved = serde_json::json!({"snaptime":1700000000,"description":"Before & after + work","scsi0":"storage:vm-201-disk-0","privateField":if change.load(Ordering::SeqCst){"changed private"}else{"private fixture-secret"}});
                        match reply {
                            Reply::RestoreConfigRam => {
                                saved["vmstate"] = serde_json::json!("storage:vm-201-state")
                            }
                            Reply::RestoreConfigIncomplete => {
                                saved["snapstate"] = serde_json::json!("prepare")
                            }
                            Reply::RestoreConfigMismatch => {
                                saved["snaptime"] = serde_json::json!(1700000001)
                            }
                            _ => {}
                        }
                        serde_json::json!({"data":saved})
                    }
                } else if action == Action::Create
                    && path.contains("qmsnapshot")
                    && path.ends_with("/status")
                {
                    post_snapshot_reads += 1;
                    if post_snapshot_reads == 1 {
                        serde_json::json!({"data":{"node":"pve","upid":post_snapshot_task,"status":"running"}})
                    } else {
                        serde_json::json!({"data":{"node":"pve","upid":post_snapshot_task,"status":"stopped","exitstatus":if matches!(reply,Reply::FailedPostSnapshot){"private fixture-secret"}else{"OK"}}})
                    }
                } else if action == Action::Create
                    && path.contains("qmstart")
                    && path.ends_with("/status")
                {
                    start_reads += 1;
                    if start_reads == 1 {
                        serde_json::json!({"data":{"node":"pve","upid":start_task,"status":"running"}})
                    } else {
                        serde_json::json!({"data":{"node":"pve","upid":start_task,"status":"stopped","exitstatus":if matches!(reply,Reply::FailedFirstStart){"private failure fixture-secret"}else{"OK"}}})
                    }
                } else if path.contains("/tasks/")
                    && path.contains("resize")
                    && path.ends_with("/status")
                {
                    resize_reads += 1;
                    if resize_reads == 1 {
                        serde_json::json!({"data":{"node":"pve","upid":resize_task,"status":"running"}})
                    } else {
                        serde_json::json!({"data":{"node":"pve","upid":resize_task,"status":"stopped","exitstatus":"OK"}})
                    }
                } else if path.contains("/tasks/") && path.ends_with("/status") {
                    reads += 1;
                    if reads == 1 {
                        serde_json::json!({"data":{"node":"pve","upid":task_id,"status":"running"}})
                    } else {
                        serde_json::json!({"data":{"node":"pve","upid":task_id,"status":"stopped","exitstatus":if matches!(reply,Reply::FailedTask){"private error fixture-secret"}else{"OK"}}})
                    }
                } else {
                    panic!("Unexpected read route")
                }
            };
            let text = body.to_string();
            let response=format!("HTTP/1.1 {http}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",text.len());
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    Fixture {
        endpoint,
        ca,
        posts,
        resource_puts,
        resize_puts,
        cloud_puts,
        seed_reads,
        regeneration_puts,
        first_start_posts,
        first_start_upid,
        network_reads,
        network_bad,
        network_reply,
        probe_execs,
        probe_reads,
        package_installs,
        package_verifications,
        empty_packages: matches!(reply, Reply::EmptyPackages),
        post_snapshot_requested: matches!(
            reply,
            Reply::RequestedPostSnapshot
                | Reply::LostPostSnapshot
                | Reply::WrongPostSnapshotTask
                | Reply::MissingPostSnapshot
                | Reply::RamPostSnapshot
                | Reply::IncompletePostSnapshot
                | Reply::ChangedPostSnapshotConfig
                | Reply::FailedPostSnapshot
        ),
        post_snapshot_posts,
        post_snapshot_upid,
        bad_seed,
        disk_size,
        resize_upid,
        pending_resources,
        running,
        changed,
        env_visible,
        env_foreign,
        env_stopped,
        env_forbidden,
        deletion_fixture,
        delete_requests,
        delete_upid,
        task,
        upid,
    }
}

fn target(kind: MachineKind) -> Target {
    Target {
        node: "pve".into(),
        vmid: 201,
        kind,
    }
}
async fn connect(state: &DirectProxmox, f: &Fixture) -> u64 {
    state
        .connect(&f.endpoint, "reader@pve!mobile", "fixture-secret", &f.ca)
        .await
        .unwrap()
        .connection_id
}

#[tokio::test]
async fn confirmed_lifecycle_submits_once_and_recovers_after_restart() {
    for (kind, action) in [
        (MachineKind::Qemu, Action::Start),
        (MachineKind::Qemu, Action::Shutdown),
        (MachineKind::Lxc, Action::Start),
        (MachineKind::Lxc, Action::Shutdown),
    ] {
        let f = fixture(Reply::Accepted, kind.clone(), action).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = state
            .prepare_action(id, target(kind), action)
            .await
            .unwrap();
        assert_eq!(op.phase, Phase::Review);
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert!(state.confirm_action(id, &op.id, false).await.is_err());
        let submitted = state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(submitted.phase, Phase::Running);
        assert_eq!(
            state.confirm_action(id, &op.id, true).await.unwrap().phase,
            Phase::Running
        );
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Running
        );
        drop(state);
        let reopened = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&reopened, &f).await;
        assert_eq!(
            reopened.read_action(id, &op.id).await.unwrap().phase,
            Phase::Succeeded
        );
        assert_eq!(
            reopened
                .confirm_action(id, &op.id, true)
                .await
                .unwrap()
                .phase,
            Phase::Succeeded
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        let saved = fs::read_to_string(directory.path().join("actions/journal.json")).unwrap();
        assert!(!saved.contains("fixture-secret"));
    }
}

#[tokio::test]
async fn lost_response_is_not_replayed_and_explicit_task_attachment_recovers_it() {
    let f = fixture(Reply::Lost, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Uncertain
    );
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Uncertain
    );
    assert!(state
        .prepare_action(id, target(MachineKind::Qemu), Action::Shutdown)
        .await
        .is_err());
    drop(state);
    let reopened = DirectProxmox::with_journal(path);
    let id = connect(&reopened, &f).await;
    assert_eq!(
        reopened.read_action(id, &op.id).await.unwrap().phase,
        Phase::Uncertain
    );
    assert!(reopened
        .attach_task(id, op.id.clone(), f.upid.clone(), false)
        .await
        .is_err());
    assert!(reopened
        .attach_task(id, op.id.clone(), f.upid.replace(":201:", ":202:"), true)
        .await
        .is_err());
    assert!(reopened
        .attach_task(
            id,
            op.id.clone(),
            f.upid.replace("qmstart", "qmshutdown"),
            true
        )
        .await
        .is_err());
    assert_eq!(
        reopened
            .attach_task(id, op.id.clone(), f.upid.clone(), true)
            .await
            .unwrap()
            .phase,
        Phase::Running
    );
    assert_eq!(
        reopened.read_action(id, &op.id).await.unwrap().phase,
        Phase::Succeeded
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn changed_config_or_power_and_expired_review_cannot_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    f.changed.store(false, Ordering::SeqCst);
    f.running.store(true, Ordering::SeqCst);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    f.running.store(false, Ordering::SeqCst);
    state
        .journal
        .edit(|ops| {
            ops[0].expires_at = 0;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Cancelled
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn authorization_failure_is_terminal_but_unmatched_task_is_uncertain() {
    for (reply, phase) in [
        (Reply::Forbidden, Phase::Failed),
        (Reply::WrongTask, Phase::Uncertain),
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Start).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = state
            .prepare_action(id, target(MachineKind::Qemu), Action::Start)
            .await
            .unwrap();
        let result = state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(result.phase, phase);
        assert!(!result.note.contains("fixture-secret"));
        state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn provider_task_failure_does_not_expose_raw_details() {
    let f = fixture(Reply::FailedTask, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    state.confirm_action(id, &op.id, true).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let result = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(result.phase, Phase::Failed);
    assert!(!serde_json::to_string(&result)
        .unwrap()
        .contains("fixture-secret"));
}

#[tokio::test]
async fn corrupt_history_and_other_server_refuse_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let other = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    let id = connect(&state, &other).await;
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    fs::write(path.join("journal.json"), b"broken").unwrap();
    assert!(state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .is_err());
    assert_eq!(
        f.posts.load(Ordering::SeqCst) + other.posts.load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn concurrent_confirmation_claims_the_dispatch_marker_once() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    let (a, b) = tokio::join!(
        state.confirm_action(id, &op.id, true),
        state.confirm_action(id, &op.id, true)
    );
    assert!(a.is_ok() || b.is_ok());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn restart_cancels_unsubmitted_reviews_and_never_resends_submission_marker() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Cancelled
    );
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    state
        .journal
        .edit(|ops| {
            ops.iter_mut().find(|v| v.id == op.id).unwrap().phase = Phase::Submitting;
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Uncertain
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn uncertain_outcome_requires_manual_acknowledgement_and_is_never_replayed() {
    let f = fixture(Reply::Lost, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    state.confirm_action(id, &op.id, true).await.unwrap();
    assert!(state.acknowledge_action(id, &op.id, false).await.is_err());
    let result = state.acknowledge_action(id, &op.id, true).await.unwrap();
    assert_eq!(result.phase, Phase::Acknowledged);
    assert!(result.note.contains("outcome remains unknown"));
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Acknowledged
    );
    assert!(state
        .prepare_action(id, target(MachineKind::Qemu), Action::Shutdown)
        .await
        .is_ok());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn known_running_task_cannot_be_acknowledged_and_changed_power_is_not_success() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    state.confirm_action(id, &op.id, true).await.unwrap();
    state
        .journal
        .edit(|ops| {
            ops.iter_mut()
                .find(|saved| saved.id == op.id)
                .unwrap()
                .phase = Phase::Uncertain;
            Ok(())
        })
        .unwrap();
    assert!(state.acknowledge_action(id, &op.id, true).await.is_err());
    f.running.store(false, Ordering::SeqCst);
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Uncertain
    );
    assert_eq!(
        state
            .acknowledge_action(id, &op.id, true)
            .await
            .unwrap()
            .phase,
        Phase::Acknowledged
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn journal_lock_refuses_dispatch_and_files_are_private() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path.join("journal.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    drop(lock);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(
            fs::metadata(path.join("journal.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }
    state.confirm_action(id, &op.id, true).await.unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

fn snapshot_request() -> super::super::snapshots::SnapshotRequest {
    super::super::snapshots::SnapshotRequest {
        name: "before-work".into(),
        description: "Before & after + work".into(),
    }
}

#[tokio::test]
async fn snapshot_creation_is_reviewed_once_and_recovers_with_independent_observation() {
    for kind in [MachineKind::Qemu, MachineKind::Lxc] {
        let f = fixture(Reply::Accepted, kind.clone(), Action::Snapshot).await;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        let op = state
            .prepare_action_with_snapshot(
                id,
                target(kind),
                Action::Snapshot,
                Some(snapshot_request()),
            )
            .await
            .unwrap();
        assert_eq!(op.phase, Phase::Review);
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert!(state.confirm_action(id, &op.id, false).await.is_err());
        let submitted = state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(submitted.phase, Phase::Running);
        state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        drop(state);
        let restored = DirectProxmox::with_journal(path);
        let id = connect(&restored, &f).await;
        assert_eq!(
            restored.read_action(id, &op.id).await.unwrap().phase,
            Phase::Running
        );
        assert_eq!(
            restored.read_action(id, &op.id).await.unwrap().phase,
            Phase::Succeeded
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        let bytes = std::fs::read(directory.path().join("actions/journal.json")).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("fixture-secret"));
    }
}

#[tokio::test]
async fn snapshot_task_ok_needs_matching_complete_disk_metadata() {
    for reply in [
        Reply::MissingSnapshot,
        Reply::RamSnapshot,
        Reply::IncompleteSnapshot,
        Reply::WrongDescription,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Snapshot).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = state
            .prepare_action_with_snapshot(
                id,
                target(MachineKind::Qemu),
                Action::Snapshot,
                Some(snapshot_request()),
            )
            .await
            .unwrap();
        state.confirm_action(id, &op.id, true).await.unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Uncertain
        );
        state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn snapshot_preflight_and_changed_review_refuse_dispatch() {
    for reply in [Reply::ExistingSnapshot, Reply::UnsupportedSnapshot] {
        let f = fixture(reply, MachineKind::Qemu, Action::Snapshot).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        assert!(state
            .prepare_action_with_snapshot(
                id,
                target(MachineKind::Qemu),
                Action::Snapshot,
                Some(snapshot_request())
            )
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    }
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Snapshot).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    assert!(state
        .prepare_action(id, target(MachineKind::Qemu), Action::Snapshot)
        .await
        .is_err());
    let op = state
        .prepare_action_with_snapshot(
            id,
            target(MachineKind::Qemu),
            Action::Snapshot,
            Some(snapshot_request()),
        )
        .await
        .unwrap();
    f.running.store(true, Ordering::SeqCst);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    f.running.store(false, Ordering::SeqCst);
    f.changed.store(true, Ordering::SeqCst);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn lost_snapshot_reply_is_never_replayed_and_task_attachment_recovers() {
    let f = fixture(Reply::Lost, MachineKind::Qemu, Action::Snapshot).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action_with_snapshot(
            id,
            target(MachineKind::Qemu),
            Action::Snapshot,
            Some(snapshot_request()),
        )
        .await
        .unwrap();
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Uncertain
    );
    state.confirm_action(id, &op.id, true).await.unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    state
        .attach_task(id, op.id.clone(), f.upid.clone(), true)
        .await
        .unwrap();
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Succeeded
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn restore_inspection_is_read_only_scoped_and_hides_saved_configuration() {
    for kind in [MachineKind::Qemu, MachineKind::Lxc] {
        let f = fixture(Reply::ExistingSnapshot, kind.clone(), Action::Snapshot).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        let inspection = state
            .inspect_restore(id, target(kind.clone()), "before-work")
            .await
            .unwrap();
        let public = serde_json::to_value(inspection).unwrap();
        assert_eq!(public["snapshot"]["name"], "before-work");
        assert_eq!(public["target"]["vmid"], 201);
        assert_eq!(public["snapshotConfigHash"].as_str().unwrap().len(), 64);
        assert!(!public.to_string().contains("fixture-secret"));
        assert!(!public.to_string().contains("scsi0"));
        f.changed.store(true, Ordering::SeqCst);
        let changed = serde_json::to_value(
            state
                .inspect_restore(id, target(kind.clone()), "before-work")
                .await
                .unwrap(),
        )
        .unwrap();
        assert_ne!(public["snapshotConfigHash"], changed["snapshotConfigHash"]);
        f.running.store(true, Ordering::SeqCst);
        assert!(state
            .inspect_restore(id, target(kind), "before-work")
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert!(!directory.path().join("actions/journal.json").exists());
    }
}

#[tokio::test]
async fn restore_inspection_refuses_missing_invalid_and_wrong_connection() {
    let f = fixture(Reply::MissingSnapshot, MachineKind::Qemu, Action::Snapshot).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    for name in ["before-work", "current", "../work", ""] {
        assert!(state
            .inspect_restore(id, target(MachineKind::Qemu), name)
            .await
            .is_err());
    }
    assert!(state
        .inspect_restore(id + 1, target(MachineKind::Qemu), "before-work")
        .await
        .is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn restore_inspection_rejects_saved_ram_incomplete_and_changed_metadata() {
    for reply in [
        Reply::RestoreConfigRam,
        Reply::RestoreConfigIncomplete,
        Reply::RestoreConfigMismatch,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Snapshot).await;
        let state = DirectProxmox::default();
        let id = connect(&state, &f).await;
        assert!(state
            .inspect_restore(id, target(MachineKind::Qemu), "before-work")
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn restore_requires_separate_loss_consent_sends_once_and_recovers() {
    for kind in [MachineKind::Qemu, MachineKind::Lxc] {
        let f = fixture(Reply::Accepted, kind.clone(), Action::Restore).await;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        let op = state
            .prepare_restore(id, target(kind.clone()), "before-work")
            .await
            .unwrap();
        assert_eq!(op.phase, Phase::Review);
        assert!(!op.data_loss_accepted);
        assert!(state.confirm_action(id, &op.id, true).await.is_err());
        assert!(state
            .confirm_action_with_consent(id, &op.id, false, true)
            .await
            .is_err());
        assert!(state
            .confirm_action_with_consent(id, &op.id, true, false)
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        let submitted = state
            .confirm_action_with_consent(id, &op.id, true, true)
            .await
            .unwrap();
        assert!(submitted.data_loss_accepted);
        assert_eq!(submitted.phase, Phase::Running);
        state
            .confirm_action_with_consent(id, &op.id, true, true)
            .await
            .unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        drop(state);
        let state = DirectProxmox::with_journal(path);
        let id = connect(&state, &f).await;
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Running
        );
        let result = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(result.phase, Phase::Succeeded);
        assert!(result.note.contains("not been independently verified"));
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert!(!String::from_utf8_lossy(
            &std::fs::read(directory.path().join("actions/journal.json")).unwrap()
        )
        .contains("fixture-secret"));
    }
}

#[tokio::test]
async fn restore_changed_machine_or_saved_snapshot_cannot_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Restore).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_restore(id, target(MachineKind::Qemu), "before-work")
        .await
        .unwrap();
    f.running.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_action_with_consent(id, &op.id, true, true)
        .await
        .is_err());
    f.running.store(false, Ordering::SeqCst);
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_action_with_consent(id, &op.id, true, true)
        .await
        .is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn restore_lost_reply_is_not_replayed_and_task_attachment_recovers() {
    let f = fixture(Reply::Lost, MachineKind::Lxc, Action::Restore).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_restore(id, target(MachineKind::Lxc), "before-work")
        .await
        .unwrap();
    assert_eq!(
        state
            .confirm_action_with_consent(id, &op.id, true, true)
            .await
            .unwrap()
            .phase,
        Phase::Uncertain
    );
    state
        .confirm_action_with_consent(id, &op.id, true, true)
        .await
        .unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    state
        .attach_task(id, op.id.clone(), f.upid.clone(), true)
        .await
        .unwrap();
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Succeeded
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn restore_task_ok_with_changed_snapshot_does_not_claim_success() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Restore).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_restore(id, target(MachineKind::Qemu), "before-work")
        .await
        .unwrap();
    state
        .confirm_action_with_consent(id, &op.id, true, true)
        .await
        .unwrap();
    f.changed.store(true, Ordering::SeqCst);
    state.read_action(id, &op.id).await.unwrap();
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Uncertain
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

async fn prepare_clone(state: &DirectProxmox, id: u64) -> Operation {
    prepare_clone_packages(state, id, false, false).await
}
async fn prepare_clone_packages(
    state: &DirectProxmox,
    id: u64,
    empty: bool,
    snapshot: bool,
) -> Operation {
    use super::super::provisioning::plan::{Request, TemplateAttestation};
    let mut definition = vmanyware_definition::Definition::parse(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../examples/kernel-lab.yaml"
    )))
    .unwrap();
    if empty {
        definition.spec.provisioning.packages.clear();
    }
    definition.spec.lifecycle.snapshot_after_provisioning = snapshot;
    let request = Request {
        definition_name: definition.metadata.name.clone(),
        definition_hash: definition.hash().unwrap(),
        node: "pve".into(),
        template_vmid: 201,
        target_vmid: 401,
        storage: "local-lvm".into(),
        bridge: "vmbr0".into(),
        disk_device: "scsi0".into(),
        guest_user: "debian".into(),
    };
    let plan = serde_json::to_value(
        state
            .creation_plan(id, request.clone(), definition.clone())
            .await
            .unwrap(),
    )
    .unwrap();
    state
        .creation_review(
            id,
            request,
            definition,
            plan["planHash"].as_str().unwrap(),
            TemplateAttestation {
                image_verified: true,
                default_user_password_locked: true,
                default_user_no_authorized_keys: true,
            },
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn confirmed_clone_posts_once_and_recovers_as_cloned_not_ready() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = prepare_clone(&state, id).await;
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    assert!(state
        .confirm_review(id, &op.id, false, false, true)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_review(id, &op.id, true, false, true),
        state.confirm_review(id, &op.id, true, false, true)
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Running
    );
    let result = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(result.phase, Phase::Cloned);
    assert!(result.note.contains("readiness are not complete"));
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Cloned
    );
    state
        .confirm_review(id, &op.id, true, false, true)
        .await
        .unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn clone_ownership_stopped_state_and_unlock_are_required_after_task_ok() {
    for reply in [
        Reply::WrongCloneOwner,
        Reply::RunningClone,
        Reply::LockedClone,
        Reply::AutostartCloneTarget,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = prepare_clone(&state, id).await;
        state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Uncertain
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn clone_lost_reply_and_wrong_source_task_never_replay() {
    for reply in [Reply::Lost, Reply::WrongTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = prepare_clone(&state, id).await;
        assert_eq!(
            state
                .confirm_review(id, &op.id, true, false, true)
                .await
                .unwrap()
                .phase,
            Phase::Uncertain
        );
        state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        state
            .attach_task(id, op.id.clone(), f.upid.clone(), true)
            .await
            .unwrap();
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Cloned
        );
    }
}

#[tokio::test]
async fn changed_plan_and_unsafe_clone_topology_refuse_post() {
    for reply in [
        Reply::Accepted,
        Reply::UnsafeCloneTemplate,
        Reply::AutostartCloneTemplate,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = prepare_clone(&state, id).await;
        if matches!(reply, Reply::Accepted) {
            f.changed.store(true, Ordering::SeqCst);
        }
        assert!(state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    }
}

async fn cloned(state: &DirectProxmox, f: &Fixture) -> (u64, Operation) {
    let id = connect(state, f).await;
    let op = prepare_clone_packages(state, id, f.empty_packages, f.post_snapshot_requested).await;
    state
        .confirm_review(id, &op.id, true, false, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let op = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(op.phase, Phase::Cloned);
    (id, op)
}

#[tokio::test]
async fn cpu_memory_review_confirms_once_and_reads_exact_applied_values() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = cloned(&state, &f).await;
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let step = review.resources.as_ref().unwrap();
    assert_eq!(step.cpu, 4);
    assert_eq!(step.memory_mib, 8192);
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
    assert!(state
        .confirm_resources(id, &op.id, &step.id, false)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_resources(id, &op.id, &step.id, true),
        state.confirm_resources(id, &op.id, &step.id, true)
    );
    a.unwrap();
    b.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::ResourcesConfigured);
    assert_eq!(
        saved.resources.unwrap().phase,
        resources::ResourcePhase::Applied
    );
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn lost_cpu_memory_reply_is_reconciled_after_restart_without_put_replay() {
    let f = fixture(Reply::LostResources, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = cloned(&state, &f).await;
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let step = review.resources.as_ref().unwrap();
    let result = state
        .confirm_resources(id, &op.id, &step.id, true)
        .await
        .unwrap();
    assert_eq!(
        result.resources.unwrap().phase,
        resources::ResourcePhase::Uncertain
    );
    state
        .confirm_resources(id, &op.id, &step.id, true)
        .await
        .unwrap();
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
    drop(state);
    let restarted = DirectProxmox::with_journal(path);
    let id = connect(&restarted, &f).await;
    assert_eq!(
        restarted.read_action(id, &op.id).await.unwrap().phase,
        Phase::ResourcesConfigured
    );
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn cpu_memory_does_not_claim_success_for_unapplied_settings_or_resend() {
    let f = fixture(Reply::UnchangedResources, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = cloned(&state, &f).await;
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let step = review.resources.as_ref().unwrap();
    let result = state
        .confirm_resources(id, &op.id, &step.id, true)
        .await
        .unwrap();
    assert_eq!(result.phase, Phase::Cloned);
    assert_eq!(
        result.resources.unwrap().phase,
        resources::ResourcePhase::Uncertain
    );
    state
        .confirm_resources(id, &op.id, &step.id, true)
        .await
        .unwrap();
    assert!(state.prepare_resources(id, &op.id).await.is_err());
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn cpu_memory_refuses_pending_changes_and_changed_review_digest() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = cloned(&state, &f).await;
    f.pending_resources.store(true, Ordering::SeqCst);
    assert!(state.prepare_resources(id, &op.id).await.is_err());
    f.pending_resources.store(false, Ordering::SeqCst);
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_resources(id, &op.id, &review.resources.unwrap().id, true)
        .await
        .is_err());
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cpu_memory_reviews_expire_and_interrupted_markers_never_replay() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = cloned(&state, &f).await;
    state.prepare_resources(id, &op.id).await.unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let expired = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(
        expired.resources.unwrap().phase,
        resources::ResourcePhase::Cancelled
    );
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let step_id = review.resources.unwrap().id;
    // Simulate process death after committing the dispatch marker, before the PUT.
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut step = serde_json::to_value(saved.resources.as_ref().unwrap()).unwrap();
            step["phase"] = serde_json::json!("submitting");
            step["confirmed"] = serde_json::json!(true);
            saved.resources = Some(serde_json::from_value(step).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    let unknown = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(
        unknown.resources.unwrap().phase,
        resources::ResourcePhase::Uncertain
    );
    state
        .confirm_resources(id, &op.id, &step_id, true)
        .await
        .unwrap();
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
}

async fn resource_configured(state: &DirectProxmox, f: &Fixture) -> (u64, Operation) {
    let (id, op) = cloned(state, f).await;
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let result = state
        .confirm_resources(id, &op.id, &review.resources.unwrap().id, true)
        .await
        .unwrap();
    assert_eq!(result.phase, Phase::ResourcesConfigured);
    (id, result)
}

#[tokio::test]
async fn primary_disk_resize_is_single_submission_and_recovers_known_task_after_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = resource_configured(&state, &f).await;
    let review = state.prepare_disk(id, &op.id).await.unwrap();
    let value = serde_json::to_value(review).unwrap();
    let step = value["disk"]["id"].as_str().unwrap();
    assert_eq!(value["disk"]["sourceBytes"], 4 * 1024_u64.pow(3));
    assert_eq!(value["disk"]["targetBytes"], 40 * 1024_u64.pow(3));
    assert!(state.confirm_disk(id, &op.id, step, false).await.is_err());
    let (a, b) = tokio::join!(
        state.confirm_disk(id, &op.id, step, true),
        state.confirm_disk(id, &op.id, step, true)
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    let first = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(
        serde_json::to_value(first).unwrap()["disk"]["phase"],
        "running"
    );
    let result = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(result.phase, Phase::DiskConfigured);
    assert!(result.note.contains("filesystem"));
    assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn primary_disk_lost_reply_needs_matching_target_task_and_never_resizes_twice() {
    for reply in [Reply::LostDiskResponse, Reply::WrongDiskTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = resource_configured(&state, &f).await;
        let review = serde_json::to_value(state.prepare_disk(id, &op.id).await.unwrap()).unwrap();
        let step = review["disk"]["id"].as_str().unwrap().to_string();
        let submitted = state.confirm_disk(id, &op.id, &step, true).await.unwrap();
        assert_eq!(
            serde_json::to_value(submitted).unwrap()["disk"]["phase"],
            "uncertain"
        );
        state.confirm_disk(id, &op.id, &step, true).await.unwrap();
        assert_ne!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::DiskConfigured
        );
        assert!(state
            .attach_disk_task(id, op.id.clone(), step.clone(), f.upid.clone(), true)
            .await
            .is_err());
        assert!(state
            .attach_disk_task(
                id,
                op.id.clone(),
                step.clone(),
                f.resize_upid.clone(),
                false
            )
            .await
            .is_err());
        state
            .attach_disk_task(id, op.id.clone(), step, f.resize_upid.clone(), true)
            .await
            .unwrap();
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::DiskConfigured
        );
        assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn primary_disk_refuses_foreign_volume_shrink_and_changed_size() {
    for reply in [
        Reply::ForeignDiskVolume,
        Reply::OversizedDisk,
        Reply::Accepted,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = resource_configured(&state, &f).await;
        let result = state.prepare_disk(id, &op.id).await;
        if matches!(reply, Reply::Accepted) {
            let value = serde_json::to_value(result.unwrap()).unwrap();
            f.disk_size.store(8, Ordering::SeqCst);
            assert!(state
                .confirm_disk(id, &op.id, value["disk"]["id"].as_str().unwrap(), true)
                .await
                .is_err());
        } else {
            assert!(result.is_err());
        }
        assert_eq!(f.resize_puts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn primary_disk_already_sized_is_noop_and_task_ok_without_size_match_is_uncertain() {
    for reply in [Reply::AlreadySizedDisk, Reply::UnchangedDisk] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = resource_configured(&state, &f).await;
        let value = serde_json::to_value(state.prepare_disk(id, &op.id).await.unwrap()).unwrap();
        let step = value["disk"]["id"].as_str().unwrap();
        let result = state.confirm_disk(id, &op.id, step, true).await.unwrap();
        if matches!(reply, Reply::AlreadySizedDisk) {
            assert_eq!(result.phase, Phase::DiskConfigured);
            assert_eq!(f.resize_puts.load(Ordering::SeqCst), 0);
        } else {
            state.read_action(id, &op.id).await.unwrap();
            let result =
                serde_json::to_value(state.read_action(id, &op.id).await.unwrap()).unwrap();
            assert_eq!(result["disk"]["phase"], "uncertain");
            assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
        }
    }
}

async fn disk_configured(state: &DirectProxmox, f: &Fixture) -> (u64, Operation) {
    let (id, op) = resource_configured(state, f).await;
    let review = state.prepare_disk(id, &op.id).await.unwrap();
    let value = serde_json::to_value(review).unwrap();
    state
        .confirm_disk(id, &op.id, value["disk"]["id"].as_str().unwrap(), true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::DiskConfigured);
    (id, saved)
}

#[tokio::test]
async fn cloud_init_requires_both_consents_and_is_single_submission() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = disk_configured(&state, &f).await;
    let review = state.prepare_cloud_init(id, &op.id).await.unwrap();
    let step = review.cloud_init.unwrap();
    for (confirmed, default_user) in [(false, false), (true, false), (false, true)] {
        assert!(state
            .confirm_cloud_init(id, &op.id, &step.id, confirmed, default_user)
            .await
            .is_err());
    }
    let (a, b) = tokio::join!(
        state.confirm_cloud_init(id, &op.id, &step.id, true, true),
        state.confirm_cloud_init(id, &op.id, &step.id, true, true)
    );
    assert!(a.is_ok() && b.is_ok());
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert_eq!(
        saved.cloud_init.unwrap().phase,
        cloud_init::CloudInitPhase::Applied
    );
    assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    assert!(state.prepare_cloud_init(id, &op.id).await.is_err());
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::CloudInitConfigured
    );
}

#[tokio::test]
async fn cloud_init_lost_reply_and_mismatch_reconcile_without_replay() {
    for reply in [Reply::LostCloudInit, Reply::UnchangedCloudInit] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op) = disk_configured(&state, &f).await;
        let review = state.prepare_cloud_init(id, &op.id).await.unwrap();
        let step = review.cloud_init.unwrap();
        let result = state
            .confirm_cloud_init(id, &op.id, &step.id, true, true)
            .await
            .unwrap();
        assert_eq!(
            result.cloud_init.unwrap().phase,
            cloud_init::CloudInitPhase::Uncertain
        );
        drop(state);
        let state = DirectProxmox::with_journal(path);
        let id = connect(&state, &f).await;
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            saved.phase,
            if matches!(reply, Reply::LostCloudInit) {
                Phase::CloudInitConfigured
            } else {
                Phase::DiskConfigured
            }
        );
        state
            .confirm_cloud_init(id, &op.id, &step.id, true, true)
            .await
            .unwrap();
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn cloud_init_rejects_foreign_drive_extra_interface_and_changed_review() {
    for reply in [
        Reply::ForeignCloudInit,
        Reply::ExtraNetwork,
        Reply::Accepted,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = disk_configured(&state, &f).await;
        let review = state.prepare_cloud_init(id, &op.id).await;
        if matches!(reply, Reply::Accepted) {
            let step = review.unwrap().cloud_init.unwrap();
            f.changed.store(true, Ordering::SeqCst);
            assert!(state
                .confirm_cloud_init(id, &op.id, &step.id, true, true)
                .await
                .is_err());
        } else {
            assert!(review.is_err());
        }
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn cloud_init_reviews_cancel_on_restart_and_interrupted_dispatch_never_replays() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = disk_configured(&state, &f).await;
    state.prepare_cloud_init(id, &op.id).await.unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        state
            .read_action(id, &op.id)
            .await
            .unwrap()
            .cloud_init
            .unwrap()
            .phase,
        cloud_init::CloudInitPhase::Cancelled
    );
    let review = state.prepare_cloud_init(id, &op.id).await.unwrap();
    let step = review.cloud_init.unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.cloud_init.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting");
            value["confirmed"] = serde_json::json!(true);
            value["defaultUserConfirmed"] = serde_json::json!(true);
            saved.cloud_init = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        state
            .read_action(id, &op.id)
            .await
            .unwrap()
            .cloud_init
            .unwrap()
            .phase,
        cloud_init::CloudInitPhase::Uncertain
    );
    state
        .confirm_cloud_init(id, &op.id, &step.id, true, true)
        .await
        .unwrap();
    assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 0);
}

async fn cloud_configured(state: &DirectProxmox, f: &Fixture) -> (u64, Operation) {
    let (id, op) = disk_configured(state, f).await;
    let review = state.prepare_cloud_init(id, &op.id).await.unwrap();
    let saved = state
        .confirm_cloud_init(id, &op.id, &review.cloud_init.unwrap().id, true, true)
        .await
        .unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    (id, saved)
}

#[tokio::test]
async fn generated_seed_inspection_retains_only_fingerprints_and_survives_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = cloud_configured(&state, &f).await;
    let saved = state.inspect_cloud_init_seed(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    let value = serde_json::to_value(saved.cloud_init.unwrap().seed.unwrap()).unwrap();
    assert_eq!(value["configDigest"], "d".repeat(40));
    for key in ["userDataHash", "networkDataHash"] {
        assert_eq!(value[key].as_str().unwrap().len(), 64);
    }
    assert_eq!(
        value["networkDataHash"],
        "1a1249d1d2bae977ce8f90aa5e3063b571ae54a229932499e0a250864f006479"
    );
    assert!(value.get("userData").is_none());
    assert!(value.get("networkData").is_none());
    assert_eq!(f.seed_reads.load(Ordering::SeqCst), 2);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    let journal = std::fs::read_to_string(path.join("journal.json")).unwrap();
    assert!(!journal.contains("#cloud-config"));
    assert!(!journal.contains("preview comment"));
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        serde_json::to_value(
            state
                .read_action(id, &op.id)
                .await
                .unwrap()
                .cloud_init
                .unwrap()
                .seed
                .unwrap()
        )
        .unwrap(),
        value
    );
    assert_eq!(f.seed_reads.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn generated_seed_failure_clears_previous_result_without_leaking_content_or_writing_provider()
{
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = cloud_configured(&state, &f).await;
    assert!(state
        .inspect_cloud_init_seed(id, &op.id)
        .await
        .unwrap()
        .cloud_init
        .unwrap()
        .seed
        .is_some());
    f.bad_seed.store(true, Ordering::SeqCst);
    let saved = state.inspect_cloud_init_seed(id, &op.id).await.unwrap();
    assert!(saved.cloud_init.unwrap().seed.is_none());
    assert!(!saved.note.contains("fixture-secret"));
    assert!(!std::fs::read_to_string(path.join("journal.json"))
        .unwrap()
        .contains("fixture-secret"));
    assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn generated_seed_refuses_wrong_mac_changed_config_and_permission_failure() {
    for reply in [
        Reply::WrongSeedNetwork,
        Reply::ChangedDuringSeed,
        Reply::SeedForbidden,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = cloud_configured(&state, &f).await;
        let saved = state.inspect_cloud_init_seed(id, &op.id).await.unwrap();
        assert_eq!(saved.phase, Phase::CloudInitConfigured);
        assert!(saved.cloud_init.unwrap().seed.is_none());
        assert!(!saved.note.contains("fixture-secret"));
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn generated_seed_requires_configured_creation_and_current_connection() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = disk_configured(&state, &f).await;
    assert!(state.inspect_cloud_init_seed(id, &op.id).await.is_err());
    assert!(state.inspect_cloud_init_seed(id + 1, &op.id).await.is_err());
    assert_eq!(f.seed_reads.load(Ordering::SeqCst), 0);
}

fn regeneration_value(op: &Operation) -> serde_json::Value {
    serde_json::to_value(op).unwrap()["cloudInit"]["regeneration"].clone()
}
async fn regeneration_review(state: &DirectProxmox, f: &Fixture) -> (u64, Operation, String) {
    let (id, op) = cloud_configured(state, f).await;
    assert!(state.prepare_seed_regeneration(id, &op.id).await.is_err());
    state.inspect_cloud_init_seed(id, &op.id).await.unwrap();
    let review = state.prepare_seed_regeneration(id, &op.id).await.unwrap();
    let stage = regeneration_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    (id, review, stage)
}
#[tokio::test]
async fn seed_regeneration_requires_consent_and_dispatches_once_with_verified_acknowledgement() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = regeneration_review(&state, &f).await;
    assert!(state
        .confirm_seed_regeneration(id, &op.id, &stage, false)
        .await
        .is_err());
    assert!(state.inspect_cloud_init_seed(id, &op.id).await.is_err());
    let (a, b) = tokio::join!(
        state.confirm_seed_regeneration(id, &op.id, &stage, true),
        state.confirm_seed_regeneration(id, &op.id, &stage, true)
    );
    assert!(a.is_ok() && b.is_ok());
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert_eq!(regeneration_value(&saved)["phase"], "verified");
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
    assert!(state.prepare_seed_regeneration(id, &op.id).await.is_err());
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "verified"
    );
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn seed_regeneration_lost_or_unrecognized_reply_cannot_reconcile_from_previews_or_replay() {
    for reply in [Reply::LostRegeneration, Reply::UnexpectedRegeneration] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, stage) = regeneration_review(&state, &f).await;
        let saved = state
            .confirm_seed_regeneration(id, &op.id, &stage, true)
            .await
            .unwrap();
        assert_eq!(regeneration_value(&saved)["phase"], "uncertain");
        let reads = f.seed_reads.load(Ordering::SeqCst);
        assert_eq!(
            regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
            "uncertain"
        );
        assert!(state.inspect_cloud_init_seed(id, &op.id).await.is_err());
        drop(state);
        let state = DirectProxmox::with_journal(path);
        let id = connect(&state, &f).await;
        state
            .confirm_seed_regeneration(id, &op.id, &stage, true)
            .await
            .unwrap();
        assert_eq!(
            regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
            "uncertain"
        );
        assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.seed_reads.load(Ordering::SeqCst), reads);
    }
}
#[tokio::test]
async fn seed_regeneration_acknowledgement_survives_restart_and_allows_only_get_postcheck() {
    let f = fixture(Reply::BadRegeneratedSeed, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = regeneration_review(&state, &f).await;
    let saved = state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(regeneration_value(&saved)["phase"], "acknowledged");
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "acknowledged"
    );
    f.bad_seed.store(false, Ordering::SeqCst);
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "verified"
    );
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn seed_regeneration_cancel_changed_review_and_restart_markers_refuse_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = regeneration_review(&state, &f).await;
    state.cancel_seed_regeneration(id, &op.id, &stage).unwrap();
    assert_eq!(
        regeneration_value(
            &state
                .confirm_seed_regeneration(id, &op.id, &stage, true)
                .await
                .unwrap()
        )["phase"],
        "cancelled"
    );
    let review = state.prepare_seed_regeneration(id, &op.id).await.unwrap();
    let stage = regeneration_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_seed_regeneration(id, &op.id).await.unwrap();
    let stage = regeneration_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.cloud_init.as_ref().unwrap()).unwrap();
            value["regeneration"]["phase"] = serde_json::json!("submitting");
            value["regeneration"]["confirmed"] = serde_json::json!(true);
            saved.cloud_init = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain"
    );
    state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn seed_regeneration_refuses_changed_preview_hash_and_expired_review_without_put() {
    let f = fixture(Reply::ChangedSeedPreview, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, stage) = regeneration_review(&state, &f).await;
    f.bad_seed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .is_err());
    f.bad_seed.store(false, Ordering::SeqCst);
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.cloud_init.as_ref().unwrap()).unwrap();
            value["regeneration"]["expiresAt"] = serde_json::json!(now() - 1);
            saved.cloud_init = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    let saved = state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(regeneration_value(&saved)["phase"], "cancelled");
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 0);
}

fn first_start_value(op: &Operation) -> serde_json::Value {
    serde_json::to_value(op).unwrap()["firstStart"].clone()
}
async fn first_start_review(state: &DirectProxmox, f: &Fixture) -> (u64, Operation, String) {
    let (id, op, regen) = regeneration_review(state, f).await;
    assert!(state.prepare_first_start(id, &op.id).await.is_err());
    let saved = state
        .confirm_seed_regeneration(id, &op.id, &regen, true)
        .await
        .unwrap();
    assert_eq!(regeneration_value(&saved)["phase"], "verified");
    let review = state.prepare_first_start(id, &op.id).await.unwrap();
    let stage = first_start_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    (id, review, stage)
}
#[tokio::test]
async fn first_start_requires_consent_posts_once_and_recovers_known_task_after_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = first_start_review(&state, &f).await;
    assert!(state
        .confirm_first_start(id, &op.id, &stage, false)
        .await
        .is_err());
    assert!(state.inspect_cloud_init_seed(id, &op.id).await.is_err());
    let (a, b) = tokio::join!(
        state.confirm_first_start(id, &op.id, &stage, true),
        state.confirm_first_start(id, &op.id, &stage, true)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert_eq!(first_start_value(&saved)["phase"], "started");
    assert!(saved.note.contains("readiness remain unverified"));
    assert!(state.prepare_first_start(id, &op.id).await.is_err());
    state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn first_start_lost_reply_requires_matching_target_task_and_never_replays() {
    for reply in [Reply::LostFirstStart, Reply::WrongFirstStartTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, stage) = first_start_review(&state, &f).await;
        let saved = state
            .confirm_first_start(id, &op.id, &stage, true)
            .await
            .unwrap();
        assert_eq!(first_start_value(&saved)["phase"], "uncertain");
        assert!(state
            .attach_first_start_task(
                id,
                &op.id,
                &stage,
                f.first_start_upid.replace(":401:", ":201:"),
                true
            )
            .await
            .is_err());
        assert!(state
            .attach_first_start_task(
                id,
                &op.id,
                &stage,
                f.first_start_upid.replace("qmstart", "resize"),
                true
            )
            .await
            .is_err());
        assert!(state
            .attach_first_start_task(id, &op.id, &stage, f.first_start_upid.clone(), false)
            .await
            .is_err());
        state
            .confirm_first_start(id, &op.id, &stage, true)
            .await
            .unwrap();
        let mut fields = f
            .first_start_upid
            .split(':')
            .map(str::to_string)
            .collect::<Vec<_>>();
        fields[4] = format!("{:08X}", now().saturating_sub(3600));
        assert!(state
            .attach_first_start_task(id, &op.id, &stage, fields.join(":"), true)
            .await
            .is_err());
        state
            .attach_first_start_task(id, &op.id, &stage, f.first_start_upid.clone(), true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(first_start_value(&saved)["phase"], "started");
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn first_start_task_ok_requires_owned_unchanged_running_clone_and_no_pending_changes() {
    for reply in [
        Reply::StoppedAfterStart,
        Reply::ChangedAfterStart,
        Reply::ForeignAfterStart,
        Reply::FailedFirstStart,
        Reply::Accepted,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, stage) = first_start_review(&state, &f).await;
        state
            .confirm_first_start(id, &op.id, &stage, true)
            .await
            .unwrap();
        if matches!(reply, Reply::Accepted) {
            f.pending_resources.store(true, Ordering::SeqCst);
        }
        state.read_action(id, &op.id).await.unwrap();
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            first_start_value(&saved)["phase"],
            if matches!(reply, Reply::FailedFirstStart) {
                "failed"
            } else {
                "uncertain"
            }
        );
        assert!(!saved.note.contains("fixture-secret"));
        state
            .confirm_first_start(id, &op.id, &stage, true)
            .await
            .unwrap();
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn first_start_cancel_changed_review_and_interrupted_marker_never_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = first_start_review(&state, &f).await;
    state.cancel_first_start(id, &op.id, &stage).unwrap();
    state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 0);
    let review = state.prepare_first_start(id, &op.id).await.unwrap();
    let stage = first_start_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        first_start_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_first_start(id, &op.id).await.unwrap();
    let stage = first_start_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.first_start.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting");
            value["submittedAt"] = serde_json::json!(now());
            saved.first_start = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        first_start_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain"
    );
    state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn first_start_refuses_valid_but_changed_seed_preview_and_expired_review() {
    let f = fixture(Reply::ChangedSeedPreview, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, stage) = first_start_review(&state, &f).await;
    f.bad_seed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .is_err());
    f.bad_seed.store(false, Ordering::SeqCst);
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.first_start.as_ref().unwrap()).unwrap();
            value["expiresAt"] = serde_json::json!(now() - 1);
            saved.first_start = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        first_start_value(
            &state
                .confirm_first_start(id, &op.id, &stage, true)
                .await
                .unwrap()
        )["phase"],
        "cancelled"
    );
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 0);
}

async fn started_creation(state: &DirectProxmox, f: &Fixture) -> (u64, Operation) {
    let (id, op, stage) = first_start_review(state, f).await;
    state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(first_start_value(&saved)["phase"], "started");
    (id, saved)
}
#[tokio::test]
async fn guest_network_is_mac_bound_read_only_and_ssh_preparation_reobserves_without_trust() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = started_creation(&state, &f).await;
    let saved = state.read_guest_network(id, &op.id).await.unwrap();
    let network = first_start_value(&saved)["guestNetwork"].clone();
    assert_eq!(network["ipv4"], "192.0.2.41");
    assert_eq!(network["interface"], "ens18");
    assert_eq!(network["mac"], "02:00:00:00:04:01");
    let prepared =
        serde_json::to_value(state.prepare_guest_ssh(id, &op.id).await.unwrap()).unwrap();
    assert_eq!(prepared["target"]["host"], "192.0.2.41");
    assert_eq!(prepared["target"]["port"], 22);
    assert_eq!(
        prepared["target"]["username"],
        op.creation.as_ref().unwrap().guest_user()
    );
    assert!(prepared["target"].get("fingerprint").is_none());
    assert_eq!(f.network_reads.load(Ordering::SeqCst), 2);
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        first_start_value(&state.read_action(id, &op.id).await.unwrap())["guestNetwork"]["ipv4"],
        "192.0.2.41"
    );
    assert_eq!(f.network_reads.load(Ordering::SeqCst), 2);
}
#[tokio::test]
async fn guest_network_failure_invalidates_saved_address_and_refuses_ssh_handoff() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = started_creation(&state, &f).await;
    assert!(
        first_start_value(&state.read_guest_network(id, &op.id).await.unwrap())
            .get("guestNetwork")
            .is_some()
    );
    f.network_bad.store(true, Ordering::SeqCst);
    let saved = state.read_guest_network(id, &op.id).await.unwrap();
    assert!(first_start_value(&saved).get("guestNetwork").is_none());
    assert!(!saved.note.contains("fixture-secret"));
    assert!(state.prepare_guest_ssh(id, &op.id).await.is_err());
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn guest_network_refuses_wrong_mac_ambiguity_permission_config_change_and_paused_guest() {
    for reply in [
        Reply::GuestWrongMac,
        Reply::GuestDuplicateMac,
        Reply::GuestAmbiguousIpv4,
        Reply::GuestNetworkForbidden,
        Reply::ChangedDuringNetwork,
        Reply::GuestPaused,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = started_creation(&state, &f).await;
        let saved = state.read_guest_network(id, &op.id).await.unwrap();
        assert!(first_start_value(&saved).get("guestNetwork").is_none());
        assert!(!saved.note.contains("fixture-secret"));
        assert_eq!(saved.phase, Phase::CloudInitConfigured);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn guest_network_requires_verified_start_and_current_connection() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, _) = first_start_review(&state, &f).await;
    assert!(state.read_guest_network(id, &op.id).await.is_err());
    assert!(state.prepare_guest_ssh(id, &op.id).await.is_err());
    assert!(state.read_guest_network(id + 1, &op.id).await.is_err());
    assert_eq!(f.network_reads.load(Ordering::SeqCst), 0);
}

fn clean_cloud_report() -> serde_json::Value {
    let stage = serde_json::json!({"errors":[],"recoverable_errors":{},"start":1.0,"finished":2.0});
    serde_json::json!({"status":"done","extended_status":"done","errors":[],"recoverable_errors":{},"init-local":stage,"init":stage,"modules-config":stage,"modules-final":stage})
}
fn cloud_probe_value(op: &Operation) -> serde_json::Value {
    first_start_value(op)["cloudProbe"].clone()
}
async fn cloud_probe_review(state: &DirectProxmox, f: &Fixture) -> (u64, Operation, String) {
    let (id, op) = started_creation(state, f).await;
    let review = state.prepare_cloud_probe(id, &op.id).await.unwrap();
    let probe = cloud_probe_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    (id, review, probe)
}
#[tokio::test]
async fn cloud_probe_fixed_command_is_reviewed_once_and_pid_recovers_after_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, probe) = cloud_probe_review(&state, &f).await;
    assert!(state
        .confirm_cloud_probe(id, &op.id, &probe, false)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_cloud_probe(id, &op.id, &probe, true),
        state.confirm_cloud_probe(id, &op.id, &probe, true)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        cloud_probe_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "pending"
    );
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(cloud_probe_value(&saved)["phase"], "clean");
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert!(saved.note.contains("readiness remain unverified"));
    assert!(!std::fs::read_to_string(path.join("journal.json"))
        .unwrap()
        .contains("out-data"));
    assert!(state.prepare_cloud_probe(id, &op.id).await.is_err());
    assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn cloud_probe_lost_or_invalid_pid_is_uncertain_without_replay() {
    for reply in [Reply::LostCloudProbe, Reply::InvalidProbePid] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, probe) = cloud_probe_review(&state, &f).await;
        let saved = state
            .confirm_cloud_probe(id, &op.id, &probe, true)
            .await
            .unwrap();
        assert_eq!(cloud_probe_value(&saved)["phase"], "uncertain");
        state
            .confirm_cloud_probe(id, &op.id, &probe, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert!(state.prepare_cloud_probe(id, &op.id).await.is_err());
        assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
        assert_eq!(f.probe_reads.load(Ordering::SeqCst), 0);
    }
}
#[tokio::test]
async fn cloud_probe_dirty_truncated_and_not_finished_results_never_claim_clean() {
    for reply in [
        Reply::DirtyCloudProbe,
        Reply::TruncatedCloudProbe,
        Reply::WaitingCloudProbe,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, probe) = cloud_probe_review(&state, &f).await;
        state
            .confirm_cloud_probe(id, &op.id, &probe, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            cloud_probe_value(&saved)["phase"],
            if matches!(reply, Reply::WaitingCloudProbe) {
                "waiting_cloud_init"
            } else {
                "failed"
            }
        );
        assert!(!saved.note.contains("fixture-secret"));
        assert!(!std::fs::read_to_string(path.join("journal.json"))
            .unwrap()
            .contains("fixture-secret"));
        if matches!(reply, Reply::WaitingCloudProbe) {
            let next = state.prepare_cloud_probe(id, &op.id).await.unwrap();
            assert_ne!(cloud_probe_value(&next)["id"], probe);
            assert_eq!(cloud_probe_value(&next)["phase"], "review");
        } else {
            assert!(state.prepare_cloud_probe(id, &op.id).await.is_err());
        }
        assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn cloud_probe_deadline_expires_without_extending_or_reexecuting() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, probe) = cloud_probe_review(&state, &f).await;
    state
        .confirm_cloud_probe(id, &op.id, &probe, true)
        .await
        .unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let stage = saved.first_start.as_mut().unwrap();
            let mut value = serde_json::to_value(stage.cloud_probe.as_ref().unwrap()).unwrap();
            value["deadline"] = serde_json::json!(now() - 1);
            stage.cloud_probe = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        cloud_probe_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "timed_out"
    );
    assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
    assert_eq!(f.probe_reads.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn cloud_probe_cancel_review_restart_and_interrupted_dispatch_do_not_execute() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, probe) = cloud_probe_review(&state, &f).await;
    state.cancel_cloud_probe(id, &op.id, &probe).unwrap();
    state
        .confirm_cloud_probe(id, &op.id, &probe, true)
        .await
        .unwrap();
    state.prepare_cloud_probe(id, &op.id).await.unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        cloud_probe_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_cloud_probe(id, &op.id).await.unwrap();
    let probe = cloud_probe_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let stage = saved.first_start.as_mut().unwrap();
            let mut value = serde_json::to_value(stage.cloud_probe.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting");
            value["deadline"] = serde_json::json!(now() + 300);
            stage.cloud_probe = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        cloud_probe_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain"
    );
    state
        .confirm_cloud_probe(id, &op.id, &probe, true)
        .await
        .unwrap();
    assert_eq!(f.probe_execs.load(Ordering::SeqCst), 0);
}

fn packages_value(op: &Operation) -> serde_json::Value {
    serde_json::to_value(op).unwrap()["packages"].clone()
}
async fn package_review(state: &DirectProxmox, f: &Fixture) -> (u64, Operation, String) {
    let (id, op, probe) = cloud_probe_review(state, f).await;
    assert!(state.prepare_packages(id, &op.id).await.is_err());
    state
        .confirm_cloud_probe(id, &op.id, &probe, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let review = state.prepare_packages(id, &op.id).await.unwrap();
    let stage = packages_value(&review)["id"].as_str().unwrap().to_string();
    (id, review, stage)
}
#[tokio::test]
async fn packages_require_independent_verification_after_one_install_and_recover_both_pids() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = package_review(&state, &f).await;
    assert!(state
        .confirm_packages(id, &op.id, &stage, false, false)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_packages(id, &op.id, &stage, true, false),
        state.confirm_packages(id, &op.id, &stage, true, false)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(f.package_installs.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    state.read_action(id, &op.id).await.unwrap();
    let installed = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(packages_value(&installed)["phase"], "awaiting_verification");
    assert_eq!(f.package_verifications.load(Ordering::SeqCst), 0);
    assert!(state
        .confirm_packages(id, &op.id, &stage, false, true)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_packages(id, &op.id, &stage, true, true),
        state.confirm_packages(id, &op.id, &stage, true, true)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(f.package_verifications.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(packages_value(&saved)["phase"], "verified");
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert!(saved.note.contains("readiness remain unverified"));
    assert!(state.prepare_packages(id, &op.id).await.is_err());
    state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    state
        .confirm_packages(id, &op.id, &stage, true, true)
        .await
        .unwrap();
    assert_eq!(f.package_installs.load(Ordering::SeqCst), 1);
    assert_eq!(f.package_verifications.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn packages_lost_install_or_verification_pid_never_replay() {
    for reply in [Reply::LostPackageInstall, Reply::LostPackageVerify] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, stage) = package_review(&state, &f).await;
        let mut saved = state
            .confirm_packages(id, &op.id, &stage, true, false)
            .await
            .unwrap();
        if matches!(reply, Reply::LostPackageVerify) {
            state.read_action(id, &op.id).await.unwrap();
            state.read_action(id, &op.id).await.unwrap();
            saved = state
                .confirm_packages(id, &op.id, &stage, true, true)
                .await
                .unwrap();
        }
        assert_eq!(
            packages_value(&saved)["phase"],
            if matches!(reply, Reply::LostPackageInstall) {
                "uncertain_install"
            } else {
                "uncertain_verify"
            }
        );
        state
            .confirm_packages(id, &op.id, &stage, true, false)
            .await
            .unwrap();
        state
            .confirm_packages(id, &op.id, &stage, true, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert!(state.prepare_packages(id, &op.id).await.is_err());
        assert_eq!(f.package_installs.load(Ordering::SeqCst), 1);
        assert_eq!(
            f.package_verifications.load(Ordering::SeqCst),
            usize::from(matches!(reply, Reply::LostPackageVerify))
        );
    }
}
#[tokio::test]
async fn packages_reject_install_failure_and_exit_zero_without_verification_proof() {
    for reply in [Reply::FailedPackageInstall, Reply::WrongPackageVerification] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, stage) = package_review(&state, &f).await;
        state
            .confirm_packages(id, &op.id, &stage, true, false)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        let mut saved = state.read_action(id, &op.id).await.unwrap();
        if matches!(reply, Reply::WrongPackageVerification) {
            state
                .confirm_packages(id, &op.id, &stage, true, true)
                .await
                .unwrap();
            state.read_action(id, &op.id).await.unwrap();
            saved = state.read_action(id, &op.id).await.unwrap();
        }
        assert_eq!(packages_value(&saved)["phase"], "failed");
        assert!(!saved.note.contains("fixture-secret"));
        assert!(!std::fs::read_to_string(path.join("journal.json"))
            .unwrap()
            .contains("fixture-secret"));
        assert_eq!(f.package_installs.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn packages_empty_set_is_explicit_noop_with_no_package_process() {
    let f = fixture(Reply::EmptyPackages, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, stage) = package_review(&state, &f).await;
    assert_eq!(packages_value(&op)["declarations"], serde_json::json!([]));
    let saved = state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    assert_eq!(packages_value(&saved)["phase"], "no_packages");
    assert!(saved.note.contains("no guest package process"));
    assert_eq!(f.package_installs.load(Ordering::SeqCst), 0);
    assert_eq!(f.package_verifications.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn packages_cancel_changed_config_restart_and_deadline_refuse_execution() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = package_review(&state, &f).await;
    state.cancel_packages(id, &op.id, &stage).unwrap();
    state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    let review = state.prepare_packages(id, &op.id).await.unwrap();
    let stage = packages_value(&review)["id"].as_str().unwrap().to_string();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        packages_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_packages(id, &op.id).await.unwrap();
    let stage = packages_value(&review)["id"].as_str().unwrap().to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.packages.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting_install");
            value["confirmed"] = serde_json::json!(true);
            value["deadline"] = serde_json::json!(now() + 1200);
            saved.packages = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        packages_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain_install"
    );
    state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.packages.as_ref().unwrap()).unwrap();
            value["deadline"] = serde_json::json!(now() - 1);
            saved.packages = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        packages_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "timed_out"
    );
    assert_eq!(f.package_installs.load(Ordering::SeqCst), 0);
}

fn post_snapshot_value(op: &Operation) -> serde_json::Value {
    serde_json::to_value(op).unwrap()["postSnapshot"].clone()
}

fn workflow_value(op: &Operation) -> serde_json::Value {
    serde_json::to_value(op).unwrap()["workflow"].clone()
}

async fn retained_environment(state: &DirectProxmox, f: &Fixture) -> (u64, Operation, String) {
    let (id, op, flow, hash) = workflow_review(state, f).await;
    assert!(state.list_environments().unwrap().is_empty());
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    let saved = workflow_to_stop(state, id, &op, &flow).await;
    assert_eq!(saved.phase, Phase::Provisioned);
    let instance = saved.creation.as_ref().unwrap().instance_id.clone();
    (id, saved, instance)
}

fn deletion_case(f: &Fixture, case: DeletionCase) {
    *f.deletion_fixture.lock().unwrap() = DeletionFixture {
        active: true,
        case,
        ..Default::default()
    };
}

async fn deletion_execution_review(
    state: &DirectProxmox,
    f: &Fixture,
) -> (u64, Operation, String, deletion::execution::Consent) {
    let (id, op, instance) = retained_environment(state, f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    deletion_case(f, DeletionCase::Normal);
    let row =
        serde_json::to_value(state.prepare_deletion_review(id, &instance).await.unwrap()).unwrap();
    let consent = deletion::execution::Consent {
        review_id: row["deletion"]["id"].as_str().unwrap().into(),
        typed_vmid: 401,
        confirmed: true,
        data_loss_accepted: true,
        external_race_accepted: true,
    };
    (id, op, instance, consent)
}
fn local_start_intent(op: &Operation) -> Operation {
    let mut pending = op.clone();
    pending.id = uuid::Uuid::new_v4().to_string();
    pending.action = Action::Start;
    pending.phase = Phase::Review;
    pending.upid = None;
    pending.creation = None;
    pending.creation_confirmed = false;
    pending.resources = None;
    pending.disk = None;
    pending.cloud_init = None;
    pending.first_start = None;
    pending.packages = None;
    pending.post_snapshot = None;
    pending.provisioned = None;
    pending.workflow = None;
    pending.created_at = now();
    pending.expires_at = now() + 120;
    pending
}
#[tokio::test]
async fn retained_deletion_executes_once_restarts_and_retires_only_after_independent_absence() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, instance, consent) = deletion_execution_review(&state, &f).await;
    let before = serde_json::to_value(state.list_environments().unwrap()).unwrap()[0].clone();
    let (a, b) = tokio::join!(
        state.confirm_retained_deletion(id, &instance, consent.clone()),
        state.confirm_retained_deletion(id, &instance, consent.clone())
    );
    assert!(a.is_ok() || b.is_ok());
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    assert!(state.save_review(local_start_intent(&op)).is_err());
    assert!(state.prepare_environment_ssh(id, &instance).await.is_err());
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    let running =
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap();
    assert_eq!(running["deletionAttempt"]["phase"], "running");
    state.clear_history(id, true).unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let completed =
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap();
    assert_eq!(completed["deletionAttempt"]["phase"], "deleted");
    assert!(completed["deletionAttempt"]["retiredAt"].as_u64().unwrap() > 0);
    assert_eq!(completed["canonicalYaml"], before["canonicalYaml"]);
    assert_eq!(completed["provisioned"], before["provisioned"]);
    assert_eq!(
        serde_json::to_value(
            state
                .confirm_retained_deletion(id, &instance, consent)
                .await
                .unwrap()
        )
        .unwrap()["deletionAttempt"]["phase"],
        "deleted"
    );
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    assert!(state.save_review(local_start_intent(&op)).is_ok());
    drop(state);
    let offline = DirectProxmox::with_journal(path);
    assert_eq!(
        serde_json::to_value(offline.list_environments().unwrap()).unwrap()[0]["deletionAttempt"]
            ["phase"],
        "deleted"
    );
}
#[tokio::test]
async fn retained_deletion_lost_or_wrong_task_requires_scoped_attachment_without_replay() {
    for wrong in [false, true] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
        {
            let mut mode = f.deletion_fixture.lock().unwrap();
            mode.lost_reply = !wrong;
            mode.wrong_task = wrong;
        }
        let unknown = serde_json::to_value(
            state
                .confirm_retained_deletion(id, &instance, consent.clone())
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(unknown["deletionAttempt"]["phase"], "uncertain");
        assert!(unknown["deletionAttempt"]["upid"].is_null());
        let attempt = unknown["deletionAttempt"]["id"].as_str().unwrap();
        state
            .confirm_retained_deletion(id, &instance, consent)
            .await
            .unwrap();
        assert!(state
            .attach_retained_deletion(id, &instance, attempt, f.delete_upid.clone(), false)
            .await
            .is_err());
        assert!(state
            .attach_retained_deletion(
                id,
                &instance,
                attempt,
                f.delete_upid.replace(":401:", ":777:"),
                true
            )
            .await
            .is_err());
        let mut fields: Vec<_> = f.delete_upid.split(':').map(str::to_string).collect();
        fields[4] = format!("{:08X}", now() + 1000);
        assert!(state
            .attach_retained_deletion(id, &instance, attempt, fields.join(":"), true)
            .await
            .is_err());
        state
            .attach_retained_deletion(id, &instance, attempt, f.delete_upid.clone(), true)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap()["deletionAttempt"]["phase"],
            "deleted"
        );
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn retained_deletion_task_ok_does_not_hide_volumes_ownership_changes_or_absence_failures() {
    for case in 0..4 {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
        state
            .confirm_retained_deletion(id, &instance, consent)
            .await
            .unwrap();
        {
            let mut mode = f.deletion_fixture.lock().unwrap();
            match case {
                0 => mode.remaining_volume = true,
                1 => mode.missing_preserved = true,
                2 => mode.denied_visibility = true,
                _ => mode.refused_absence = true,
            }
        }
        state.read_retained_deletion(id, &instance).await.unwrap();
        let unknown =
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(unknown["deletionAttempt"]["phase"], "uncertain");
        assert!(unknown["deletionAttempt"]["retiredAt"].is_null());
        {
            let mut mode = f.deletion_fixture.lock().unwrap();
            mode.remaining_volume = false;
            mode.missing_preserved = false;
            mode.denied_visibility = false;
            mode.refused_absence = false;
        }
        let deleted =
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(deleted["deletionAttempt"]["phase"], "deleted");
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn retained_deletion_refuses_missing_consent_permissions_expired_or_changed_scope_before_dispatch(
) {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
    for kind in 0..4 {
        let mut invalid = consent.clone();
        match kind {
            0 => invalid.confirmed = false,
            1 => invalid.data_loss_accepted = false,
            2 => invalid.external_race_accepted = false,
            _ => invalid.typed_vmid = 999,
        }
        assert!(state
            .confirm_retained_deletion(id, &instance, invalid)
            .await
            .is_err());
    }
    f.deletion_fixture.lock().unwrap().denied_mutation = true;
    assert!(state
        .confirm_retained_deletion(id, &instance, consent.clone())
        .await
        .is_err());
    {
        let mut mode = f.deletion_fixture.lock().unwrap();
        mode.denied_mutation = false;
        mode.denied_visibility = true;
    }
    assert!(state
        .confirm_retained_deletion(id, &instance, consent.clone())
        .await
        .is_err());
    f.deletion_fixture.lock().unwrap().denied_visibility = false;
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_retained_deletion(id, &instance, consent.clone())
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    state
        .journal
        .access(|saved| {
            let record = &mut saved.environments[0];
            let mut review = serde_json::to_value(record.deletion.as_ref().unwrap()).unwrap();
            review["observedAt"] = serde_json::json!(now() - 121);
            review["expiresAt"] = serde_json::json!(now() - 1);
            record.deletion = Some(serde_json::from_value(review).unwrap());
            Ok(())
        })
        .unwrap();
    assert!(state
        .confirm_retained_deletion(id, &instance, consent)
        .await
        .is_err());
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
    assert!(
        serde_json::to_value(state.list_environments().unwrap()).unwrap()[0]["deletionAttempt"]
            .is_null()
    );
}
#[tokio::test]
async fn retained_deletion_interrupted_marker_and_failed_task_never_retry_or_erase_definition() {
    for interrupted in [true, false] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
        if interrupted {
            state.journal.access(|saved|{let record=&mut saved.environments[0];record.deletion_attempt=Some(serde_json::from_value(serde_json::json!({"id":uuid::Uuid::new_v4().to_string(),"review":record.deletion,"consent":consent,"phase":"submitting","submittedAt":now(),"upid":null,"retiredAt":null,"check":null,"note":"Interrupted before request"})).unwrap());Ok(())}).unwrap();
        } else {
            f.deletion_fixture.lock().unwrap().failed_task = true;
            state
                .confirm_retained_deletion(id, &instance, consent.clone())
                .await
                .unwrap();
        }
        drop(state);
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        state
            .confirm_retained_deletion(id, &instance, consent)
            .await
            .unwrap();
        state.read_retained_deletion(id, &instance).await.unwrap();
        let saved =
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(
            saved["deletionAttempt"]["phase"],
            if interrupted { "uncertain" } else { "failed" }
        );
        assert!(saved["canonicalYaml"]
            .as_str()
            .unwrap()
            .contains("kernel-lab"));
        assert!(!fs::read_to_string(path.join("journal.json"))
            .unwrap()
            .contains("fixture-secret"));
        assert_eq!(
            f.delete_requests.load(Ordering::SeqCst),
            usize::from(!interrupted)
        );
    }
}
#[tokio::test]
async fn deletion_review_is_get_only_complete_scope_and_survives_history_clear_schema_two_and_restart(
) {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, _, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    deletion_case(&f, DeletionCase::Normal);
    let before = serde_json::to_value(state.list_environments().unwrap()).unwrap()[0].clone();
    let reviewed =
        serde_json::to_value(state.prepare_deletion_review(id, &instance).await.unwrap()).unwrap();
    let review = &reviewed["deletion"];
    let scope = &review["scope"];
    assert_eq!(review["executionEnabled"], false);
    assert_eq!(scope["volumes"].as_array().unwrap().len(), 5);
    assert_eq!(scope["snapshots"], serde_json::json!(["before-work"]));
    assert_eq!(
        scope["preservedMedia"],
        serde_json::json!(["local:iso/debian.iso"])
    );
    assert!(scope["preservedOwnedVolumes"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!("local-lvm:vm-401-disk-orphan")));
    assert!(scope["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["ownerVerified"] == true));
    assert!(scope["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["effect"] == "fleecing_cleanup"));
    assert_eq!(scope["effects"]["purgeJobs"], false);
    assert_eq!(scope["effects"]["destroyUnreferencedDisks"], false);
    assert_eq!(scope["fingerprint"].as_str().unwrap().len(), 64);
    assert_eq!(reviewed["canonicalYaml"], before["canonicalYaml"]);
    assert_eq!(reviewed["provisioned"], before["provisioned"]);
    assert!(!serde_json::to_string(&reviewed)
        .unwrap()
        .contains("fixture-secret"));
    let second =
        serde_json::to_value(state.prepare_deletion_review(id, &instance).await.unwrap()).unwrap();
    assert_eq!(second["deletion"]["scope"], *scope);
    state.clear_history(id, true).unwrap();
    drop(state);
    let offline = DirectProxmox::with_journal(path.clone());
    assert_eq!(
        serde_json::to_value(offline.list_environments().unwrap()).unwrap()[0]["deletion"]["scope"],
        *scope
    );
    // Schema 2 completed records without review fields migrate to 3 without loss.
    let file = path.join("journal.json");
    let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    old["schema"] = serde_json::json!(2);
    old["environments"][0]
        .as_object_mut()
        .unwrap()
        .remove("deletion");
    fs::write(&file, serde_json::to_vec(&old).unwrap()).unwrap();
    let rows = serde_json::to_value(offline.list_environments().unwrap()).unwrap();
    assert_eq!(rows[0]["provisioned"], before["provisioned"]);
    assert!(rows[0]["deletion"].is_null());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(&file).unwrap()).unwrap()["schema"],
        4
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn deletion_review_refuses_unsafe_or_unstable_scopes_and_invalidates_old_review() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, _, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    for case in [
        DeletionCase::Protected,
        DeletionCase::MissingOwner,
        DeletionCase::ForeignOwner,
        DeletionCase::DuplicateInventory,
        DeletionCase::OversizedInventory,
        DeletionCase::Ha,
        DeletionCase::Replication,
        DeletionCase::MissingAudit,
        DeletionCase::RevokedAudit,
        DeletionCase::ManagementChanged,
        DeletionCase::ConfigChanged,
        DeletionCase::SnapshotOnlyDisk,
        DeletionCase::SnapshotForeign,
        DeletionCase::SnapshotIncomplete,
        DeletionCase::HostPath,
        DeletionCase::UnknownSpecial,
        DeletionCase::OversizedScope,
    ] {
        deletion_case(&f, DeletionCase::Normal);
        state.prepare_deletion_review(id, &instance).await.unwrap();
        deletion_case(&f, case);
        let error = state
            .prepare_deletion_review(id, &instance)
            .await
            .err()
            .expect("unsafe review succeeded");
        assert!(!error.contains("fixture-secret") && !error.contains("/dev/private-path"));
        let rows = serde_json::to_value(state.list_environments().unwrap()).unwrap();
        assert!(rows[0]["deletion"].is_null());
    }
    deletion_case(&f, DeletionCase::Normal);
    f.env_stopped.store(false, Ordering::SeqCst);
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    f.env_stopped.store(true, Ordering::SeqCst);
    f.env_foreign.store(true, Ordering::SeqCst);
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    f.env_foreign.store(false, Ordering::SeqCst);
    f.pending_resources.store(true, Ordering::SeqCst);
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    f.pending_resources.store(false, Ordering::SeqCst);
    f.env_forbidden.store(true, Ordering::SeqCst);
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn deletion_review_rejects_conflicting_local_actions_and_cross_server_or_instance_selectors()
{
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    deletion_case(&f, DeletionCase::Normal);
    let mut pending = op.clone();
    pending.id = uuid::Uuid::new_v4().to_string();
    pending.action = Action::Start;
    pending.phase = Phase::Review;
    pending.upid = None;
    pending.creation = None;
    pending.creation_confirmed = false;
    pending.resources = None;
    pending.disk = None;
    pending.cloud_init = None;
    pending.first_start = None;
    pending.packages = None;
    pending.post_snapshot = None;
    pending.provisioned = None;
    pending.workflow = None;
    pending.created_at = now();
    pending.expires_at = now() + 120;
    state.save_review(pending).unwrap();
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    assert_eq!(f.deletion_fixture.lock().unwrap().config_reads, 0);
    let other = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let other_id = connect(&state, &other).await;
    assert!(state
        .prepare_deletion_review(other_id, &instance)
        .await
        .is_err());
    assert!(state
        .prepare_deletion_review(other_id, &uuid::Uuid::new_v4().simple().to_string())
        .await
        .is_err());
    assert_eq!(other.posts.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn deletion_review_persisted_execution_flag_and_scope_cannot_be_widened() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, _, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    deletion_case(&f, DeletionCase::Normal);
    state.prepare_deletion_review(id, &instance).await.unwrap();
    let original = fs::read(path.join("journal.json")).unwrap();
    for field in ["executionEnabled", "purgeJobs", "destroyUnreferencedDisks"] {
        let result = state.journal.access(|saved| {
            let record = &mut saved.environments[0];
            let mut review = serde_json::to_value(record.deletion.as_ref().unwrap()).unwrap();
            if field == "executionEnabled" {
                review[field] = serde_json::json!(true);
            } else {
                review["scope"]["effects"][field] = serde_json::json!(true);
            }
            record.deletion = Some(serde_json::from_value(review).unwrap());
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(path.join("journal.json")).unwrap(), original);
    }
}
#[tokio::test]
async fn environment_registry_survives_history_clear_restart_and_later_address_failure() {
    for reply in [Reply::Accepted, Reply::RequestedPostSnapshot] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, instance) = retained_environment(&state, &f).await;
        // A later mutable address read must not conflict with immutable capture.
        state.read_guest_network(id, &op.id).await.unwrap();
        f.network_bad.store(true, Ordering::SeqCst);
        state.read_guest_network(id, &op.id).await.unwrap();
        f.network_bad.store(false, Ordering::SeqCst);
        let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
        assert_eq!(before[0]["instanceId"], instance);
        assert_eq!(before[0]["provisioned"]["network"]["ipv4"], "192.0.2.41");
        assert!(before[0]["canonicalYaml"]
            .as_str()
            .unwrap()
            .contains("kernel-lab"));
        assert!(before[0].get("source").is_none());
        assert!(state.clear_history(id, false).is_err());
        state.clear_history(id, true).unwrap();
        assert!(state.journal.read(&op.endpoint, &op.id).is_err());
        assert_eq!(
            serde_json::to_value(state.list_environments().unwrap()).unwrap(),
            before
        );
        let target =
            serde_json::to_value(state.prepare_environment_ssh(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(target["target"]["host"], "192.0.2.41");
        assert_eq!(target["target"]["username"], "debian");
        assert!(target["target"].get("fingerprint").is_none());
        drop(state);
        let offline = DirectProxmox::with_journal(path);
        assert_eq!(
            serde_json::to_value(offline.list_environments().unwrap()).unwrap(),
            before
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn environment_registry_migrates_schema_one_before_clearing_operations_and_refuses_corruption(
) {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let file = path.join("journal.json");
    let state = DirectProxmox::with_journal(path.clone());
    let (_, op, _) = retained_environment(&state, &f).await;
    drop(state);
    let mut legacy: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    legacy["schema"] = serde_json::json!(1);
    legacy.as_object_mut().unwrap().remove("environments");
    fs::write(&file, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state.clear_history(id, true).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["schema"], 4);
    assert_eq!(saved["operations"], serde_json::json!([]));
    assert_eq!(saved["environments"].as_array().unwrap().len(), 1);
    assert_eq!(saved["environments"][0]["source"]["id"], op.id);
    assert!(saved["environments"][0]["source"].get("workflow").is_none());
    let mut damaged = saved.clone();
    damaged["environments"][0]["source"]["creation"]["canonicalYaml"] = serde_json::json!("broken");
    let bytes = serde_json::to_vec(&damaged).unwrap();
    fs::write(&file, &bytes).unwrap();
    assert!(state.list_environments().is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    damaged = saved;
    damaged["schema"] = serde_json::json!(99);
    let bytes = serde_json::to_vec(&damaged).unwrap();
    fs::write(&file, &bytes).unwrap();
    assert!(state.list_environments().is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
}
#[tokio::test]
async fn environment_registry_observes_identity_not_vmid_and_keeps_failures_separate_from_proof() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, _, instance) = retained_environment(&state, &f).await;
    state.clear_history(id, true).unwrap();
    let original =
        serde_json::to_value(state.list_environments().unwrap()).unwrap()[0]["provisioned"].clone();
    let observed = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(observed["observation"]["kind"], "owned");
    assert_eq!(observed["observation"]["power"], "running");
    assert_eq!(observed["observation"]["configurationChanged"], false);
    f.changed.store(true, Ordering::SeqCst);
    let changed = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(changed["observation"]["configurationChanged"], true);
    assert!(state.prepare_environment_ssh(id, &instance).await.is_err());
    f.changed.store(false, Ordering::SeqCst);
    f.env_stopped.store(true, Ordering::SeqCst);
    let stopped = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(stopped["observation"]["power"], "stopped");
    assert!(state.prepare_environment_ssh(id, &instance).await.is_err());
    f.env_stopped.store(false, Ordering::SeqCst);
    f.env_foreign.store(true, Ordering::SeqCst);
    let foreign = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(foreign["observation"]["kind"], "identity_mismatch");
    assert!(foreign["observation"]["power"].is_null());
    assert!(state.prepare_environment_ssh(id, &instance).await.is_err());
    f.env_foreign.store(false, Ordering::SeqCst);
    f.env_visible.store(false, Ordering::SeqCst);
    let missing = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(missing["observation"]["kind"], "not_visible");
    f.env_visible.store(true, Ordering::SeqCst);
    f.env_forbidden.store(true, Ordering::SeqCst);
    let failed = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(failed["observation"]["kind"], "unavailable");
    assert!(failed["observation"]["power"].is_null());
    assert_eq!(failed["provisioned"], original);
    assert!(!fs::read_to_string(path.join("journal.json"))
        .unwrap()
        .contains("fixture-secret"));
    assert!(state
        .observe_retained_environment(id, &uuid::Uuid::new_v4().simple().to_string())
        .await
        .is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn environment_registry_conflicts_and_wrong_server_do_not_replace_retained_identity() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (_, op, instance) = retained_environment(&state, &f).await;
    let bytes = fs::read(path.join("journal.json")).unwrap();
    let mut conflicting = op.clone();
    conflicting.id = uuid::Uuid::new_v4().to_string();
    assert!(conflicting.validate());
    assert!(state
        .journal
        .edit(|ops| {
            ops.push(conflicting);
            Ok(())
        })
        .is_err());
    assert_eq!(fs::read(path.join("journal.json")).unwrap(), bytes);
    let other = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let other_id = connect(&state, &other).await;
    assert!(state
        .observe_retained_environment(other_id, &instance)
        .await
        .is_err());
    assert!(state
        .prepare_environment_ssh(other_id, &instance)
        .await
        .is_err());
    assert_eq!(state.list_environments().unwrap().len(), 1);
    assert_eq!(other.posts.load(Ordering::SeqCst), 0);
}
async fn workflow_review(state: &DirectProxmox, f: &Fixture) -> (u64, Operation, String, String) {
    let id = connect(state, f).await;
    let op = prepare_clone_packages(state, id, f.empty_packages, f.post_snapshot_requested).await;
    let op = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&op);
    (
        id,
        op,
        flow["id"].as_str().unwrap().into(),
        flow["effectsHash"].as_str().unwrap().into(),
    )
}
async fn workflow_to_stop(state: &DirectProxmox, id: u64, op: &Operation, flow: &str) -> Operation {
    let mut op = op.clone();
    for _ in 0..150 {
        op = state.advance_workflow(id, &op.id, flow).await.unwrap();
        if workflow_value(&op)["phase"] != "active" {
            return op;
        }
    }
    panic!("workflow did not stop: {}", workflow_value(&op));
}
#[tokio::test]
async fn workflow_full_approval_drives_all_stages_once_with_optional_snapshot_and_packages() {
    for reply in [
        Reply::Accepted,
        Reply::RequestedPostSnapshot,
        Reply::EmptyPackages,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, flow, hash) = workflow_review(&state, &f).await;
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert_eq!(workflow_value(&op)["effects"]["target"]["vmid"], 401);
        assert_eq!(workflow_value(&op)["effects"]["cpu"], 4);
        assert_eq!(workflow_value(&op)["effects"]["memoryMiB"], 8192);
        assert_eq!(workflow_value(&op)["effects"]["diskGiB"], 40);
        assert_eq!(workflow_value(&op)["effects"]["maxCloudInitChecks"], 30);
        let mut forged = serde_json::to_value(&op).unwrap();
        forged["workflow"]["effects"]["cpu"] = serde_json::json!(99);
        assert!(!serde_json::from_value::<Operation>(forged)
            .unwrap()
            .validate());
        assert!(state
            .approve_workflow(id, &op.id, &flow, &hash, false, true)
            .is_err());
        assert!(state
            .approve_workflow(id, &op.id, &flow, &hash, true, false)
            .is_err());
        assert!(state
            .approve_workflow(id, &op.id, &flow, "wrong", true, true)
            .is_err());
        assert_eq!(
            workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
            "review"
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        state
            .approve_workflow(id, &op.id, &flow, &hash, true, true)
            .unwrap();
        let (a, b) = tokio::join!(
            state.advance_workflow(id, &op.id, &flow),
            state.advance_workflow(id, &op.id, &flow)
        );
        assert!(a.is_ok() || b.is_ok());
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        let completed = workflow_to_stop(&state, id, &op, &flow).await;
        assert_eq!(
            completed.phase,
            Phase::Provisioned,
            "{}",
            workflow_value(&completed)
        );
        assert_eq!(workflow_value(&completed)["phase"], "complete");
        assert!(completed.validate());
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
        assert_eq!(
            f.package_installs.load(Ordering::SeqCst),
            usize::from(!f.empty_packages)
        );
        assert_eq!(
            f.package_verifications.load(Ordering::SeqCst),
            usize::from(!f.empty_packages)
        );
        assert_eq!(
            f.post_snapshot_posts.load(Ordering::SeqCst),
            usize::from(f.post_snapshot_requested)
        );
        state.advance_workflow(id, &op.id, &flow).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn workflow_pauses_on_restart_reconnect_and_expiry_then_resumes_without_cloning_again() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, flow, hash) = workflow_review(&state, &f).await;
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    state.advance_workflow(id, &op.id, &flow).await.unwrap();
    assert!(state.pause_workflow(id, &op.id, "wrong-workflow").is_err());
    state.pause_workflow(id, &op.id, &flow).unwrap();
    assert_eq!(
        workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
        "paused"
    );
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
        "paused"
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    let new_connection = connect(&state, &f).await;
    assert_eq!(
        workflow_value(
            &state
                .advance_workflow(new_connection, &op.id, &flow)
                .await
                .unwrap()
        )["phase"],
        "paused"
    );
    let id = new_connection;
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|o| o.id == op.id).unwrap();
            let mut value = workflow_value(saved);
            value["runDeadline"] = serde_json::json!(now() - 1);
            saved.workflow = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
        "paused"
    );
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    assert_eq!(
        workflow_to_stop(&state, id, &op, &flow).await.phase,
        Phase::Provisioned
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn workflow_uncertain_mutations_stop_without_replay_or_skipping_stages() {
    for reply in [
        Reply::Lost,
        Reply::LostRegeneration,
        Reply::LostFirstStart,
        Reply::LostPackageInstall,
        Reply::LostPackageVerify,
        Reply::LostPostSnapshot,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, flow, hash) = workflow_review(&state, &f).await;
        state
            .approve_workflow(id, &op.id, &flow, &hash, true, true)
            .unwrap();
        let stopped = workflow_to_stop(&state, id, &op, &flow).await;
        assert_eq!(workflow_value(&stopped)["phase"], "blocked");
        assert_ne!(stopped.phase, Phase::Provisioned);
        assert!(state.prepare_workflow(id, &op.id).is_err());
        state.advance_workflow(id, &op.id, &flow).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert!(f.regeneration_puts.load(Ordering::SeqCst) <= 1);
        assert!(f.first_start_posts.load(Ordering::SeqCst) <= 1);
        assert!(f.package_installs.load(Ordering::SeqCst) <= 1);
        assert!(f.package_verifications.load(Ordering::SeqCst) <= 1);
        assert!(f.post_snapshot_posts.load(Ordering::SeqCst) <= 1);
    }
}

#[tokio::test]
async fn workflow_cloud_init_rechecks_are_bounded_and_network_wait_sends_no_process() {
    for waiting_report in [true, false] {
        let f = fixture(
            if waiting_report {
                Reply::WaitingCloudProbe
            } else {
                Reply::Accepted
            },
            MachineKind::Qemu,
            Action::Create,
        )
        .await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, flow, hash) = workflow_review(&state, &f).await;
        state
            .approve_workflow(id, &op.id, &flow, &hash, true, true)
            .unwrap();
        if waiting_report {
            let stopped = workflow_to_stop(&state, id, &op, &flow).await;
            assert_eq!(workflow_value(&stopped)["phase"], "blocked");
            assert_eq!(f.probe_execs.load(Ordering::SeqCst), 30);
        } else {
            for _ in 0..50 {
                let saved = state.advance_workflow(id, &op.id, &flow).await.unwrap();
                if workflow_value(&saved)["step"] == "prepare_cloud_check" {
                    break;
                }
            }
            f.network_bad.store(true, Ordering::SeqCst);
            let saved = state.advance_workflow(id, &op.id, &flow).await.unwrap();
            assert_eq!(workflow_value(&saved)["phase"], "active");
            assert_eq!(workflow_value(&saved)["step"], "prepare_cloud_check");
            assert_eq!(f.probe_execs.load(Ordering::SeqCst), 0);
            state
                .journal
                .edit(|ops| {
                    let saved = ops.iter_mut().find(|o| o.id == op.id).unwrap();
                    let mut value = workflow_value(saved);
                    value["guestDeadline"] = serde_json::json!(now() - 1);
                    saved.workflow = Some(serde_json::from_value(value).unwrap());
                    Ok(())
                })
                .unwrap();
            assert_eq!(
                workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
                "blocked"
            );
            assert_eq!(f.probe_execs.load(Ordering::SeqCst), 0);
        }
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.package_installs.load(Ordering::SeqCst), 0);
    }
}
#[tokio::test]
async fn workflow_interrupted_dispatch_claim_recovers_paused_and_never_resends_clone() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, flow, hash) = workflow_review(&state, &f).await;
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|o| o.id == op.id).unwrap();
            saved.phase = Phase::Submitting;
            saved.creation_confirmed = true;
            let mut value = workflow_value(saved);
            value["busy"] = serde_json::json!(uuid::Uuid::new_v4().to_string());
            saved.workflow = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    let saved = state.advance_workflow(id, &op.id, &flow).await.unwrap();
    assert_eq!(saved.phase, Phase::Uncertain);
    assert_eq!(workflow_value(&saved)["phase"], "paused");
    assert!(workflow_value(&saved)["busy"].is_null());
    assert!(state.prepare_workflow(id, &op.id).is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn workflow_expired_review_and_changed_connection_cannot_grant_execution() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, flow, hash) = workflow_review(&state, &f).await;
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|o| o.id == op.id).unwrap();
            let mut value = workflow_value(saved);
            value["reviewExpiresAt"] = serde_json::json!(now() - 1);
            saved.workflow = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    let saved = state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    assert_eq!(workflow_value(&saved)["phase"], "paused");
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    let new_id = connect(&state, &f).await;
    let saved = state
        .approve_workflow(new_id, &op.id, &flow, &hash, true, true)
        .unwrap();
    assert_eq!(workflow_value(&saved)["phase"], "paused");
    state.advance_workflow(new_id, &op.id, &flow).await.unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn provisioned_requires_final_gate_retains_identity_and_recovers_without_replay() {
    for reply in [
        Reply::Accepted,
        Reply::RequestedPostSnapshot,
        Reply::EmptyPackages,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op) = if f.empty_packages {
            let (id, op, stage) = package_review(&state, &f).await;
            (
                id,
                state
                    .confirm_packages(id, &op.id, &stage, true, false)
                    .await
                    .unwrap(),
            )
        } else {
            packages_verified(&state, &f).await
        };
        let previous_network_reads = f.network_reads.load(Ordering::SeqCst);
        assert!(state.finish_provisioning(id, &op.id).await.is_err());
        assert_eq!(
            f.network_reads.load(Ordering::SeqCst),
            previous_network_reads
        );
        let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
        if f.post_snapshot_requested {
            assert!(state.finish_provisioning(id, &op.id).await.is_err());
            let stage = post_snapshot_value(&review)["id"]
                .as_str()
                .unwrap()
                .to_string();
            state
                .confirm_post_snapshot(id, &op.id, &stage, true)
                .await
                .unwrap();
            assert!(state.finish_provisioning(id, &op.id).await.is_err());
            state.read_action(id, &op.id).await.unwrap();
            state.read_action(id, &op.id).await.unwrap();
        }
        let completed = state.finish_provisioning(id, &op.id).await.unwrap();
        assert_eq!(completed.phase, Phase::Provisioned);
        assert!(completed.phase.terminal());
        assert!(completed.validate());
        let value = serde_json::to_value(&completed).unwrap();
        assert_eq!(value["provisioned"]["network"]["ipv4"], "192.0.2.41");
        assert_eq!(
            value["creation"],
            serde_json::to_value(&op).unwrap()["creation"]
        );
        assert_eq!(
            f.network_reads.load(Ordering::SeqCst),
            previous_network_reads + 1
        );
        let mut invalid = completed.clone();
        invalid.provisioned = None;
        assert!(!invalid.validate());
        invalid = completed.clone();
        invalid.phase = Phase::CloudInitConfigured;
        assert!(!invalid.validate());
        invalid = completed.clone();
        invalid.upid = None;
        assert!(!invalid.validate());
        invalid = completed.clone();
        invalid.packages = None;
        assert!(!invalid.validate());
        let mut forged = value.clone();
        forged["provisioned"]["network"]["mac"] = serde_json::json!("02:00:00:00:99:99");
        assert!(!serde_json::from_value::<Operation>(forged)
            .unwrap()
            .validate());
        drop(state);
        let state = DirectProxmox::with_journal(path);
        let id = connect(&state, &f).await;
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(saved.phase, Phase::Provisioned);
        assert_eq!(
            serde_json::to_value(&saved).unwrap()["provisioned"],
            value["provisioned"]
        );
        state.finish_provisioning(id, &op.id).await.unwrap();
        assert_eq!(
            f.network_reads.load(Ordering::SeqCst),
            previous_network_reads + 1
        );
        // A later failed address refresh must not erase the historical completion.
        f.network_bad.store(true, Ordering::SeqCst);
        let saved = state.read_guest_network(id, &op.id).await.unwrap();
        assert_eq!(saved.phase, Phase::Provisioned);
        assert!(saved.validate());
        assert_eq!(
            serde_json::to_value(&saved).unwrap()["provisioned"],
            value["provisioned"]
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
        assert_eq!(
            f.package_installs.load(Ordering::SeqCst),
            usize::from(!f.empty_packages)
        );
        assert_eq!(
            f.package_verifications.load(Ordering::SeqCst),
            usize::from(!f.empty_packages)
        );
        assert_eq!(
            f.post_snapshot_posts.load(Ordering::SeqCst),
            usize::from(f.post_snapshot_requested)
        );
    }
}

#[tokio::test]
async fn provisioned_refuses_missing_ambiguous_foreign_or_changed_network_evidence() {
    for reply in [
        Reply::GuestWrongMac,
        Reply::GuestDuplicateMac,
        Reply::GuestAmbiguousIpv4,
        Reply::GuestNetworkForbidden,
        Reply::ChangedDuringNetwork,
        Reply::Accepted,
    ] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = packages_verified(&state, &f).await;
        state.prepare_post_snapshot(id, &op.id).await.unwrap();
        *f.network_reply.lock().unwrap() = Some(reply);
        if matches!(reply, Reply::Accepted) {
            f.changed.store(true, Ordering::SeqCst);
        }
        let error = state.finish_provisioning(id, &op.id).await.unwrap_err();
        assert!(!error.contains("fixture-secret"));
        let saved = state.journal.read(&op.endpoint, &op.id).unwrap();
        assert_eq!(saved.phase, Phase::CloudInitConfigured);
        assert!(saved.provisioned.is_none());
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn provisioned_failed_requested_snapshot_cannot_be_bypassed() {
    let f = fixture(Reply::FailedPostSnapshot, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = packages_verified(&state, &f).await;
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .confirm_post_snapshot(id, &op.id, &stage, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let failed = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(post_snapshot_value(&failed)["phase"], "failed");
    let reads = f.network_reads.load(Ordering::SeqCst);
    assert!(state.finish_provisioning(id, &op.id).await.is_err());
    assert_eq!(f.network_reads.load(Ordering::SeqCst), reads);
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
}
async fn packages_verified(state: &DirectProxmox, f: &Fixture) -> (u64, Operation) {
    let (id, op, stage) = package_review(state, f).await;
    state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    state
        .confirm_packages(id, &op.id, &stage, true, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(packages_value(&saved)["phase"], "verified");
    (id, saved)
}
#[tokio::test]
async fn post_snapshot_unrequested_definition_records_no_snapshot_or_task() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = packages_verified(&state, &f).await;
    let saved = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    assert_eq!(post_snapshot_value(&saved)["phase"], "not_requested");
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn post_snapshot_confirms_once_checks_parent_only_change_and_recovers_new_digest_after_restart(
) {
    let f = fixture(
        Reply::RequestedPostSnapshot,
        MachineKind::Qemu,
        Action::Create,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = packages_verified(&state, &f).await;
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(state
        .confirm_post_snapshot(id, &op.id, &stage, false)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_post_snapshot(id, &op.id, &stage, true),
        state.confirm_post_snapshot(id, &op.id, &stage, true)
    );
    assert!(a.is_ok() || b.is_ok());
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(post_snapshot_value(&saved)["phase"], "verified");
    assert_eq!(post_snapshot_value(&saved)["afterDigest"], "f".repeat(40));
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    let network = state.read_guest_network(id, &op.id).await.unwrap();
    assert_eq!(
        first_start_value(&network)["guestNetwork"]["ipv4"],
        "192.0.2.41"
    );
    assert!(state.prepare_post_snapshot(id, &op.id).await.is_err());
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn post_snapshot_lost_or_wrong_task_needs_target_time_consent_without_replay() {
    for reply in [Reply::LostPostSnapshot, Reply::WrongPostSnapshotTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = packages_verified(&state, &f).await;
        let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
        let stage = post_snapshot_value(&review)["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            post_snapshot_value(
                &state
                    .confirm_post_snapshot(id, &op.id, &stage, true)
                    .await
                    .unwrap()
            )["phase"],
            "uncertain"
        );
        assert!(state
            .attach_post_snapshot_task(
                id,
                &op.id,
                &stage,
                f.post_snapshot_upid.replace(":401:", ":201:"),
                true
            )
            .await
            .is_err());
        assert!(state
            .attach_post_snapshot_task(id, &op.id, &stage, f.post_snapshot_upid.clone(), false)
            .await
            .is_err());
        state
            .confirm_post_snapshot(id, &op.id, &stage, true)
            .await
            .unwrap();
        let mut fields = f
            .post_snapshot_upid
            .split(':')
            .map(str::to_string)
            .collect::<Vec<_>>();
        fields[4] = format!("{:08X}", now().saturating_sub(3600));
        assert!(state
            .attach_post_snapshot_task(id, &op.id, &stage, fields.join(":"), true)
            .await
            .is_err());
        state
            .attach_post_snapshot_task(id, &op.id, &stage, f.post_snapshot_upid.clone(), true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            post_snapshot_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
            "verified"
        );
        assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn post_snapshot_task_ok_rejects_missing_ram_incomplete_or_changed_configuration() {
    for reply in [
        Reply::MissingPostSnapshot,
        Reply::RamPostSnapshot,
        Reply::IncompletePostSnapshot,
        Reply::ChangedPostSnapshotConfig,
        Reply::FailedPostSnapshot,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = packages_verified(&state, &f).await;
        let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
        let stage = post_snapshot_value(&review)["id"]
            .as_str()
            .unwrap()
            .to_string();
        state
            .confirm_post_snapshot(id, &op.id, &stage, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            post_snapshot_value(&saved)["phase"],
            if matches!(reply, Reply::FailedPostSnapshot) {
                "failed"
            } else {
                "uncertain"
            }
        );
        assert!(post_snapshot_value(&saved)["afterDigest"].is_null());
        assert!(!saved.note.contains("fixture-secret"));
        assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
    }
}
#[tokio::test]
async fn post_snapshot_reviews_cancel_and_interrupted_dispatch_never_replays() {
    let f = fixture(
        Reply::RequestedPostSnapshot,
        MachineKind::Qemu,
        Action::Create,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = packages_verified(&state, &f).await;
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state.cancel_post_snapshot(id, &op.id, &stage).unwrap();
    state
        .confirm_post_snapshot(id, &op.id, &stage, true)
        .await
        .unwrap();
    state.prepare_post_snapshot(id, &op.id).await.unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        post_snapshot_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.post_snapshot.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting");
            value["confirmed"] = serde_json::json!(true);
            saved.post_snapshot = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        post_snapshot_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain"
    );
    state
        .confirm_post_snapshot(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn post_snapshot_requires_finished_packages_and_refuses_changed_or_expired_review() {
    let f = fixture(
        Reply::RequestedPostSnapshot,
        MachineKind::Qemu,
        Action::Create,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, packages) = package_review(&state, &f).await;
    assert!(state.prepare_post_snapshot(id, &op.id).await.is_err());
    state
        .confirm_packages(id, &op.id, &packages, true, false)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    assert!(state.prepare_post_snapshot(id, &op.id).await.is_err());
    state
        .confirm_packages(id, &op.id, &packages, true, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_post_snapshot(id, &op.id, &stage, true)
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.post_snapshot.as_ref().unwrap()).unwrap();
            value["expiresAt"] = serde_json::json!(now() - 1);
            saved.post_snapshot = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        post_snapshot_value(
            &state
                .confirm_post_snapshot(id, &op.id, &stage, true)
                .await
                .unwrap()
        )["phase"],
        "cancelled"
    );
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 0);
}
