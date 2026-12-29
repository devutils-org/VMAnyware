//! Durable direct lifecycle actions. A persisted dispatch marker precedes each POST.
use super::{valid_node, DirectProxmox, MachineKind, Provider};
use reqwest::{header, StatusCode};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const STORAGE: &str =
    "Cannot safely read or save action history. Actions are disabled until storage is available.";
const INVALID: &str = "This action or task does not match the reviewed Proxmox machine.";
const UNKNOWN: &str = "The outcome is unknown. Do not repeat this action. Check its task in Proxmox and attach the task ID to resume tracking.";
const MAX_JOURNAL: u64 = 2 * 1024 * 1024;
/// Review window for creation and provisioning stages, which only change the instance
/// this app is creating (ADR 0145). Lifecycle, restore and deletion keep 120 seconds.
const PROVISIONING_REVIEW_SECONDS: u64 = 600;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub(super) node: String,
    pub(super) vmid: u32,
    #[serde(rename = "type")]
    pub(super) kind: MachineKind,
}

impl Target {
    pub(super) fn valid(&self) -> bool {
        valid_node(&self.node) && (100..=999999999).contains(&self.vmid)
    }
    pub(super) fn route(&self) -> &str {
        match self.kind {
            MachineKind::Qemu => "qemu",
            MachineKind::Lxc => "lxc",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Start,
    Shutdown,
    Snapshot,
    Restore,
    Create,
}
impl Action {
    fn suffix(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Shutdown => "shutdown",
            Self::Snapshot => "snapshot",
            Self::Restore => "rollback",
            Self::Create => "clone",
        }
    }
    fn before(self) -> &'static str {
        match self {
            Self::Start | Self::Restore => "stopped",
            Self::Shutdown => "running",
            Self::Snapshot | Self::Create => "",
        }
    }
    fn after(self) -> &'static str {
        match self {
            Self::Start => "running",
            Self::Shutdown | Self::Restore => "stopped",
            Self::Snapshot | Self::Create => "",
        }
    }
    fn task_kind(self, kind: &MachineKind) -> &'static str {
        match (self, kind) {
            (Self::Create, _) => "qmclone",
            (Self::Restore, MachineKind::Qemu) => "qmrollback",
            (Self::Restore, MachineKind::Lxc) => "vzrollback",
            (Self::Snapshot, MachineKind::Qemu) => "qmsnapshot",
            (Self::Snapshot, MachineKind::Lxc) => "vzsnapshot",
            (Self::Start, MachineKind::Qemu) => "qmstart",
            (Self::Shutdown, MachineKind::Qemu) => "qmshutdown",
            (Self::Start, MachineKind::Lxc) => "vzstart",
            (Self::Shutdown, MachineKind::Lxc) => "vzshutdown",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Review,
    Submitting,
    Running,
    Cloned,
    ResourcesConfigured,
    DiskConfigured,
    CloudInitConfigured,
    Provisioned,
    Succeeded,
    Failed,
    Uncertain,
    Cancelled,
    Acknowledged,
}
impl Phase {
    fn terminal(self) -> bool {
        matches!(
            self,
            Self::Provisioned
                | Self::Succeeded
                | Self::Failed
                | Self::Cancelled
                | Self::Acknowledged
        )
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Operation {
    id: String,
    endpoint: String,
    target: Target,
    name: String,
    action: Action,
    phase: Phase,
    created_at: u64,
    expires_at: u64,
    upid: Option<String>,
    note: String,
    config_digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    snapshot: Option<super::snapshots::SnapshotReview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    restore: Option<super::snapshots::RestoreInspection>,
    #[serde(default)]
    data_loss_accepted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    creation: Option<super::provisioning::plan::CreationReview>,
    #[serde(default)]
    creation_confirmed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resources: Option<resources::ResourceStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    disk: Option<disk::DiskStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cloud_init: Option<cloud_init::CloudInitStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_start: Option<cloud_init::seed::regeneration::first_start::FirstStart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    packages: Option<
        cloud_init::seed::regeneration::first_start::guest_network::cloud_probe::packages::Packages,
    >,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    post_snapshot: Option<post_snapshot::PostSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provisioned: Option<provisioned::Provisioned>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workflow: Option<Box<workflow::Workflow>>,
    // Not credentials. Bind unsubmitted reviews to this launch and connection.
    launch: String,
    connection: u64,
}

impl Operation {
    fn validate(&self) -> bool {
        let endpoint = reqwest::Url::parse(&self.endpoint);
        uuid::Uuid::parse_str(&self.id).is_ok()
            && self.target.valid()
            && endpoint.is_ok_and(|url| {
                url.scheme() == "https"
                    && url.as_str() == self.endpoint
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.path() == "/"
                    && url.query().is_none()
                    && url.fragment().is_none()
            })
            && (if let Some(creation) = &self.creation {
                self.action == Action::Create
                    && self.snapshot.is_none()
                    && self.restore.is_none()
                    && creation.valid()
                    && creation.endpoint() == self.endpoint
                    && creation.target() == self.target
                    && creation.name() == self.name
                    && creation.digest() == self.config_digest
                    && self.phase != Phase::Succeeded
                    && (matches!(self.phase, Phase::Review | Phase::Cancelled)
                        || self.creation_confirmed)
            } else {
                match (&self.snapshot, &self.restore, self.action) {
                    (Some(snapshot), None, Action::Snapshot) => snapshot.valid(),
                    (None, Some(restore), Action::Restore) => {
                        restore.target == self.target
                            && restore.endpoint == self.endpoint
                            && restore.config_digest == self.config_digest
                            && restore.valid()
                            && (matches!(self.phase, Phase::Review | Phase::Cancelled)
                                || self.data_loss_accepted)
                    }
                    (None, None, Action::Start | Action::Shutdown) => true,
                    _ => false,
                }
            })
            && (!matches!(
                self.phase,
                Phase::Cloned
                    | Phase::ResourcesConfigured
                    | Phase::DiskConfigured
                    | Phase::CloudInitConfigured
                    | Phase::Provisioned
            ) || self.action == Action::Create)
            && (!matches!(
                self.phase,
                Phase::Cloned
                    | Phase::ResourcesConfigured
                    | Phase::DiskConfigured
                    | Phase::CloudInitConfigured
                    | Phase::Provisioned
            ) || self.creation.as_ref().is_none_or(|creation| {
                creation.firmware().is_none() || creation.efi_volume.is_some()
            }))
            && self.resources.as_ref().is_none_or(|step| {
                self.creation
                    .as_ref()
                    .is_some_and(|creation| step.valid(creation))
                    && matches!(
                        self.phase,
                        Phase::Cloned
                            | Phase::ResourcesConfigured
                            | Phase::DiskConfigured
                            | Phase::CloudInitConfigured
                            | Phase::Provisioned
                    )
            })
            && self.resources.as_ref().is_none_or(|step| {
                (step.phase == resources::ResourcePhase::Applied)
                    == (matches!(
                        self.phase,
                        Phase::ResourcesConfigured
                            | Phase::DiskConfigured
                            | Phase::CloudInitConfigured
                            | Phase::Provisioned
                    ))
            })
            && (!matches!(
                self.phase,
                Phase::ResourcesConfigured
                    | Phase::DiskConfigured
                    | Phase::CloudInitConfigured
                    | Phase::Provisioned
            ) || self
                .resources
                .as_ref()
                .is_some_and(|step| step.phase == resources::ResourcePhase::Applied))
            && self.disk.as_ref().is_none_or(|step| {
                self.creation
                    .as_ref()
                    .is_some_and(|creation| step.valid(creation, &self.target))
                    && matches!(
                        self.phase,
                        Phase::ResourcesConfigured
                            | Phase::DiskConfigured
                            | Phase::CloudInitConfigured
                            | Phase::Provisioned
                    )
                    && (step.phase == disk::DiskPhase::Applied)
                        == (matches!(
                            self.phase,
                            Phase::DiskConfigured | Phase::CloudInitConfigured | Phase::Provisioned
                        ))
            })
            && (!matches!(
                self.phase,
                Phase::DiskConfigured | Phase::CloudInitConfigured | Phase::Provisioned
            ) || self.disk.is_some())
            && self.cloud_init.as_ref().is_none_or(|step| {
                self.creation
                    .as_ref()
                    .is_some_and(|creation| step.valid(creation))
                    && matches!(
                        self.phase,
                        Phase::DiskConfigured | Phase::CloudInitConfigured | Phase::Provisioned
                    )
                    && (step.phase == cloud_init::CloudInitPhase::Applied)
                        == matches!(self.phase, Phase::CloudInitConfigured | Phase::Provisioned)
            })
            && (!matches!(self.phase, Phase::CloudInitConfigured | Phase::Provisioned)
                || self.cloud_init.is_some())
            && self.packages.as_ref().is_none_or(|stage| {
                self.creation
                    .as_ref()
                    .is_some_and(|creation| stage.valid(creation))
                    && self
                        .first_start
                        .as_ref()
                        .and_then(|start| start.cloud_probe.as_ref())
                        .is_some_and(|probe| probe.is_clean())
            })
            && self.post_snapshot.as_ref().is_none_or(|snapshot| {
                self.creation
                    .as_ref()
                    .is_some_and(|creation| snapshot.valid(creation, &self.target))
                    && self
                        .packages
                        .as_ref()
                        .is_some_and(|stage| stage.completed())
            })
            && self.first_start.as_ref().is_none_or(|stage| {
                matches!(self.phase, Phase::CloudInitConfigured | Phase::Provisioned)
                    && self
                        .cloud_init
                        .as_ref()
                        .and_then(|step| step.regeneration.as_ref())
                        .is_some_and(|regen| regen.verified())
                    && stage.valid(&self.target)
            })
            && ((self.phase == Phase::Provisioned) == self.provisioned.is_some())
            && self
                .provisioned
                .as_ref()
                .is_none_or(|proof| proof.valid(self))
            && self.workflow.as_ref().is_none_or(|flow| flow.valid(self))
            && self.name.len() <= 1024
            && self.note.len() <= 2048
            && self.config_digest.len() == 40
            && self.config_digest.bytes().all(|b| b.is_ascii_hexdigit())
            && self
                .upid
                .as_ref()
                .is_none_or(|upid| matches_task(self, upid))
            && (!matches!(
                self.phase,
                Phase::Running
                    | Phase::Succeeded
                    | Phase::Cloned
                    | Phase::ResourcesConfigured
                    | Phase::DiskConfigured
            ) || self.upid.is_some())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    schema: u8,
    operations: Vec<Operation>,
    #[serde(default)]
    environments: Vec<environments::Environment>,
}

pub(super) struct Journal {
    directory: Option<PathBuf>,
    launch: String,
}
impl Default for Journal {
    fn default() -> Self {
        Self {
            directory: None,
            launch: uuid::Uuid::new_v4().to_string(),
        }
    }
}
impl Journal {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory: Some(directory),
            ..Self::default()
        }
    }

    /// A sidecar OS lock spans read/modify/atomic replacement, including other app processes.
    fn edit<T>(
        &self,
        update: impl FnOnce(&mut Vec<Operation>) -> Result<T, String>,
    ) -> Result<T, String> {
        self.access(|saved| update(&mut saved.operations))
    }

    fn access<T>(&self, update: impl FnOnce(&mut Saved) -> Result<T, String>) -> Result<T, String> {
        let directory = self.directory.as_ref().ok_or(STORAGE)?;
        fs::create_dir_all(directory.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(STORAGE.into()),
        }
        let metadata = fs::symlink_metadata(directory).map_err(|_| STORAGE)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(STORAGE.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                return Err(STORAGE.into());
            }
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let lock = options
            .open(directory.join("journal.lock"))
            .map_err(|_| STORAGE)?;
        if !lock.metadata().map_err(|_| STORAGE)?.is_file() {
            return Err(STORAGE.into());
        }
        lock.try_lock()
            .map_err(|_| "Another action update is in progress. Try again.")?;
        let path = directory.join("journal.json");
        let mut saved = match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Saved {
                schema: 10,
                operations: Vec::new(),
                environments: Vec::new(),
            },
            Err(_) => return Err(STORAGE.into()),
            Ok(metadata) => {
                if !metadata.is_file()
                    || metadata.file_type().is_symlink()
                    || metadata.len() > MAX_JOURNAL
                {
                    return Err(STORAGE.into());
                }
                let mut bytes = Vec::new();
                File::open(&path)
                    .map_err(|_| STORAGE)?
                    .take(MAX_JOURNAL + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| STORAGE)?;
                serde_json::from_slice::<Saved>(&bytes).map_err(|_| STORAGE)?
            }
        };
        if !matches!(saved.schema, 1..=10)
            || (saved.schema == 1 && !saved.environments.is_empty())
            || !environments::valid_registry(&saved.environments)
            || !environments::valid_recreation_sources(&saved)
            || saved.operations.len() > 512
            || saved.operations.iter().any(|op| !op.validate())
        {
            return Err(STORAGE.into());
        }
        let mut ids = std::collections::HashSet::new();
        if saved.operations.iter().any(|op| !ids.insert(op.id.clone())) {
            return Err(STORAGE.into());
        }
        for op in &mut saved.operations {
            if op.phase == Phase::Review && (op.launch != self.launch || op.expires_at < now()) {
                op.phase = Phase::Cancelled;
                op.note = "Review expired; no action was submitted.".into();
            } else if op.phase == Phase::Submitting && op.launch != self.launch {
                op.phase = Phase::Uncertain;
                op.note = UNKNOWN.into();
            }
        }
        for op in &mut saved.operations {
            if let Some(step) = &mut op.resources {
                if step.phase == resources::ResourcePhase::Review
                    && (step.launch != self.launch || step.expires_at < now())
                {
                    step.phase = resources::ResourcePhase::Cancelled;
                    op.note = "CPU/memory review expired without dispatch.".into();
                } else if step.phase == resources::ResourcePhase::Submitting
                    && step.launch != self.launch
                {
                    step.phase = resources::ResourcePhase::Uncertain;
                    op.note =
                        "CPU/memory update outcome is unknown. Read its settings; do not resend."
                            .into();
                }
            }
        }
        for op in &mut saved.operations {
            if let Some(step) = &mut op.disk {
                if step.phase == disk::DiskPhase::Review
                    && (step.launch != self.launch || step.expires_at < now())
                {
                    step.phase = disk::DiskPhase::Cancelled;
                    op.note = "Disk review expired without dispatch.".into();
                } else if step.phase == disk::DiskPhase::Submitting && step.launch != self.launch {
                    step.phase = disk::DiskPhase::Uncertain;
                    op.note =
                        "Disk resize outcome is unknown. Attach its task; do not resend.".into();
                }
            }
        }
        for op in &mut saved.operations {
            if let Some(step) = &mut op.cloud_init {
                if step.phase == cloud_init::CloudInitPhase::Review
                    && (step.launch != self.launch || step.expires_at < now())
                {
                    step.phase = cloud_init::CloudInitPhase::Cancelled;
                    op.note = "Network/Cloud-Init review expired without dispatch.".into();
                } else if step.phase == cloud_init::CloudInitPhase::Submitting
                    && step.launch != self.launch
                {
                    step.phase = cloud_init::CloudInitPhase::Uncertain;
                    op.note="Network/Cloud-Init update outcome is unknown. Read settings; do not resend.".into();
                }
            }
        }
        for op in &mut saved.operations {
            if let Some(stage) = op
                .cloud_init
                .as_mut()
                .and_then(|step| step.regeneration.as_mut())
            {
                if let Some(note) = stage.recover(&self.launch) {
                    op.note = note.into();
                }
            }
        }
        for op in &mut saved.operations {
            if let Some(stage) = op.first_start.as_mut() {
                if let Some(note) = stage.recover(&self.launch) {
                    op.note = note.into();
                }
            }
        }
        for op in &mut saved.operations {
            if let Some(probe) = op
                .first_start
                .as_mut()
                .and_then(|stage| stage.cloud_probe.as_mut())
            {
                if let Some(note) = probe.recover(&self.launch) {
                    op.note = note.into();
                }
            }
        }
        for op in &mut saved.operations {
            if let Some(stage) = op.packages.as_mut() {
                if let Some(note) = stage.recover(&self.launch) {
                    op.note = note.into();
                }
            }
        }
        for op in &mut saved.operations {
            if let Some(stage) = op.post_snapshot.as_mut() {
                if let Some(note) = stage.recover(&self.launch) {
                    op.note = note.into();
                }
            }
        }
        for op in &mut saved.operations {
            if let Some(flow) = &mut op.workflow {
                flow.recover(&self.launch);
            }
        }
        for record in &mut saved.environments {
            if let Some(attempt) = &mut record.deletion_attempt {
                attempt.recover(&self.launch);
            }
        }
        environments::capture(&saved.operations, &mut saved.environments)?;
        saved.schema = 10;
        let frozen = environments::frozen_operations(&saved)?;
        let value = update(&mut saved)?;
        environments::preserve_frozen(&saved, &frozen)?;
        if saved.operations.len() > 512 || saved.operations.iter().any(|op| !op.validate()) {
            return Err(STORAGE.into());
        }
        environments::capture(&saved.operations, &mut saved.environments)?;
        if !environments::valid_registry(&saved.environments)
            || !environments::valid_recreation_sources(&saved)
        {
            return Err(STORAGE.into());
        }
        let bytes = serde_json::to_vec(&saved).map_err(|_| STORAGE)?;
        if bytes.len() as u64 > MAX_JOURNAL {
            return Err(STORAGE.into());
        }
        let mut temporary = tempfile::NamedTempFile::new_in(directory).map_err(|_| STORAGE)?;
        temporary.write_all(&bytes).map_err(|_| STORAGE)?;
        temporary.as_file().sync_all().map_err(|_| STORAGE)?;
        temporary.persist(&path).map_err(|_| STORAGE)?;
        #[cfg(unix)]
        File::open(directory)
            .and_then(|file| file.sync_all())
            .map_err(|_| STORAGE)?;
        drop(lock);
        Ok(value)
    }

    fn read(&self, endpoint: &str, id: &str) -> Result<Operation, String> {
        self.edit(|ops| {
            ops.iter()
                .find(|op| op.endpoint == endpoint && op.id == id)
                .cloned()
                .ok_or_else(|| INVALID.into())
        })
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn matches_task(op: &Operation, upid: &str) -> bool {
    matches_upid(
        &op.target.node,
        op.action.task_kind(&op.target.kind),
        op.creation
            .as_ref()
            .map(|creation| creation.source_vmid())
            .unwrap_or(op.target.vmid),
        upid,
    )
}
fn matches_upid(node: &str, kind: &str, vmid: u32, upid: &str) -> bool {
    let fields: Vec<_> = upid.split(':').collect();
    upid.len() <= 512
        && fields.len() == 9
        && fields[0] == "UPID"
        && fields[1] == node
        && fields[2].len() == 8
        && (8..=9).contains(&fields[3].len())
        && fields[4].len() == 8
        && fields[2..5]
            .iter()
            .all(|v| v.bytes().all(|b| b.is_ascii_hexdigit()))
        && fields[5] == kind
        && fields[6] == vmid.to_string()
        && !fields[7].is_empty()
        && fields[7]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-@!".contains(&b))
        && fields[8].is_empty()
}

#[derive(Deserialize)]
struct Power {
    vmid: u32,
    status: String,
}
#[derive(Deserialize)]
struct Config {
    digest: String,
    #[serde(default, deserialize_with = "super::template_flag")]
    template: bool,
    lock: Option<String>,
}
#[derive(Deserialize)]
struct Task {
    node: String,
    upid: String,
    status: String,
    exitstatus: Option<String>,
}

impl Provider {
    pub(super) async fn action_config(&self, target: &Target) -> Result<String, String> {
        let config: Config = self
            .get(
                &[
                    "nodes",
                    &target.node,
                    target.route(),
                    &target.vmid.to_string(),
                    "config",
                ],
                &[("current", "1")],
            )
            .await?;
        if config.template || config.lock.is_some() {
            return Err("This machine is a template or is locked by another operation.".into());
        }
        if config.digest.len() != 40 || !config.digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(INVALID.into());
        }
        Ok(config.digest)
    }
    pub(super) async fn power(&self, target: &Target) -> Result<String, String> {
        let power: Power = self
            .get(
                &[
                    "nodes",
                    &target.node,
                    target.route(),
                    &target.vmid.to_string(),
                    "status",
                    "current",
                ],
                &[],
            )
            .await?;
        if power.vmid != target.vmid || !["running", "stopped"].contains(&power.status.as_str()) {
            return Err(INVALID.into());
        }
        Ok(power.status)
    }

    async fn dispatch(&self, op: &Operation) -> Result<String, (Phase, String)> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut()
            .map_err(|_| (Phase::Uncertain, UNKNOWN.into()))?
            .extend([
                "api2",
                "json",
                "nodes",
                &op.target.node,
                op.target.route(),
                &op.target.vmid.to_string(),
                "status",
                op.action.suffix(),
            ]);
        if op.action == Action::Snapshot {
            url.path_segments_mut()
                .map_err(|_| (Phase::Uncertain, UNKNOWN.into()))?
                .pop()
                .pop()
                .push("snapshot");
        }
        if let Some(restore) = &op.restore {
            url.path_segments_mut()
                .map_err(|_| (Phase::Uncertain, UNKNOWN.into()))?
                .pop()
                .pop()
                .extend(["snapshot", &restore.snapshot.name, "rollback"]);
        }
        if let Some(creation) = &op.creation {
            url.path_segments_mut()
                .map_err(|_| (Phase::Uncertain, UNKNOWN.into()))?
                .pop()
                .pop()
                .pop()
                .extend([&creation.source_vmid().to_string(), "clone"]);
        }
        let body = if let Some(creation) = &op.creation {
            let mut form = reqwest::Url::parse("https://form.invalid/").expect("static URL");
            form.query_pairs_mut()
                .append_pair("newid", &op.target.vmid.to_string())
                .append_pair("name", &op.name)
                .append_pair("storage", creation.storage())
                .append_pair("full", "1")
                .append_pair("description", &creation.marker());
            form.query().unwrap_or_default().to_string()
        } else if op.restore.is_some() {
            "start=0".into()
        } else if let Some(snapshot) = &op.snapshot {
            let mut form = reqwest::Url::parse("https://form.invalid/").expect("static URL");
            form.query_pairs_mut()
                .append_pair("snapname", &snapshot.request.name)
                .append_pair("description", &snapshot.request.description);
            if op.target.kind == MachineKind::Qemu {
                form.query_pairs_mut().append_pair("vmstate", "0");
            }
            form.query().unwrap_or_default().to_string()
        } else if op.action == Action::Shutdown {
            "timeout=60&forceStop=0".into()
        } else {
            String::new()
        };
        let response = self
            .client
            .post(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|_| (Phase::Uncertain, UNKNOWN.into()))?;
        if matches!(
            response.status(),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
        ) {
            return Err((
                Phase::Failed,
                "Proxmox refused authorization for this action. Check the token permissions for this action."
                    .into(),
            ));
        }
        let upid: String = Self::decode(response)
            .await
            .map_err(|_| (Phase::Uncertain, UNKNOWN.into()))?;
        if !matches_task(op, &upid) {
            return Err((Phase::Uncertain, UNKNOWN.into()));
        }
        Ok(upid)
    }
}

impl DirectProxmox {
    async fn prepare_action(
        &self,
        connection: u64,
        target: Target,
        action: Action,
    ) -> Result<Operation, String> {
        self.prepare_action_with_snapshot(connection, target, action, None)
            .await
    }

    pub(super) async fn prepare_action_with_snapshot(
        &self,
        connection: u64,
        target: Target,
        action: Action,
        snapshot_request: Option<super::snapshots::SnapshotRequest>,
    ) -> Result<Operation, String> {
        if matches!(action, Action::Restore | Action::Create)
            || !target.valid()
            || (action == Action::Snapshot) != snapshot_request.is_some()
        {
            return Err(INVALID.into());
        }
        let provider = self.provider(connection)?;
        let inventory = provider.inventory(connection).await?;
        let machine = inventory
            .machines
            .iter()
            .find(|m| {
                m.node == target.node
                    && m.vmid == target.vmid
                    && m.kind == target.kind
                    && !m.template
            })
            .ok_or(INVALID)?;
        let config_digest = provider.action_config(&target).await?;
        let power = provider.power(&target).await?;
        let snapshot = if let Some(request) = snapshot_request {
            provider.snapshot_preflight(&target, &request).await?;
            Some(super::snapshots::SnapshotReview {
                request,
                power: power.clone(),
            })
        } else {
            None
        };
        if action != Action::Snapshot && power != action.before() {
            return Err(
                "The machine's power state has changed. Refresh before choosing an action.".into(),
            );
        }
        self.provider(connection)?;
        let op = Operation {
            id: uuid::Uuid::new_v4().to_string(),
            endpoint: provider.endpoint.to_string(),
            target,
            name: machine.name.clone().unwrap_or_default(),
            action,
            phase: Phase::Review,
            created_at: now(),
            expires_at: now() + 120,
            upid: None,
            note: "Review this machine and confirm the action.".into(),
            config_digest,
            snapshot,
            restore: None,
            data_loss_accepted: false,
            creation: None,
            creation_confirmed: false,
            resources: None,
            disk: None,
            post_snapshot: None,
            provisioned: None,
            workflow: None,
            packages: None,
            first_start: None,
            cloud_init: None,
            launch: self.journal.launch.clone(),
            connection,
        };
        self.save_review(op)
    }

    fn save_review(&self, op: Operation) -> Result<Operation, String> {
        self.journal.access(|saved| {
            if saved.environments.iter().any(|r|r.source.endpoint==op.endpoint && r.source.target.vmid==op.target.vmid && r.deletion_attempt.as_ref().is_some_and(|a|a.blocks())) {return Err("This VM has an unresolved deletion attempt. Read its outcome before another action.".into());}
            let records=&saved.environments;
            let ops=&mut saved.operations;
            if ops.len()>=512 { return Err("Action history is full. Clear completed history before starting another action.".into()); }
            if ops.iter().any(|other| other.endpoint==op.endpoint && (other.target==op.target || ((other.action==Action::Create || op.action==Action::Create) && other.target.vmid==op.target.vmid)) && environments::unfinished(other, records)) {
                return Err("This machine already has an unfinished action. Read its status before continuing.".into());
            }
            ops.push(op.clone());Ok(op)
        })
    }

    pub(super) async fn prepare_restore(
        &self,
        connection: u64,
        target: Target,
        snapshot_name: &str,
    ) -> Result<Operation, String> {
        let inspection = self
            .inspect_restore(connection, target.clone(), snapshot_name)
            .await?;
        let op = Operation {
            id: uuid::Uuid::new_v4().to_string(), endpoint: inspection.endpoint.clone(), target,
            name: inspection.machine_name.clone(), action: Action::Restore, phase: Phase::Review,
            created_at: now(), expires_at: now() + 120, upid: None,
            note: "Review the exact snapshot and explicitly accept loss of changes before restoration.".into(),
            config_digest: inspection.config_digest.clone(), snapshot: None, restore: Some(inspection),
            data_loss_accepted: false, creation: None, creation_confirmed: false, resources: None, disk: None, cloud_init: None, first_start: None, packages: None, post_snapshot: None, provisioned: None, workflow: None, launch: self.journal.launch.clone(), connection,
        };
        self.save_review(op)
    }

    pub(super) fn retain_creation_review(
        &self,
        connection: u64,
        creation: super::provisioning::plan::CreationReview,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        if !creation.valid() || provider.endpoint.as_str() != creation.endpoint() {
            return Err(INVALID.into());
        }
        let op = Operation {
            id: uuid::Uuid::new_v4().to_string(),
            endpoint: creation.endpoint().into(),
            target: creation.target(),
            name: creation.name().into(),
            action: Action::Create,
            phase: Phase::Review,
            created_at: now(),
            expires_at: now() + PROVISIONING_REVIEW_SECONDS,
            upid: None,
            note: "Creation review saved. No clone has been submitted.".into(),
            config_digest: creation.digest().into(),
            snapshot: None,
            restore: None,
            data_loss_accepted: false,
            creation: Some(creation),
            creation_confirmed: false,
            resources: None,
            disk: None,
            post_snapshot: None,
            provisioned: None,
            workflow: None,
            packages: None,
            first_start: None,
            cloud_init: None,
            launch: self.journal.launch.clone(),
            connection,
        };
        self.save_review(op)
    }

    pub(super) async fn confirm_action(
        &self,
        connection: u64,
        id: &str,
        confirmed: bool,
    ) -> Result<Operation, String> {
        self.confirm_action_with_consent(connection, id, confirmed, false)
            .await
    }

    async fn confirm_action_with_consent(
        &self,
        connection: u64,
        id: &str,
        confirmed: bool,
        data_loss_accepted: bool,
    ) -> Result<Operation, String> {
        self.confirm_review(connection, id, confirmed, data_loss_accepted, false)
            .await
    }

    async fn confirm_review(
        &self,
        connection: u64,
        id: &str,
        confirmed: bool,
        data_loss_accepted: bool,
        creation_confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Confirm the reviewed machine and action before submission.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let review = self.journal.read(&endpoint, id)?;
        if review.phase != Phase::Review {
            return Ok(review);
        }
        if creation_confirmed && review.action != Action::Create {
            return Err(INVALID.into());
        }
        if review.action == Action::Create && !creation_confirmed {
            return Err(
                "Use the explicit retained creation confirmation to clone this target.".into(),
            );
        }
        if review.action == Action::Restore && !data_loss_accepted {
            return Err(
                "Explicitly accept losing changes since this exact snapshot before restoration."
                    .into(),
            );
        }
        if let Some(restore) = &review.restore {
            let current = self
                .inspect_restore(connection, review.target.clone(), &restore.snapshot.name)
                .await?;
            if current != *restore {
                return Err("The machine or snapshot changed since review. Cancel and review restoration again.".into());
            }
        }
        if review.connection != connection
            || review.launch != self.journal.launch
            || review.expires_at < now()
        {
            return Err(INVALID.into());
        }
        if let Some(creation) = &review.creation {
            creation.revalidate_clone(self, connection).await?;
        } else {
            if provider.action_config(&review.target).await? != review.config_digest {
                return Err(
                    "The machine configuration changed since review. Cancel and review it again."
                        .into(),
                );
            }
            if let Some(snapshot) = &review.snapshot {
                provider
                    .snapshot_preflight(&review.target, &snapshot.request)
                    .await?;
            }
            let expected_power = review
                .snapshot
                .as_ref()
                .map(|s| s.power.as_str())
                .unwrap_or_else(|| review.action.before());
            if provider.power(&review.target).await? != expected_power {
                return Err(
                    "The power state changed since review. Cancel and refresh before continuing."
                        .into(),
                );
            }
        }
        self.provider(connection)?;
        let (op, claimed) = self.journal.edit(|ops| {
            let op = ops
                .iter_mut()
                .find(|op| op.id == id && op.endpoint == endpoint)
                .ok_or(INVALID)?;
            if op.phase != Phase::Review {
                return Ok((op.clone(), false));
            }
            if op.expires_at < now() || op.connection != connection {
                return Err(INVALID.into());
            }
            if op.action == Action::Restore {
                op.data_loss_accepted = data_loss_accepted;
            }
            if op.action == Action::Create {
                op.creation_confirmed = creation_confirmed;
            }
            op.phase = Phase::Submitting;
            op.note = "Submission started. Do not repeat this action.".into();
            Ok((op.clone(), true))
        })?;
        if !claimed {
            return Ok(op);
        }
        let result = provider.dispatch(&op).await;
        self.journal.edit(|ops| {
            let op = ops
                .iter_mut()
                .find(|op| op.id == id && op.endpoint == endpoint)
                .ok_or(INVALID)?;
            if op.phase.terminal() {
                return Ok(op.clone());
            }
            match result {
                Ok(upid) => {
                    op.upid = Some(upid);
                    op.phase = Phase::Running;
                    op.note = "Proxmox accepted the task. Waiting for completion.".into();
                }
                Err((phase, note)) => {
                    op.phase = phase;
                    op.note = note;
                }
            }
            Ok(op.clone())
        })
    }

    async fn read_action(&self, connection: u64, id: &str) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        if op.phase == Phase::Provisioned {
            return Ok(op);
        }
        if op.post_snapshot.is_some() {
            return self.read_post_snapshot(connection, id).await;
        }
        if op.packages.is_some() {
            return self.read_packages(connection, id).await;
        }
        if op
            .first_start
            .as_ref()
            .is_some_and(|stage| stage.cloud_probe.is_some())
        {
            return self.read_cloud_probe(connection, id).await;
        }
        if op.first_start.is_some() {
            return self.read_first_start(connection, id).await;
        }
        if op
            .cloud_init
            .as_ref()
            .is_some_and(|step| step.regeneration.is_some())
        {
            return self.read_seed_regeneration(connection, id).await;
        }
        if op.cloud_init.is_some() {
            return self.read_cloud_init(connection, id).await;
        }
        if op.disk.is_some() {
            return self.read_disk(connection, id).await;
        }
        if op.resources.is_some() {
            return self.read_resources(connection, id).await;
        }
        if op.phase.terminal()
            || matches!(
                op.phase,
                Phase::Review
                    | Phase::Cloned
                    | Phase::ResourcesConfigured
                    | Phase::DiskConfigured
                    | Phase::CloudInitConfigured
            )
        {
            return Ok(op);
        }
        let Some(upid) = &op.upid else {
            return self.journal.edit(|ops| {
                let op = ops
                    .iter_mut()
                    .find(|v| v.id == id && v.endpoint == endpoint)
                    .ok_or(INVALID)?;
                op.phase = Phase::Uncertain;
                op.note = UNKNOWN.into();
                Ok(op.clone())
            });
        };
        let task: Task = provider
            .get(&["nodes", &op.target.node, "tasks", upid, "status"], &[])
            .await?;
        if task.node != op.target.node || task.upid != *upid {
            return Err(INVALID.into());
        }
        let mut cloned_efi_volume = None;
        let (phase, note) = match (task.status.as_str(), task.exitstatus.as_deref()) {
            ("running", None) => (Phase::Running, "Proxmox task is running."),
            ("stopped", Some("OK")) => {
                if let Some(creation) = &op.creation {
                    if let Ok(volume) = creation.observe_clone(&provider).await {
                        cloned_efi_volume = volume;
                        (Phase::Cloned,"Clone task completed; owned target observed stopped. Resources, Cloud-Init, packages and readiness are not complete.")
                    } else {
                        (Phase::Uncertain,"Clone task completed, but an owned stopped target could not be verified. Inspect Proxmox; do not repeat cloning.")
                    }
                } else if let Some(restore) = &op.restore {
                    match self.inspect_restore(connection, op.target.clone(), &restore.snapshot.name).await {
                        Ok(current) if current.snapshot == restore.snapshot && current.snapshot_config_hash == restore.snapshot_config_hash => (Phase::Succeeded, "Proxmox rollback task completed; machine is stopped and snapshot identity is unchanged. Restored guest contents have not been independently verified."),
                        _ => (Phase::Uncertain, "Rollback task completed, but stopped state and the reviewed snapshot identity could not be verified. Inspect Proxmox and guest contents; do not repeat restoration."),
                    }
                } else if let Some(snapshot) = &op.snapshot {
                    if provider
                        .snapshot_observed(&op.target, snapshot, op.created_at)
                        .await?
                    {
                        (Phase::Succeeded, "Task completed and the complete named disk snapshot was independently observed.")
                    } else {
                        (Phase::Uncertain, "Task completed, but the reviewed snapshot could not be verified. Inspect it in Proxmox; do not repeat creation.")
                    }
                } else if provider.power(&op.target).await? == op.action.after() {
                    (
                        Phase::Succeeded,
                        "Task completed and the expected power state was observed.",
                    )
                } else {
                    (Phase::Uncertain,"The task completed, but the current power state differs. Refresh to inspect it again.")
                }
            }
            ("stopped", Some(value)) if !value.trim().is_empty() => (
                Phase::Failed,
                "Proxmox reported task failure. Inspect its log in Proxmox for details.",
            ),
            _ => return Err("Proxmox returned an unsupported task status.".into()),
        };
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|v| v.id == id && v.endpoint == endpoint)
                .ok_or(INVALID)?;
            // A slower earlier read must not regress a terminal observation.
            if !saved.phase.terminal()
                && !matches!(
                    saved.phase,
                    Phase::Cloned
                        | Phase::ResourcesConfigured
                        | Phase::DiskConfigured
                        | Phase::CloudInitConfigured
                )
            {
                if phase == Phase::Cloned {
                    saved.creation.as_mut().ok_or(INVALID)?.efi_volume = cloned_efi_volume;
                }
                saved.phase = phase;
                saved.note = note.into();
            }
            Ok(saved.clone())
        })
    }
}

#[tauri::command]
pub async fn prepare_proxmox_action(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    target: Target,
    action: Action,
) -> Result<Operation, String> {
    state.prepare_action(connection_id, target, action).await
}
#[tauri::command]
pub async fn confirm_proxmox_action(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_action(connection_id, &operation_id, confirmed)
        .await
}
#[tauri::command]
pub async fn read_proxmox_action(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state.read_action(connection_id, &operation_id).await
}
#[tauri::command]
pub fn list_proxmox_actions(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
) -> Result<Vec<Operation>, String> {
    let provider = state.provider(connection_id)?;
    let endpoint = provider.endpoint.to_string();
    state.journal.edit(|ops| {
        Ok(ops
            .iter()
            .filter(|op| op.endpoint == endpoint)
            .rev()
            .cloned()
            .collect())
    })
}
#[tauri::command]
pub fn cancel_proxmox_action(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    let provider = state.provider(connection_id)?;
    let endpoint = provider.endpoint.to_string();
    state.journal.edit(|ops| {
        let op = ops
            .iter_mut()
            .find(|op| op.id == operation_id && op.endpoint == endpoint)
            .ok_or(INVALID)?;
        if op.phase == Phase::Review {
            op.phase = Phase::Cancelled;
            op.note = "Review cancelled; no action was submitted.".into();
        }
        Ok(op.clone())
    })
}
impl DirectProxmox {
    async fn acknowledge_action(
        &self,
        connection_id: u64,
        operation_id: &str,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Confirm that you checked this machine and its tasks in Proxmox. The original outcome will remain unknown.".into());
        }
        let provider = self.provider(connection_id)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, operation_id)?;
        if op.phase != Phase::Uncertain {
            return Err(INVALID.into());
        }
        if let Some(upid) = &op.upid {
            let task: Task = provider
                .get(&["nodes", &op.target.node, "tasks", upid, "status"], &[])
                .await?;
            if task.node != op.target.node
                || task.upid != *upid
                || task.status != "stopped"
                || task
                    .exitstatus
                    .as_ref()
                    .is_none_or(|value| value.trim().is_empty())
            {
                return Err(
                    "The task is still running or cannot be verified. Keep tracking it.".into(),
                );
            }
        }
        let power = provider.power(&op.target).await?;
        self.provider(connection_id)?;
        self.journal.edit(|ops|{
            let op=ops.iter_mut().find(|op|op.id==operation_id && op.endpoint==endpoint).ok_or(INVALID)?;
            if op.phase!=Phase::Uncertain {return Err(INVALID.into());}
            op.phase=Phase::Acknowledged;
            op.note=format!("Tracking ended after explicit user review; the original outcome remains unknown. Observed power state: {power}. No action was resubmitted.");
            Ok(op.clone())
        })
    }

    async fn attach_task(
        &self,
        connection_id: u64,
        operation_id: String,
        upid: String,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Confirm that this is the matching task from Proxmox.".into());
        }
        let provider = self.provider(connection_id)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, &operation_id)?;
        if op.phase != Phase::Uncertain || op.upid.is_some() || !matches_task(&op, &upid) {
            return Err(INVALID.into());
        }
        let fields: Vec<_> = upid.split(':').collect();
        let started = u64::from_str_radix(fields[4], 16).map_err(|_| INVALID)?;
        if started < op.created_at.saturating_sub(300) || started > now() + 300 {
            return Err(INVALID.into());
        }
        let task: Task = provider
            .get(&["nodes", &op.target.node, "tasks", &upid, "status"], &[])
            .await?;
        if task.node != op.target.node || task.upid != upid {
            return Err(INVALID.into());
        }
        self.provider(connection_id)?;
        self.journal.edit(|ops| {
            let op = ops
                .iter_mut()
                .find(|op| op.id == operation_id && op.endpoint == endpoint)
                .ok_or(INVALID)?;
            if op.phase != Phase::Uncertain || op.upid.is_some() {
                return Err(INVALID.into());
            }
            op.upid = Some(upid);
            op.phase = Phase::Running;
            op.note = "Task attached after explicit review. Refresh to read its result.".into();
            Ok(op.clone())
        })
    }
}

#[tauri::command]
pub async fn acknowledge_proxmox_action(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .acknowledge_action(connection_id, &operation_id, confirmed)
        .await
}

#[tauri::command]
pub async fn attach_proxmox_task(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    upid: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .attach_task(connection_id, operation_id, upid, confirmed)
        .await
}
impl DirectProxmox {
    fn clear_history(&self, connection: u64, confirmed: bool) -> Result<(), String> {
        if !confirmed {
            return Err("Confirm clearing completed action history.".into());
        }
        let endpoint = self.provider(connection)?.endpoint.to_string();
        self.journal.access(|saved| {
            let records = &saved.environments;
            saved.operations.retain(|op| {
                op.endpoint != endpoint
                    || (!environments::cleanup_retired(records, op)
                        && (!op.phase.terminal() || creation_recovery::retain(op)))
            });
            Ok(())
        })
    }
}
#[tauri::command]
pub fn clear_proxmox_history(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    confirmed: bool,
) -> Result<(), String> {
    state.clear_history(connection_id, confirmed)
}

#[cfg(test)]
mod tests;

#[tauri::command]
pub async fn prepare_proxmox_restore(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    target: Target,
    snapshot_name: String,
) -> Result<Operation, String> {
    state
        .prepare_restore(connection_id, target, &snapshot_name)
        .await
}

#[tauri::command]
pub async fn confirm_proxmox_restore(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    confirmed: bool,
    data_loss_accepted: bool,
) -> Result<Operation, String> {
    state
        .confirm_action_with_consent(connection_id, &operation_id, confirmed, data_loss_accepted)
        .await
}

#[tauri::command]
pub async fn confirm_proxmox_creation(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_review(connection_id, &operation_id, confirmed, false, true)
        .await
}

pub(crate) mod resources;

pub(crate) mod disk;

pub(crate) mod drift;

pub(crate) mod cloud_init;

pub(crate) mod post_snapshot;

pub(crate) mod provisioned;

pub(crate) mod workflow;

pub(crate) mod environments;

pub(crate) mod deletion;

pub(crate) mod creation_recovery;
