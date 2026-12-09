//! One approved DELETE; all restart/uncertain recovery is read-only.
use super::*;

mod absence;
pub(crate) mod reconciliation;
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeletePhase {
    Submitting,
    Running,
    Uncertain,
    Failed,
    Deleted,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Consent {
    pub review_id: String,
    pub typed_vmid: u32,
    pub confirmed: bool,
    pub data_loss_accepted: bool,
    pub external_race_accepted: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attempt {
    id: String,
    review: Box<Review>,
    consent: Consent,
    phase: DeletePhase,
    submitted_at: u64,
    upid: Option<String>,
    retired_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reconciliation: Option<reconciliation::Reconciliation>,
    check: Option<String>,
    #[serde(default)]
    check_launch: Option<String>,
    note: String,
}
impl Attempt {
    pub(in crate::proxmox_direct::actions) fn retirement(&self) -> Option<(&str, u64)> {
        self.retired().then_some(())?;
        Some((&self.id, self.retired_at?))
    }
    pub(in crate::proxmox_direct::actions) fn retired(&self) -> bool {
        self.phase == DeletePhase::Deleted
    }
    pub(in crate::proxmox_direct::actions) fn matches_review(&self, review: &Review) -> bool {
        serde_json::to_value(&self.review).ok() == serde_json::to_value(review).ok()
    }

    pub(in crate::proxmox_direct::actions) fn blocks(&self) -> bool {
        self.phase != DeletePhase::Deleted
    }
    pub(in crate::proxmox_direct::actions) fn valid(&self, source: &Operation) -> bool {
        self.review.valid(source)
            && uuid::Uuid::parse_str(&self.id).is_ok()
            && self.consent.review_id == self.review.id
            && self.consent.typed_vmid == source.target.vmid
            && self.consent.confirmed
            && self.consent.data_loss_accepted
            && self.consent.external_race_accepted
            && self.submitted_at > 0
            && self.note.len() <= 2048
            && self.upid.as_ref().is_none_or(|u| {
                matches_upid(&source.target.node, "qmdestroy", source.target.vmid, u)
            })
            && (!matches!(
                self.phase,
                DeletePhase::Running | DeletePhase::Failed | DeletePhase::Deleted
            ) || self.upid.is_some())
            && ((self.phase == DeletePhase::Deleted) == self.retired_at.is_some())
            && self.retired_at.is_none_or(|at| at >= self.submitted_at)
            && self
                .reconciliation
                .as_ref()
                .is_none_or(|proof| proof.valid(self))
            && self
                .check
                .as_ref()
                .is_none_or(|id| uuid::Uuid::parse_str(id).is_ok())
    }
    pub(in crate::proxmox_direct::actions) fn recover(&mut self, launch: &str) {
        if self.phase == DeletePhase::Submitting && self.review.launch != launch {
            self.phase = DeletePhase::Uncertain;
            self.note="Deletion dispatch was interrupted. Inspect Proxmox and attach the matching task; never send it again.".into();
        }
        if self.check_launch.as_deref() != Some(launch) {
            self.check = None;
            self.check_launch = None;
        }
    }
}
impl Provider {
    async fn dispatch_retained_deletion(&self, target: &Target) -> Result<String, String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.extend([
            "api2",
            "json",
            "nodes",
            &target.node,
            "qemu",
            &target.vmid.to_string(),
        ]);
        url.query_pairs_mut()
            .append_pair("purge", "0")
            .append_pair("destroy-unreferenced-disks", "0");
        let response = self
            .client
            .delete(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .send()
            .await
            .map_err(|_| "Deletion reply unavailable. Do not resend.")?;
        let upid: String = Self::decode(response).await?;
        if !matches_upid(&target.node, "qmdestroy", target.vmid, &upid) {
            return Err(INVALID.into());
        }
        Ok(upid)
    }
}
impl DirectProxmox {
    pub(in crate::proxmox_direct::actions) async fn confirm_retained_deletion(
        &self,
        connection: u64,
        instance: &str,
        consent: Consent,
    ) -> Result<environments::Summary, String> {
        if !consent.confirmed || !consent.data_loss_accepted || !consent.external_race_accepted {
            return Err("Confirm this exact VM, data loss and the provider's non-atomic external-change limitation.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let (source,review,existing)=self.journal.access(|saved|{
            let record=saved.environments.iter().find(|r|r.source.endpoint==endpoint&&r.instance_id()==instance).ok_or(INVALID)?;
            if let Some(attempt)=&record.deletion_attempt {
                if attempt.consent.review_id!=consent.review_id||consent.typed_vmid!=record.source.target.vmid{return Err(INVALID.into());}
                return Ok((record.source.clone(),attempt.review.clone(),Some(environments::summary(record)?)));
            }
            let review=record.deletion.as_ref().ok_or("Prepare a fresh deletion review first.")?;
            if review.id!=consent.review_id||review.target.vmid!=consent.typed_vmid||review.launch!=self.journal.launch||review.connection!=connection||review.expires_at<now(){return Err("Deletion review expired or its target/connection changed. Review it again; nothing was submitted.".into());}
            Ok((record.source.clone(),review.clone(),None))
        })?;
        if let Some(existing) = existing {
            return Ok(existing);
        }
        // Establish full post-ACL-removal visibility before any destructive effect.
        provider.deletion_authorization(&review.target).await?;
        provider
            .deletion_inventory(&review.target, &review.scope, false)
            .await?;
        if provider.review_cleanup_or_completed(&source).await? != review.scope {
            return Err("Deletion scope changed since review. Nothing was submitted.".into());
        }
        self.provider(connection)?;
        let claim = uuid::Uuid::new_v4().to_string();
        let submitted=self.journal.access(|saved|{
            let excluded = saved.environments.iter().find(|r|r.source.endpoint==endpoint&&r.instance_id()==instance).and_then(|r|r.cleanup_operation());
            if saved.operations.iter().any(|op|op.endpoint==endpoint&&op.target.vmid==source.target.vmid&&Some(op.id.as_str())!=excluded&&environments::unfinished(op,&saved.environments))
                || saved.environments.iter().any(|r|r.source.endpoint==endpoint&&r.source.target.vmid==source.target.vmid&&r.deletion_attempt.as_ref().is_some_and(|a|a.blocks())) {return Err("This VM has an unfinished action or deletion. Read its status first.".into());}
            let record=saved.environments.iter_mut().find(|r|r.source.endpoint==endpoint&&r.instance_id()==instance).ok_or(INVALID)?;
            if let Some(attempt)=&record.deletion_attempt {return Ok(attempt.id==claim);}
            if record.deletion.as_ref().is_none_or(|r|r.id!=review.id||r.expires_at<now()) {return Err("A newer or expired review superseded deletion consent.".into());}
            record.invalidate_observation();
            record.deletion_attempt=Some(Box::new(Attempt{id:claim.clone(),review,consent,phase:DeletePhase::Submitting,submitted_at:now(),upid:None,retired_at:None,reconciliation:None,check:None,check_launch:None,note:"Deletion intent saved before its one provider request. No automatic replay is allowed.".into()}));
            Ok(true)
        })?;
        if !submitted {
            return self.environment_delete_summary(&endpoint, instance);
        }
        let result = provider.dispatch_retained_deletion(&source.target).await;
        self.journal.access(|saved|{
            let record=saved.environments.iter_mut().find(|r|r.source.endpoint==endpoint&&r.instance_id()==instance).ok_or(INVALID)?;
            let attempt=record.deletion_attempt.as_mut().ok_or(INVALID)?;
            if attempt.id!=claim{return Err(INVALID.into());}
            if attempt.upid.is_none() {
                match result {Ok(upid)=>{attempt.upid=Some(upid);attempt.phase=DeletePhase::Running;attempt.note="Deletion task accepted. VM and volume absence are not yet verified.".into();},Err(_)=>{attempt.phase=DeletePhase::Uncertain;attempt.note="Deletion outcome is unknown. Attach the inspected matching task; do not resend or clean up automatically.".into();}}
            }
            environments::summary(record)
        })
    }
    fn environment_delete_summary(
        &self,
        endpoint: &str,
        instance: &str,
    ) -> Result<environments::Summary, String> {
        self.journal.access(|saved| {
            environments::summary(
                saved
                    .environments
                    .iter()
                    .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                    .ok_or(INVALID)?,
            )
        })
    }
    pub(in crate::proxmox_direct::actions) async fn read_retained_deletion(
        &self,
        connection: u64,
        instance: &str,
    ) -> Result<environments::Summary, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let check = uuid::Uuid::new_v4().to_string();
        let attempt=self.journal.access(|saved|{
            let record=saved.environments.iter_mut().find(|r|r.source.endpoint==endpoint&&r.instance_id()==instance).ok_or(INVALID)?;
            let attempt=record.deletion_attempt.as_mut().ok_or(INVALID)?;
            if matches!(attempt.phase,DeletePhase::Deleted|DeletePhase::Failed){return Ok(None);}
            if attempt.upid.is_none(){attempt.phase=DeletePhase::Uncertain;attempt.note="No deletion task was safely retained. Inspect and attach it; never send deletion again.".into();return Ok(None);}
            attempt.check=Some(check.clone());attempt.check_launch=Some(self.journal.launch.clone());Ok(Some(attempt.clone()))
        })?;
        let Some(attempt) = attempt else {
            return self.environment_delete_summary(&endpoint, instance);
        };
        let upid = attempt.upid.as_ref().ok_or(INVALID)?;
        let task: Task = provider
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
        if task.node != attempt.review.target.node || task.upid != *upid {
            return Err(INVALID.into());
        }
        let (phase, note, retired_at) = if task.status == "running" {
            (
                DeletePhase::Running,
                "Deletion task is running; absence remains unverified.",
                None,
            )
        } else if task.status == "stopped" && task.exitstatus.as_deref() == Some("OK") {
            match provider.deletion_absence(&attempt.review).await {
                    Ok(())=>(DeletePhase::Deleted,"Deletion task and independent VM/config/volume absence checks passed. Instance retired; original definition and evidence retained.",Some(now())),
                    Err(_)=>(DeletePhase::Uncertain,"Task completed but full VM/volume absence or preservation could not be verified. Inspect and retry reads only; no deletion was resent.",None),
                }
        } else if task.status == "stopped" {
            (DeletePhase::Failed,"Deletion task failed. Inspect possible partial effects; no retry or automatic cleanup.",None)
        } else {
            (
                DeletePhase::Uncertain,
                "Unsupported deletion task state. Inspect Proxmox; do not resend.",
                None,
            )
        };
        self.provider(connection)?;
        self.journal.access(|saved| {
            let record = saved
                .environments
                .iter_mut()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .ok_or(INVALID)?;
            let current = record.deletion_attempt.as_mut().ok_or(INVALID)?;
            if current.id != attempt.id || current.check.as_deref() != Some(&check) {
                return Err("A newer deletion observation superseded this response.".into());
            }
            current.phase = phase;
            current.note = note.into();
            current.retired_at = retired_at;
            current.check = None;
            current.check_launch = None;
            environments::summary(record)
        })
    }
    pub(in crate::proxmox_direct::actions) async fn attach_retained_deletion(
        &self,
        connection: u64,
        instance: &str,
        attempt_id: &str,
        upid: String,
        confirmed: bool,
    ) -> Result<environments::Summary, String> {
        if !confirmed {
            return Err("Confirm matching target, qmdestroy action and submission time before attaching its task.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let attempt = self.journal.access(|saved| {
            let record = saved
                .environments
                .iter()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .ok_or(INVALID)?;
            record.deletion_attempt.clone().ok_or(INVALID.to_string())
        })?;
        let time = upid
            .split(':')
            .nth(4)
            .and_then(|s| u64::from_str_radix(s, 16).ok())
            .ok_or(INVALID)?;
        if attempt.id != attempt_id
            || attempt.phase != DeletePhase::Uncertain
            || attempt.upid.is_some()
            || !matches_upid(
                &attempt.review.target.node,
                "qmdestroy",
                attempt.review.target.vmid,
                &upid,
            )
            || time.abs_diff(attempt.submitted_at) > 300
        {
            return Err(INVALID.into());
        }
        let task: Task = provider
            .get(
                &[
                    "nodes",
                    &attempt.review.target.node,
                    "tasks",
                    &upid,
                    "status",
                ],
                &[],
            )
            .await?;
        if task.node != attempt.review.target.node || task.upid != upid {
            return Err(INVALID.into());
        }
        self.provider(connection)?;
        self.journal.access(|saved|{
            let record=saved.environments.iter_mut().find(|r|r.source.endpoint==endpoint&&r.instance_id()==instance).ok_or(INVALID)?;
            let current=record.deletion_attempt.as_mut().ok_or(INVALID)?;
            if current.id!=attempt_id||current.phase!=DeletePhase::Uncertain||current.upid.is_some(){return Err(INVALID.into());}
            current.upid=Some(upid);current.phase=DeletePhase::Running;current.note="Matching deletion task attached after explicit inspection. Read its result and independent absence evidence.".into();
            environments::summary(record)
        })
    }
}
#[tauri::command]
pub async fn confirm_proxmox_deletion(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    instance_id: String,
    consent: Consent,
) -> Result<environments::Summary, String> {
    state
        .confirm_retained_deletion(connection_id, &instance_id, consent)
        .await
}
#[tauri::command]
pub async fn read_proxmox_deletion(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    instance_id: String,
) -> Result<environments::Summary, String> {
    state
        .read_retained_deletion(connection_id, &instance_id)
        .await
}
#[tauri::command]
pub async fn attach_proxmox_deletion_task(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    instance_id: String,
    attempt_id: String,
    upid: String,
    confirmed: bool,
) -> Result<environments::Summary, String> {
    state
        .attach_retained_deletion(connection_id, &instance_id, &attempt_id, upid, confirmed)
        .await
}
