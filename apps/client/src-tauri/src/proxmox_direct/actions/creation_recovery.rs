//! Ephemeral read-only inspection; never cleanup consent or replay permission.
use super::*;
use cloud_init::seed::regeneration::{self, first_start};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    #[serde(skip_serializing)]
    source: Box<Operation>,
    operation_id: String,
    instance_id: String,
    target: Target,
    observed_at: u64,
    blockers: Vec<String>,
    review: Option<deletion::Review>,
}

pub(super) fn retain(op: &Operation) -> bool {
    op.action == Action::Create && op.creation_confirmed && op.phase != Phase::Provisioned
}
fn blockers(op: &Operation) -> Vec<String> {
    use cloud_init::CloudInitPhase;
    use disk::DiskPhase;
    use first_start::StartPhase;
    use post_snapshot::SnapshotPhase;
    use regeneration::RegenerationPhase;
    use resources::ResourcePhase;
    let mut result = Vec::new();
    if op.workflow.as_ref().is_some_and(|flow| flow.executing()) {
        result.push(
            "Pause guided provisioning and wait for its current request before cleanup inspection."
                .into(),
        );
    }
    if op.resources.as_ref().is_some_and(|stage| {
        matches!(
            stage.phase,
            ResourcePhase::Submitting | ResourcePhase::Uncertain
        )
    }) {
        result.push("Resolve the CPU/memory update outcome before cleanup review.".into());
    }
    if op.disk.as_ref().is_some_and(|stage| {
        matches!(
            stage.phase,
            DiskPhase::Submitting | DiskPhase::Running | DiskPhase::Uncertain
        )
    }) {
        result.push("Read or attach the disk-resize task before cleanup review.".into());
    }
    if let Some(cloud) = &op.cloud_init {
        if matches!(
            cloud.phase,
            CloudInitPhase::Submitting | CloudInitPhase::Uncertain
        ) {
            result.push("Resolve the Cloud-Init update outcome before cleanup review.".into());
        }
        if cloud.regeneration.as_ref().is_some_and(|stage| {
            matches!(
                stage.phase,
                RegenerationPhase::Submitting
                    | RegenerationPhase::Acknowledged
                    | RegenerationPhase::Uncertain
            )
        }) {
            result.push("Resolve seed regeneration before cleanup review.".into());
        }
    }
    if op.first_start.as_ref().is_some_and(|stage| {
        matches!(
            stage.phase,
            StartPhase::Submitting | StartPhase::Running | StartPhase::Uncertain
        )
    }) {
        result.push("Read or attach the first-start task before cleanup review.".into());
    }
    if op.post_snapshot.as_ref().is_some_and(|stage| {
        matches!(
            stage.phase,
            SnapshotPhase::Submitting | SnapshotPhase::Running | SnapshotPhase::Uncertain
        )
    }) {
        result.push("Read or attach the provisioning snapshot task before cleanup review.".into());
    }
    use first_start::guest_network::cloud_probe::{self, packages};
    if op
        .first_start
        .as_ref()
        .and_then(|stage| stage.cloud_probe.as_ref())
        .is_some_and(|probe| probe.phase == cloud_probe::ProbePhase::Submitting)
        || op.packages.as_ref().is_some_and(|stage| {
            matches!(
                stage.phase,
                packages::PackagePhase::SubmittingInstall
                    | packages::PackagePhase::SubmittingVerify
            )
        })
    {
        result.push("Wait for the guest execution request to finish retaining its outcome before cleanup review.".into());
    }
    // Guest processes require stopped power in the complete scope check. A saved
    // PID/output never grants cleanup permission or a new guest execution.
    result
}
impl Provider {
    async fn recovery_clone_blocker(&self, source: &Operation) -> Result<Option<String>, String> {
        let Some(upid) = &source.upid else {
            return Ok(Some("The clone task ID is missing. Inspect Proxmox and attach the matching source-template task; never clone again.".into()));
        };
        let task: Task = self
            .get(
                &["nodes", &source.target.node, "tasks", upid, "status"],
                &[],
            )
            .await?;
        if task.node != source.target.node || task.upid != *upid {
            return Err(INVALID.into());
        }
        Ok((task.status != "stopped"
            || task
                .exitstatus
                .as_ref()
                .is_none_or(|value| value.is_empty()))
        .then(|| {
            "The clone worker is not verified stopped. Read its task before cleanup review.".into()
        }))
    }
}
impl DirectProxmox {
    pub(super) async fn inspect_creation_recovery(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Inspection, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let source = self.journal.read(&endpoint, id)?;
        if !retain(&source) {
            return Err("Select a dispatched, incomplete creation; completed environments have their own deletion review.".into());
        }
        let mut blockers = blockers(&source);
        let conflict = self.journal.access(|saved| {
            Ok(saved.operations.iter().any(|op| {
                op.endpoint == endpoint
                    && op.target.vmid == source.target.vmid
                    && op.id != source.id
                    && environments::unfinished(op, &saved.environments)
            }))
        })?;
        if conflict {
            blockers
                .push("Another local action on this VM must finish before cleanup review.".into());
        }
        let result = tokio::time::timeout(std::time::Duration::from_secs(25), async {
            if let Some(blocker) = provider.recovery_clone_blocker(&source).await? {
                blockers.push(blocker);
            }
            let review = if blockers.is_empty() {
                let scope = provider.review_deletion(&source).await?;
                if let Some(blocker) = provider.recovery_clone_blocker(&source).await? {
                    blockers.push(blocker);
                    None
                } else {
                    Some(deletion::Review::observation(
                        &source,
                        scope,
                        &self.journal.launch,
                        connection,
                    )?)
                }
            } else {
                None
            };
            Ok::<_, String>((blockers, review))
        })
        .await
        .map_err(|_| "Creation recovery inspection timed out; no mutation was sent.")??;
        self.provider(connection)?;
        self.journal.access(|saved| {
            let ops = &saved.operations;
            let current = ops.iter().find(|op| op.endpoint == endpoint && op.id == source.id).ok_or(INVALID)?;
            if serde_json::to_value(current).map_err(|_| STORAGE)? != serde_json::to_value(&source).map_err(|_| STORAGE)? || ops.iter().any(|op| op.endpoint == endpoint && op.target.vmid == source.target.vmid && op.id != source.id && environments::unfinished(op, &saved.environments)) {
                return Err("Creation evidence or another local action changed during inspection. Read it again.".into());
            }
            Ok(())
        })?;
        Ok(Inspection {
            operation_id: source.id.clone(),
            instance_id: source.creation.as_ref().ok_or(INVALID)?.instance_id.clone(),
            target: source.target.clone(),
            source: Box::new(source),
            observed_at: now(),
            blockers: result.0,
            review: result.1,
        })
    }
}
#[tauri::command]
pub async fn inspect_proxmox_creation_recovery(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Inspection, String> {
    state
        .inspect_creation_recovery(connection_id, &operation_id)
        .await
}

impl Provider {
    pub(in crate::proxmox_direct::actions) async fn review_cleanup_or_completed(
        &self,
        source: &Operation,
    ) -> Result<deletion::Scope, String> {
        let incomplete = source.phase != Phase::Provisioned;
        if incomplete
            && (!blockers(source).is_empty()
                || self.recovery_clone_blocker(source).await?.is_some())
        {
            return Err(
                "Resolve all creation tasks before cleanup review; nothing was submitted.".into(),
            );
        }
        let scope = self.review_deletion(source).await?;
        if incomplete && self.recovery_clone_blocker(source).await?.is_some() {
            return Err("Clone task changed during cleanup review.".into());
        }
        Ok(scope)
    }
}
impl DirectProxmox {
    pub(super) async fn prepare_creation_cleanup(
        &self,
        connection: u64,
        id: &str,
        confirmed: bool,
    ) -> Result<Option<environments::Summary>, String> {
        let endpoint = self.provider(connection)?.endpoint.to_string();
        let existing = self.journal.access(|saved| {
            saved
                .environments
                .iter()
                .find(|r| r.source.endpoint == endpoint && r.cleanup_operation() == Some(id))
                .map(environments::summary)
                .transpose()
        })?;
        if existing.is_some() || !confirmed {
            return Ok(existing);
        }
        let mut inspection = self.inspect_creation_recovery(connection, id).await?;
        let review = inspection
            .review
            .take()
            .ok_or("Resolve inspection blockers before freezing this creation for cleanup.")?;
        self.provider(connection)?;
        self.journal.access(|saved| {
            if let Some(record) = saved
                .environments
                .iter()
                .find(|r| r.source.endpoint == endpoint && r.cleanup_operation() == Some(id))
            {
                return Ok(Some(environments::summary(record)?));
            }
            let current = saved
                .operations
                .iter()
                .find(|op| op.endpoint == endpoint && op.id == id)
                .ok_or(INVALID)?;
            if serde_json::to_value(current).map_err(|_| STORAGE)?
                != serde_json::to_value(&inspection.source).map_err(|_| STORAGE)?
                || !blockers(current).is_empty()
                || saved.operations.iter().any(|op| {
                    op.endpoint == endpoint
                        && op.target.vmid == current.target.vmid
                        && op.id != id
                        && environments::unfinished(op, &saved.environments)
                })
            {
                return Err("Creation changed before cleanup retention. Inspect it again.".into());
            }
            let record = environments::Environment::from_incomplete(current, review)?;
            let summary = environments::summary(&record)?;
            saved.environments.push(record);
            Ok(Some(summary))
        })
    }
}
#[tauri::command]
pub async fn prepare_proxmox_creation_cleanup(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    confirmed: bool,
) -> Result<Option<environments::Summary>, String> {
    state
        .prepare_creation_cleanup(connection_id, &operation_id, confirmed)
        .await
}
