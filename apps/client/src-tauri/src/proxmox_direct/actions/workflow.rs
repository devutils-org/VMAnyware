//! Foreground, one-step coordinator over durable one-shot provisioning stages.
use super::*;
use cloud_init::{
    seed::regeneration::{
        self,
        first_start::{
            self,
            guest_network::cloud_probe::{self, packages},
        },
    },
    CloudInitPhase,
};
use disk::DiskPhase;
use post_snapshot::SnapshotPhase;
use resources::ResourcePhase;
use sha2::{Digest, Sha256};

const REVIEW_SECONDS: u64 = super::PROVISIONING_REVIEW_SECONDS;
const RUN_SECONDS: u64 = 1800;
const GUEST_SECONDS: u64 = 300;
const MAX_PROBES: u8 = 30;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Effects {
    policy_version: u8,
    endpoint: String,
    target: Target,
    instance_id: String,
    definition_name: String,
    definition_hash: String,
    plan_hash: String,
    template_vmid: u32,
    storage: String,
    bridge: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    firmware: Option<Box<super::super::provisioning::firmware::Firmware>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vlan_tag: Option<u16>,
    disk_device: String,
    cloud_init_device: String,
    guest_user: String,
    cpu: u16,
    #[serde(rename = "memoryMiB")]
    memory_mib: u32,
    #[serde(rename = "diskGiB")]
    disk_gib: u32,
    public_keys: Vec<String>,
    packages: Vec<String>,
    snapshot_name: Option<String>,
    max_cloud_init_checks: u8,
}
fn effects(op: &Operation) -> Result<Effects, String> {
    let creation = op.creation.as_ref().ok_or(INVALID)?;
    let definition =
        vmanyware_definition::Definition::parse(&creation.canonical_yaml).map_err(|_| INVALID)?;
    let public_keys = definition.normalized_public_keys().map_err(|_| INVALID)?;
    if definition.spec.provisioning.packages.len() > 128
        || definition
            .spec
            .provisioning
            .packages
            .iter()
            .any(|p| p.len() > 128 || !packages::valid_package(p))
    {
        return Err("The definition contains unsupported package declarations. Review the definition before provisioning.".into());
    }
    Ok(Effects {
        policy_version: 1,
        endpoint: op.endpoint.clone(),
        target: op.target.clone(),
        instance_id: creation.instance_id.clone(),
        definition_name: definition.metadata.name.clone(),
        definition_hash: definition.hash().map_err(|_| INVALID)?,
        plan_hash: creation.plan_hash.clone(),
        template_vmid: creation.source_vmid(),
        storage: creation.storage().into(),
        bridge: creation.bridge().into(),
        firmware: creation.firmware().cloned().map(Box::new),
        vlan_tag: creation.vlan_tag(),
        disk_device: creation.disk_device().into(),
        cloud_init_device: creation.cloud_init_device().into(),
        guest_user: creation.guest_user().into(),
        cpu: creation.desired_resources().cpu,
        memory_mib: creation.desired_resources().memory_mib,
        disk_gib: creation.desired_resources().disk_gib,
        public_keys,
        packages: definition.spec.provisioning.packages,
        snapshot_name: definition
            .spec
            .lifecycle
            .snapshot_after_provisioning
            .then(|| format!("vma-{}", creation.instance_id)),
        max_cloud_init_checks: MAX_PROBES,
    })
}
fn hash(effects: &Effects) -> Result<String, String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(effects).map_err(|_| INVALID)?)
    ))
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowPhase {
    Review,
    Active,
    Paused,
    Blocked,
    Complete,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Clone,
    ReadClone,
    PrepareResources,
    ApplyResources,
    PrepareDisk,
    ResizeDisk,
    ReadDisk,
    PrepareCloudInit,
    ApplyCloudInit,
    InspectSeed,
    PrepareRegeneration,
    RegenerateSeed,
    ReadRegeneration,
    PrepareStart,
    Start,
    ReadStart,
    PrepareCloudCheck,
    CheckCloudInit,
    ReadCloudCheck,
    PreparePackages,
    InstallPackages,
    ReadPackages,
    VerifyPackages,
    PrepareSnapshot,
    CreateSnapshot,
    ReadSnapshot,
    Finish,
    Blocked,
    Complete,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Workflow {
    id: String,
    phase: WorkflowPhase,
    effects: Effects,
    effects_hash: String,
    review_expires_at: u64,
    run_deadline: Option<u64>,
    guest_deadline: Option<u64>,
    probe_deadline: Option<u64>,
    probe_attempts: u8,
    launch: String,
    connection: u64,
    approved: bool,
    busy: Option<String>,
    step: Step,
    message: String,
}
impl Workflow {
    pub(super) fn executing(&self) -> bool {
        self.phase == WorkflowPhase::Active || self.busy.is_some()
    }
    pub(super) fn valid(&self, op: &Operation) -> bool {
        op.action == Action::Create
            && uuid::Uuid::parse_str(&self.id).is_ok()
            && effects(op).is_ok_and(|e| e == self.effects)
            && hash(&self.effects).is_ok_and(|h| h == self.effects_hash)
            && self.probe_attempts <= MAX_PROBES
            && self.message.len() <= 2048
            && self
                .busy
                .as_ref()
                .is_none_or(|b| uuid::Uuid::parse_str(b).is_ok())
            && (!matches!(self.phase, WorkflowPhase::Active | WorkflowPhase::Complete)
                || (self.approved && self.run_deadline.is_some()))
            && (self.phase != WorkflowPhase::Complete || op.phase == Phase::Provisioned)
    }
    pub(super) fn recover(&mut self, launch: &str) {
        if matches!(self.phase, WorkflowPhase::Active | WorkflowPhase::Review)
            && (self.launch != launch
                || if self.phase == WorkflowPhase::Review {
                    self.review_expires_at < now()
                } else {
                    self.run_deadline.is_none_or(|d| d < now())
                })
        {
            self.phase = WorkflowPhase::Paused;
            self.message = "Execution approval expired or the app restarted. Inspect retained stages and review remaining execution again.".into();
        }
        if self.launch != launch {
            self.busy = None;
        }
    }
}
fn next(op: &Operation) -> Step {
    match op.phase {
        Phase::Review => return Step::Clone,
        Phase::Submitting | Phase::Running => return Step::ReadClone,
        Phase::Provisioned => return Step::Complete,
        Phase::Cloned => {
            return match op.resources.as_ref().map(|s| &s.phase) {
                None | Some(ResourcePhase::Cancelled) => Step::PrepareResources,
                Some(ResourcePhase::Review) => Step::ApplyResources,
                _ => Step::Blocked,
            }
        }
        Phase::ResourcesConfigured => {
            return match op.disk.as_ref().map(|s| &s.phase) {
                None | Some(DiskPhase::Cancelled) => Step::PrepareDisk,
                Some(DiskPhase::Review) => Step::ResizeDisk,
                Some(DiskPhase::Running) => Step::ReadDisk,
                _ => Step::Blocked,
            }
        }
        Phase::DiskConfigured => {
            return match op.cloud_init.as_ref().map(|s| &s.phase) {
                None | Some(CloudInitPhase::Cancelled) => Step::PrepareCloudInit,
                Some(CloudInitPhase::Review) => Step::ApplyCloudInit,
                _ => Step::Blocked,
            }
        }
        Phase::CloudInitConfigured => {}
        _ => return Step::Blocked,
    }
    let Some(cloud) = &op.cloud_init else {
        return Step::Blocked;
    };
    match cloud.regeneration.as_ref().map(|s| &s.phase) {
        None | Some(regeneration::RegenerationPhase::Cancelled) => {
            return if cloud.seed.is_none() {
                Step::InspectSeed
            } else {
                Step::PrepareRegeneration
            }
        }
        Some(regeneration::RegenerationPhase::Review) => return Step::RegenerateSeed,
        Some(regeneration::RegenerationPhase::Acknowledged) => return Step::ReadRegeneration,
        Some(regeneration::RegenerationPhase::Verified) => {}
        _ => return Step::Blocked,
    }
    let start = match &op.first_start {
        None => return Step::PrepareStart,
        Some(start) => start,
    };
    match start.phase {
        first_start::StartPhase::Cancelled => return Step::PrepareStart,
        first_start::StartPhase::Review => return Step::Start,
        first_start::StartPhase::Running => return Step::ReadStart,
        first_start::StartPhase::Started => {}
        _ => return Step::Blocked,
    }
    match start.cloud_probe.as_ref().map(|s| &s.phase) {
        None
        | Some(cloud_probe::ProbePhase::Cancelled | cloud_probe::ProbePhase::WaitingCloudInit) => {
            return Step::PrepareCloudCheck
        }
        Some(cloud_probe::ProbePhase::Review) => return Step::CheckCloudInit,
        Some(cloud_probe::ProbePhase::Pending) => return Step::ReadCloudCheck,
        Some(cloud_probe::ProbePhase::Clean) => {}
        _ => return Step::Blocked,
    }
    match op.packages.as_ref().map(|s| &s.phase) {
        None | Some(packages::PackagePhase::Cancelled) => return Step::PreparePackages,
        Some(packages::PackagePhase::Review) => return Step::InstallPackages,
        Some(packages::PackagePhase::Installing | packages::PackagePhase::Verifying) => {
            return Step::ReadPackages
        }
        Some(packages::PackagePhase::AwaitingVerification) => return Step::VerifyPackages,
        Some(packages::PackagePhase::Verified | packages::PackagePhase::NoPackages) => {}
        _ => return Step::Blocked,
    }
    match op.post_snapshot.as_ref().map(|s| &s.phase) {
        None | Some(SnapshotPhase::Cancelled) => Step::PrepareSnapshot,
        Some(SnapshotPhase::Review) => Step::CreateSnapshot,
        Some(SnapshotPhase::Running) => Step::ReadSnapshot,
        Some(SnapshotPhase::Verified | SnapshotPhase::NotRequested) => Step::Finish,
        _ => Step::Blocked,
    }
}
impl DirectProxmox {
    pub(super) fn prepare_workflow(&self, connection: u64, id: &str) -> Result<Operation, String> {
        let endpoint = self.provider(connection)?.endpoint.to_string();
        self.journal.edit(|ops| {
            let op = ops.iter_mut().find(|o| o.id == id && o.endpoint == endpoint).ok_or(INVALID)?;
            if op.workflow.as_ref().is_some_and(|w| w.busy.is_some() || w.phase == WorkflowPhase::Active)
                || !matches!(op.phase, Phase::Review | Phase::Cloned | Phase::ResourcesConfigured | Phase::DiskConfigured | Phase::CloudInitConfigured) {
                return Err("Pause active execution and inspect its retained state before reviewing remaining effects.".into());
            }
            let effects = effects(op)?;
            let step = next(op);
            if step == Step::Blocked { return Err("Resolve the retained uncertain or failed stage before approving further execution. Nothing was resent.".into()); }
            op.workflow = Some(Box::new(Workflow {
                id: uuid::Uuid::new_v4().to_string(), phase: WorkflowPhase::Review,
                effects_hash: hash(&effects)?, effects, review_expires_at: if op.phase == Phase::Review { op.expires_at.min(now() + REVIEW_SECONDS) } else { now() + REVIEW_SECONDS },
                run_deadline: None, guest_deadline: None, probe_deadline: None, probe_attempts: 0,
                launch: self.journal.launch.clone(), connection, approved: false, busy: None, step,
                message: "Review all effects for this exact instance before foreground execution.".into(),
            }));
            Ok(op.clone())
        })
    }
    pub(super) fn approve_workflow(
        &self,
        connection: u64,
        id: &str,
        workflow_id: &str,
        effects_hash: &str,
        confirmed: bool,
        default_user_confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed || !default_user_confirmed {
            return Err(
                "Approve the complete reviewed plan and attest the image's default guest user."
                    .into(),
            );
        }
        let endpoint = self.provider(connection)?.endpoint.to_string();
        self.journal.edit(|ops| {
            let op = ops.iter_mut().find(|o| o.id == id && o.endpoint == endpoint).ok_or(INVALID)?;
            let flow = op.workflow.as_mut().ok_or(INVALID)?;
            if flow.id != workflow_id || flow.effects_hash != effects_hash { return Err(INVALID.into()); }
            if flow.phase != WorkflowPhase::Review { return Ok(op.clone()); }
            if flow.launch != self.journal.launch || flow.connection != connection || flow.review_expires_at < now() || op.phase.terminal() {
                flow.phase = WorkflowPhase::Paused;
                flow.message = "Review expired or the connection changed. Review remaining execution; an expired unsubmitted clone requires a fresh creation plan.".into();
                return Ok(op.clone());
            }
            flow.approved = true; flow.phase = WorkflowPhase::Active; flow.run_deadline = Some(now() + RUN_SECONDS);
            flow.message = "Foreground execution approved. Pausing prevents subsequent steps; accepted provider work continues.".into();
            Ok(op.clone())
        })
    }
    pub(super) fn pause_workflow(
        &self,
        connection: u64,
        id: &str,
        workflow_id: &str,
    ) -> Result<Operation, String> {
        let endpoint = self.provider(connection)?.endpoint.to_string();
        self.journal.edit(|ops| {
            let op = ops.iter_mut().find(|o| o.id == id && o.endpoint == endpoint).ok_or(INVALID)?;
            let flow = op.workflow.as_mut().ok_or(INVALID)?;
            if flow.id != workflow_id { return Err(INVALID.into()); }
            if flow.phase != WorkflowPhase::Complete {
                flow.phase = WorkflowPhase::Paused;
                flow.message = "Execution paused. An in-flight request or accepted provider task may still finish. Review remaining execution to continue.".into();
            }
            Ok(op.clone())
        })
    }
    pub(super) async fn advance_workflow(
        &self,
        connection: u64,
        id: &str,
        workflow_id: &str,
    ) -> Result<Operation, String> {
        let endpoint = self.provider(connection)?.endpoint.to_string();
        let claim = uuid::Uuid::new_v4().to_string();
        let op = self.journal.edit(|ops| {
            let op = ops.iter_mut().find(|o| o.id == id && o.endpoint == endpoint).ok_or(INVALID)?;
            let step = next(op);
            let flow = op.workflow.as_mut().ok_or(INVALID)?;
            if flow.id != workflow_id || flow.busy.is_some() { return Err("Execution was superseded or another step is in progress.".into()); }
            if flow.phase != WorkflowPhase::Active { return Ok(op.clone()); }
            if flow.connection != connection || flow.launch != self.journal.launch || flow.run_deadline.is_none_or(|d| d < now()) {
                flow.phase = WorkflowPhase::Paused; flow.message = "Connection or approval changed. Review remaining execution again.".into();
                return Ok(op.clone());
            }
            if matches!(step, Step::PrepareCloudCheck | Step::CheckCloudInit | Step::ReadCloudCheck) {
                let guest_deadline = *flow.guest_deadline.get_or_insert(now() + GUEST_SECONDS);
                if guest_deadline < now() || (step != Step::ReadCloudCheck && flow.probe_attempts >= MAX_PROBES) || flow.probe_deadline.is_some_and(|d| d < now()) {
                    flow.phase = WorkflowPhase::Blocked; flow.message = "Guest/Cloud-Init observation budget ended. Inspect the guest; no further process was sent.".into();
                    return Ok(op.clone());
                }
                if step == Step::CheckCloudInit {
                    flow.probe_attempts += 1;
                    flow.probe_deadline.get_or_insert(now() + GUEST_SECONDS);
                }
            }
            flow.busy = Some(claim.clone()); flow.step = step;
            Ok(op.clone())
        })?;
        if op.workflow.as_ref().and_then(|f| f.busy.as_deref()) != Some(claim.as_str()) {
            return Ok(op);
        }
        let step = op.workflow.as_ref().ok_or(INVALID)?.step;
        let result = self.workflow_step(connection, &op, step).await;
        // Even a disconnected session must release this local claim. The next call
        // still checks its new connection and requires a fresh approval.
        self.journal.edit(|ops| {
            let saved = ops.iter_mut().find(|o| o.id == id && o.endpoint == endpoint).ok_or(INVALID)?;
            let next_step = next(saved);
            let flow = saved.workflow.as_mut().ok_or(INVALID)?;
            if flow.id != workflow_id || flow.busy.as_deref() != Some(claim.as_str()) { return Err(INVALID.into()); }
            flow.busy = None; flow.step = next_step;
            if flow.phase == WorkflowPhase::Active {
                if saved.phase == Phase::Provisioned {
                    flow.phase = WorkflowPhase::Complete; flow.message = "Provisioning completed. SSH remains a separate explicit connection.".into();
                } else if next_step == Step::Blocked {
                    flow.phase = WorkflowPhase::Blocked; flow.message = "A retained stage needs inspection. Read or attach its matching task; no uncertain action will be repeated.".into();
                } else if result.is_err() && step != Step::PrepareCloudCheck {
                    flow.phase = WorkflowPhase::Paused;
                    flow.message = "A step could not be verified. Inspect retained state and review remaining execution; no automatic retry was made.".into();
                } else if result.is_err() {
                    flow.message = "Waiting for owned guest network/agent within the five-minute observation budget. No guest command sent.".into();
                } else { flow.message = "Step recorded. Foreground execution will continue from retained evidence.".into(); }
            }
            Ok(saved.clone())
        })
    }
    async fn workflow_step(
        &self,
        connection: u64,
        op: &Operation,
        step: Step,
    ) -> Result<Operation, String> {
        let id = op.id.as_str();
        match step {
            Step::Clone => self.confirm_review(connection, id, true, false, true).await,
            Step::ReadClone => self.read_action(connection, id).await,
            Step::PrepareResources => self.prepare_resources(connection, id).await,
            Step::ApplyResources => {
                self.confirm_resources(
                    connection,
                    id,
                    &op.resources.as_ref().ok_or(INVALID)?.id,
                    true,
                )
                .await
            }
            Step::PrepareDisk => self.prepare_disk(connection, id).await,
            Step::ResizeDisk => {
                self.confirm_disk(connection, id, &op.disk.as_ref().ok_or(INVALID)?.id, true)
                    .await
            }
            Step::ReadDisk => self.read_disk(connection, id).await,
            Step::PrepareCloudInit => self.prepare_cloud_init(connection, id).await,
            Step::ApplyCloudInit => {
                self.confirm_cloud_init(
                    connection,
                    id,
                    &op.cloud_init.as_ref().ok_or(INVALID)?.id,
                    true,
                    true,
                )
                .await
            }
            Step::InspectSeed => self.inspect_cloud_init_seed(connection, id).await,
            Step::PrepareRegeneration => self.prepare_seed_regeneration(connection, id).await,
            Step::RegenerateSeed => {
                self.confirm_seed_regeneration(
                    connection,
                    id,
                    &op.cloud_init
                        .as_ref()
                        .and_then(|c| c.regeneration.as_ref())
                        .ok_or(INVALID)?
                        .id,
                    true,
                )
                .await
            }
            Step::ReadRegeneration => self.read_seed_regeneration(connection, id).await,
            Step::PrepareStart => self.prepare_first_start(connection, id).await,
            Step::Start => {
                self.confirm_first_start(
                    connection,
                    id,
                    &op.first_start.as_ref().ok_or(INVALID)?.id,
                    true,
                )
                .await
            }
            Step::ReadStart => self.read_first_start(connection, id).await,
            Step::PrepareCloudCheck => self.prepare_cloud_probe(connection, id).await,
            Step::CheckCloudInit => {
                self.confirm_cloud_probe(
                    connection,
                    id,
                    &op.first_start
                        .as_ref()
                        .and_then(|s| s.cloud_probe.as_ref())
                        .ok_or(INVALID)?
                        .id,
                    true,
                )
                .await
            }
            Step::ReadCloudCheck => self.read_cloud_probe(connection, id).await,
            Step::PreparePackages => self.prepare_packages(connection, id).await,
            Step::InstallPackages | Step::VerifyPackages => {
                self.confirm_packages(
                    connection,
                    id,
                    &op.packages.as_ref().ok_or(INVALID)?.id,
                    true,
                    step == Step::VerifyPackages,
                )
                .await
            }
            Step::ReadPackages => self.read_packages(connection, id).await,
            Step::PrepareSnapshot => self.prepare_post_snapshot(connection, id).await,
            Step::CreateSnapshot => {
                self.confirm_post_snapshot(
                    connection,
                    id,
                    &op.post_snapshot.as_ref().ok_or(INVALID)?.id,
                    true,
                )
                .await
            }
            Step::ReadSnapshot => self.read_post_snapshot(connection, id).await,
            Step::Finish => self.finish_provisioning(connection, id).await,
            Step::Complete | Step::Blocked => Ok(op.clone()),
        }
    }
}

#[tauri::command]
pub fn prepare_proxmox_workflow(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state.prepare_workflow(connection_id, &operation_id)
}
#[tauri::command]
pub fn approve_proxmox_workflow(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    workflow_id: String,
    effects_hash: String,
    confirmed: bool,
    default_user_confirmed: bool,
) -> Result<Operation, String> {
    state.approve_workflow(
        connection_id,
        &operation_id,
        &workflow_id,
        &effects_hash,
        confirmed,
        default_user_confirmed,
    )
}
#[tauri::command]
pub fn pause_proxmox_workflow(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    workflow_id: String,
) -> Result<Operation, String> {
    state.pause_workflow(connection_id, &operation_id, &workflow_id)
}
#[tauri::command]
pub async fn advance_proxmox_workflow(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    workflow_id: String,
) -> Result<Operation, String> {
    state
        .advance_workflow(connection_id, &operation_id, &workflow_id)
        .await
}
