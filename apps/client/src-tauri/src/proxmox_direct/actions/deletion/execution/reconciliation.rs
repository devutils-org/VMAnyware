//! Explicit GET-only reconciliation against the frozen deletion scope.
use super::*;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum TaskOutcome {
    Succeeded,
    Failed,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reconciliation {
    observed_at: u64,
    prior_phase: DeletePhase,
    task_outcome: TaskOutcome,
    confirmed: bool,
}
impl Reconciliation {
    pub(super) fn valid(&self, attempt: &Attempt) -> bool {
        self.confirmed
            && matches!(
                self.prior_phase,
                DeletePhase::Failed | DeletePhase::Uncertain
            )
            && attempt.phase == DeletePhase::Deleted
            && attempt.retired_at == Some(self.observed_at)
            && self.observed_at >= attempt.submitted_at
    }
}
impl Provider {
    async fn terminal_deletion_task(&self, attempt: &Attempt) -> Result<Task, String> {
        let upid = attempt
            .upid
            .as_ref()
            .ok_or("Attach the inspected deletion task before verifying absence.")?;
        let task: Task = self
            .get(
                &[
                    "nodes",
                    &attempt.review.target.node,
                    "tasks",
                    upid,
                    "status",
                ],
                &[],
            )
            .await?;
        if task.node != attempt.review.target.node
            || task.upid != *upid
            || task.status != "stopped"
            || task
                .exitstatus
                .as_ref()
                .is_none_or(|value| value.is_empty())
        {
            return Err("The exact deletion worker is not verified stopped with a terminal outcome. No retirement was recorded.".into());
        }
        Ok(task)
    }
    async fn reconcile_deletion_absence(&self, attempt: &Attempt) -> Result<TaskOutcome, String> {
        tokio::time::timeout(std::time::Duration::from_secs(25), async {
            let before = self.terminal_deletion_task(attempt).await?;
            self.deletion_absence(&attempt.review).await?;
            let after = self.terminal_deletion_task(attempt).await?;
            if before.exitstatus != after.exitstatus {return Err("Deletion task outcome changed during reconciliation; no retirement was recorded.".into());}
            Ok(if before.exitstatus.as_deref() == Some("OK") {TaskOutcome::Succeeded} else {TaskOutcome::Failed})
        }).await.map_err(|_|"Read-only deletion reconciliation timed out; absence remains unverified.")?
    }
}
impl DirectProxmox {
    pub(in crate::proxmox_direct::actions) async fn reconcile_retained_deletion(
        &self,
        connection: u64,
        instance: &str,
        attempt_id: &str,
        confirmed: bool,
    ) -> Result<environments::Summary, String> {
        if !confirmed {
            return Err("Explicitly request read-only verification of this deletion's original scope. Nothing was resent.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let check = uuid::Uuid::new_v4().to_string();
        let attempt = self.journal.access(|saved| {
            let record = saved.environments.iter_mut().find(|r|r.source.endpoint == endpoint && r.instance_id() == instance).ok_or(INVALID)?;
            let attempt = record.deletion_attempt.as_mut().ok_or(INVALID)?;
            if attempt.id != attempt_id {return Err(INVALID.into());}
            if attempt.phase == DeletePhase::Deleted {return Ok(None);}
            if !matches!(attempt.phase,DeletePhase::Failed|DeletePhase::Uncertain) || attempt.upid.is_none() {
                return Err("Read or attach the retained stopped deletion task before requesting absence reconciliation.".into());
            }
            attempt.check = Some(check.clone()); attempt.check_launch = Some(self.journal.launch.clone());
            Ok(Some(attempt.clone()))
        })?;
        let Some(attempt) = attempt else {
            return self.environment_delete_summary(&endpoint, instance);
        };
        let result = provider.reconcile_deletion_absence(&attempt).await;
        self.provider(connection)?;
        self.journal.access(|saved| {
            let record = saved.environments.iter_mut().find(|r|r.source.endpoint == endpoint && r.instance_id() == instance).ok_or(INVALID)?;
            let current = record.deletion_attempt.as_mut().ok_or(INVALID)?;
            if current.id != attempt.id || current.check.as_deref() != Some(&check) {return Err("A newer deletion observation superseded reconciliation.".into());}
            current.check = None; current.check_launch = None;
            match result {
                Err(error) => Ok(Err(error)),
                Ok(task_outcome) => {
                    let observed_at = now();
                    current.reconciliation = Some(Reconciliation { observed_at, prior_phase: attempt.phase, task_outcome, confirmed: true });
                    current.phase = DeletePhase::Deleted; current.retired_at = Some(observed_at);
                    current.note = match task_outcome {
                        TaskOutcome::Failed => "Retired by independent VM/config/volume absence and preservation checks. The recorded deletion task failed; no task success or retry was inferred.",
                        TaskOutcome::Succeeded => "Retired by explicit independent absence reconciliation after a stopped successful task. Original definition and evidence retained; no mutation was resent.",
                    }.into();
                    Ok(Ok(environments::summary(record)?))
                }
            }
        })?
    }
}
#[tauri::command]
pub async fn reconcile_proxmox_deletion(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    instance_id: String,
    attempt_id: String,
    confirmed: bool,
) -> Result<environments::Summary, String> {
    state
        .reconcile_retained_deletion(connection_id, &instance_id, &attempt_id, confirmed)
        .await
}
