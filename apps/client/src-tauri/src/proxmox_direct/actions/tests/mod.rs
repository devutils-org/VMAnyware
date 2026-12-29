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
    VirtualSerialSocket,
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
    SerialHost,
    SerialExtra,
    SerialMalformed,
    SnapshotSerialHost,
}
#[derive(Default)]
struct DeletionFixture {
    denied_mutation: bool,
    denied_visibility: bool,
    lost_reply: bool,
    wrong_task: bool,
    failed_task: bool,
    task_running: bool,
    task_unavailable: bool,
    wrong_task_status: bool,
    missing_task_exit: bool,
    task_outcome_changes: bool,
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
    template_agent: Arc<std::sync::Mutex<serde_json::Value>>,
    template_network: Arc<std::sync::Mutex<Option<serde_json::Value>>>,
    bridge_network: Arc<std::sync::Mutex<serde_json::Value>>,
    expected_vlan: Arc<std::sync::Mutex<Option<u16>>>,
    template_firmware: Arc<std::sync::Mutex<Option<serde_json::Value>>>,
    clone_firmware: Arc<std::sync::Mutex<Option<serde_json::Value>>>,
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
    env_git_missing: Arc<AtomicBool>,
    drift_execs: Arc<AtomicUsize>,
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
    let template_agent = Arc::new(std::sync::Mutex::new(serde_json::json!("enabled=1")));
    let agent_config = template_agent.clone();
    let template_network = Arc::new(std::sync::Mutex::new(None::<serde_json::Value>));
    let network_config = template_network.clone();
    let bridge_network = Arc::new(std::sync::Mutex::new(
        serde_json::json!({"iface":"vmbr0","type":"bridge","active":1}),
    ));
    let bridge_config = bridge_network.clone();
    let expected_vlan = Arc::new(std::sync::Mutex::new(None::<u16>));
    let access_tag = expected_vlan.clone();
    let template_firmware = Arc::new(std::sync::Mutex::new(None::<serde_json::Value>));
    let source_firmware = template_firmware.clone();
    let clone_firmware = Arc::new(std::sync::Mutex::new(None::<serde_json::Value>));
    let target_firmware = clone_firmware.clone();
    let env_visible = Arc::new(AtomicBool::new(true));
    let visible = env_visible.clone();
    let env_foreign = Arc::new(AtomicBool::new(false));
    let foreign = env_foreign.clone();
    let env_stopped = Arc::new(AtomicBool::new(false));
    let stopped = env_stopped.clone();
    let env_forbidden = Arc::new(AtomicBool::new(false));
    let forbidden = env_forbidden.clone();
    let env_git_missing = Arc::new(AtomicBool::new(false));
    let git_missing = env_git_missing.clone();
    let drift_execs = Arc::new(AtomicUsize::new(0));
    let drift_count = drift_execs.clone();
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
                        let source = network_config.lock().unwrap().clone().unwrap_or_else(|| {
                            serde_json::json!("virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1")
                        });
                        let base = source
                            .as_str()
                            .unwrap()
                            .split(',')
                            .filter(|field| !field.starts_with("tag="))
                            .collect::<Vec<_>>()
                            .join(",");
                        let expected = format!(
                            "{base}{}",
                            access_tag
                                .lock()
                                .unwrap()
                                .map(|tag| format!(",tag={tag}"))
                                .unwrap_or_default()
                        );
                        assert_eq!(form.get("net0").unwrap(), &expected);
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
                    if body["command"][6] == "vmanyware-package-drift" {
                        let args = body["command"].as_array().unwrap();
                        assert_eq!(
                            &args[..3],
                            &[
                                serde_json::json!("/usr/bin/timeout"),
                                serde_json::json!("--kill-after=5"),
                                serde_json::json!("30")
                            ]
                        );
                        assert_eq!(
                            &args[7..],
                            &[
                                serde_json::json!("build-essential"),
                                serde_json::json!("git")
                            ]
                        );
                        drift_count.fetch_add(1, Ordering::SeqCst);
                        serde_json::json!({"data":{"pid":45}})
                    } else if body["command"][0] == "/usr/bin/timeout" {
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
                    && (path == "/api2/json/nodes/pve/storage/local-lvm/content"
                        || path == "/api2/json/nodes/pve/storage/local/content")
                {
                    let state = deletion_state.lock().unwrap();
                    let mut rows: Vec<_> = if path.contains("/storage/local/") {
                        vec![serde_json::json!({"volid":"local:iso/debian.iso"})]
                    } else {
                        ["vm-401-disk-0","vm-401-cloudinit","vm-401-disk-1","vm-401-fleece","vm-401-state-before-work","vm-401-disk-orphan","vm-401-disk-old"].iter().enumerate().filter(|(index,_)|!state.deleted||*index>=5||(*index==0&&state.remaining_volume)).map(|(_,name)|serde_json::json!({"volid":format!("local-lvm:{name}"),"vmid":777,"format":"raw"})).collect()
                    };
                    if !state.deleted
                        && !path.contains("/storage/local/")
                        && target_firmware
                            .lock()
                            .unwrap()
                            .as_ref()
                            .is_some_and(|fields| fields.get("efidisk0").is_some())
                    {
                        rows.push(serde_json::json!({"volid":"local-lvm:vm-401-disk-2","vmid":777,"format":"raw"}));
                    }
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
                    if state.task_unavailable {
                        http = "403 Forbidden";
                        serde_json::json!({"error":"private fixture-secret"})
                    } else {
                        serde_json::json!({"data":{"node":"pve","upid":if state.wrong_task_status {deletion_task.replace(":401:",":999:")}else{deletion_task.clone()},"status":if state.task_running||state.task_reads==1{"running"}else{"stopped"},"exitstatus":if state.missing_task_exit {None}else{Some(if state.failed_task&&(!state.task_outcome_changes||state.task_reads%2!=0){"private fixture-secret"}else{"OK"})}}})
                    }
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
                    if target_firmware
                        .lock()
                        .unwrap()
                        .as_ref()
                        .is_some_and(|fields| fields.get("efidisk0").is_some())
                    {
                        rows.push(serde_json::json!({"volid":"local-lvm:vm-401-disk-2","vmid":401,"format":"raw"}));
                    }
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
                    // Like Proxmox, a snapshot made with a description stores it in place of
                    // the VM's own description (and so of the instance marker).
                    let mut config = serde_json::json!({"template":0,"description":"Before work","scsi0":"local-lvm:vm-401-disk-0,size=40G","ide2":"local-lvm:vm-401-cloudinit,media=cdrom","vmstate":"local-lvm:vm-401-state-before-work","private":"fixture-secret"});
                    if matches!(reply, Reply::VirtualSerialSocket) {
                        config["serial0"] = serde_json::json!("socket");
                        config["vga"] = serde_json::json!("serial0");
                    }
                    if let Some(fields) = target_firmware.lock().unwrap().as_ref() {
                        config
                            .as_object_mut()
                            .unwrap()
                            .extend(fields.as_object().unwrap().clone());
                    }
                    if matches!(state.case, DeletionCase::SnapshotSerialHost) {
                        config["serial0"] = serde_json::json!("/dev/private-snapshot-serial");
                    }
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
                    && path == "/api2/json/nodes/pve/qemu/401/agent/exec-status?pid=45"
                {
                    serde_json::json!({"data":{"exited":1,"exitcode":0,"out-data":if git_missing.load(Ordering::SeqCst){"missing git\nVMANYWARE_PACKAGES_CHECKED\n"}else{"VMANYWARE_PACKAGES_CHECKED\n"},"err-data":"","out-truncated":0,"err-truncated":0}})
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
                    serde_json::json!({"data":[bridge_config.lock().unwrap().clone()]})
                } else if action == Action::Create && path == "/api2/json/cluster/nextid?vmid=401" {
                    serde_json::json!({"data":401})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/201/feature?feature=clone"
                {
                    serde_json::json!({"data":{"hasFeature":1}})
                } else if action == Action::Create
                    && path == "/api2/json/nodes/pve/qemu/201/config?current=1"
                {
                    let mut config = serde_json::json!({"digest":if change.load(Ordering::SeqCst){"b".repeat(40)}else{"a".repeat(40)},"template":1,"agent":"enabled=1","scsi0":"local-lvm:base-201-disk-0,size=4G","ide2":"local-lvm:vm-201-cloudinit,media=cdrom"});
                    if matches!(reply, Reply::VirtualSerialSocket) {
                        config["serial0"] = serde_json::json!("socket");
                        config["vga"] = serde_json::json!("serial0");
                    }
                    if let Some(fields) = source_firmware.lock().unwrap().as_ref() {
                        config
                            .as_object_mut()
                            .unwrap()
                            .extend(fields.as_object().unwrap().clone());
                    }
                    config["agent"] = agent_config.lock().unwrap().clone();
                    if let Some(network) = network_config.lock().unwrap().as_ref() {
                        config["net0"] = network.clone();
                    }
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
                    let mut config = serde_json::json!({"digest":if change.load(Ordering::SeqCst)||(first_started.load(Ordering::SeqCst)&&matches!(reply,Reply::ChangedAfterStart)){"e".repeat(40)}else if applied.load(Ordering::SeqCst){"d".repeat(40)}else{"c".repeat(40)},"sockets":1,"cores":if applied.load(Ordering::SeqCst){4}else{1},"vcpus":if applied.load(Ordering::SeqCst){4}else{1},"memory":if applied.load(Ordering::SeqCst){"8192"}else{"1024"},"cpulimit":0,"balloon":0,"name":"kernel-lab","template":0,"agent":"enabled=1","description":if matches!(reply,Reply::WrongCloneOwner)||foreign.load(Ordering::SeqCst){"foreign".into()}else{clone_marker.lock().unwrap().clone()}});
                    if matches!(reply, Reply::VirtualSerialSocket) {
                        config["serial0"] = serde_json::json!("socket");
                        config["vga"] = serde_json::json!("serial0");
                    }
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
                    config["net0"] = network_config.lock().unwrap().clone().unwrap_or_else(|| {
                        serde_json::json!("virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1")
                    });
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
                    if let Some(fields) = target_firmware.lock().unwrap().as_ref() {
                        config
                            .as_object_mut()
                            .unwrap()
                            .extend(fields.as_object().unwrap().clone());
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
                        if matches!(state.case, DeletionCase::SerialHost) {
                            config["serial0"] = serde_json::json!("/dev/private-serial");
                        }
                        if matches!(state.case, DeletionCase::SerialExtra) {
                            config["serial1"] = serde_json::json!("socket");
                        }
                        if matches!(state.case, DeletionCase::SerialMalformed) {
                            config["serial0"] = serde_json::json!({"path":"/dev/private-serial"});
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
        template_agent,
        template_network,
        bridge_network,
        expected_vlan,
        template_firmware,
        clone_firmware,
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
        env_git_missing,
        drift_execs,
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

fn snapshot_request() -> super::super::snapshots::SnapshotRequest {
    super::super::snapshots::SnapshotRequest {
        name: "before-work".into(),
        description: "Before & after + work".into(),
    }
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
    prepare_clone_packages_vlan(state, id, empty, snapshot, None).await
}
async fn prepare_clone_packages_vlan(
    state: &DirectProxmox,
    id: u64,
    empty: bool,
    snapshot: bool,
    vlan_tag: Option<u16>,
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
        vlan_tag,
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
                guest_agent_prepared: Some(true),
            },
        )
        .await
        .unwrap()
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
fn lineage_attestation() -> super::super::provisioning::plan::TemplateAttestation {
    super::super::provisioning::plan::TemplateAttestation {
        image_verified: true,
        default_user_password_locked: true,
        default_user_no_authorized_keys: true,
        guest_agent_prepared: Some(true),
    }
}
async fn retired_lineage_source(
    state: &DirectProxmox,
    f: &Fixture,
    incomplete: bool,
) -> (u64, Operation, String) {
    let (id, op, instance, attempt) =
        failed_deletion_reconciliation_source(state, f, incomplete).await;
    state
        .reconcile_retained_deletion(id, &instance, &attempt, true)
        .await
        .unwrap();
    (id, op, instance)
}
async fn failed_deletion_reconciliation_source(
    state: &DirectProxmox,
    f: &Fixture,
    incomplete: bool,
) -> (u64, Operation, String, String) {
    let (id, op, instance, consent) = if incomplete {
        let (id, op, instance) = incomplete_cleanup_source(state, f).await;
        let row = serde_json::to_value(
            state
                .prepare_creation_cleanup(id, &op.id, true)
                .await
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        (id, op, instance, incomplete_cleanup_consent(&row))
    } else {
        deletion_execution_review(state, f).await
    };
    f.deletion_fixture.lock().unwrap().failed_task = true;
    state
        .confirm_retained_deletion(id, &instance, consent)
        .await
        .unwrap();
    state.read_retained_deletion(id, &instance).await.unwrap();
    let failed =
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap();
    assert_eq!(failed["deletionAttempt"]["phase"], "failed");
    (
        id,
        op,
        instance,
        failed["deletionAttempt"]["id"].as_str().unwrap().into(),
    )
}
async fn incomplete_cleanup_source(state: &DirectProxmox, f: &Fixture) -> (u64, Operation, String) {
    let id = connect(state, f).await;
    let op = prepare_clone(state, id).await;
    state
        .confirm_review(id, &op.id, true, false, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let op = state.read_action(id, &op.id).await.unwrap();
    deletion_case(f, DeletionCase::Normal);
    f.env_stopped.store(true, Ordering::SeqCst);
    let instance = op.creation.as_ref().unwrap().instance_id.clone();
    (id, op, instance)
}
fn incomplete_cleanup_consent(row: &serde_json::Value) -> deletion::execution::Consent {
    serde_json::from_value(serde_json::json!({"reviewId":row["deletion"]["id"],"typedVmid":401,"confirmed":true,"dataLossAccepted":true,"externalRaceAccepted":true})).unwrap()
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
fn efi_fixture(f: &Fixture) {
    *f.template_firmware.lock().unwrap() = Some(
        serde_json::json!({"bios":"ovmf","efidisk0":"local-lvm:base-201-disk-2,efitype=4m,pre-enrolled-keys=1,ms-cert=2023k,size=4M"}),
    );
    *f.clone_firmware.lock().unwrap() = Some(
        serde_json::json!({"bios":"ovmf","efidisk0":"local-lvm:vm-401-disk-2,efitype=4m,pre-enrolled-keys=1,ms-cert=2023k,size=4M"}),
    );
}

// Tests by feature; the fake Proxmox and shared helpers above serve them all.
mod cleanup;
mod clone;
mod deletion_review;
mod drift_check;
mod first_start;
mod full_workflow;
mod lifecycle;
mod network_and_firmware;
mod provisioning_gate;
mod recreation;
mod registry;
mod restore;
mod retained_deletion;
mod seeds;
mod sizing;
mod snapshot;
mod template_preflight;
