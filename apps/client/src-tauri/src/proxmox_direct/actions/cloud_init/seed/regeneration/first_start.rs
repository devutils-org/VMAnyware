//! Reviewed first boot; task OK and running power are not guest readiness.
use super::*;

const UNKNOWN_START:&str="First-start outcome is unknown. Do not start again. Inspect Proxmox and attach the matching target start task.";
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StartPhase {
    Review,
    Submitting,
    Running,
    Started,
    Uncertain,
    Failed,
    Cancelled,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FirstStart {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::proxmox_direct::actions) guest_network: Option<guest_network::GuestNetwork>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    network_check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::proxmox_direct::actions) cloud_probe:
        Option<guest_network::cloud_probe::CloudProbe>,
    pub(in crate::proxmox_direct::actions) id: String,
    pub(in crate::proxmox_direct::actions) phase: StartPhase,
    expected: SeedInspection,
    expires_at: u64,
    launch: String,
    connection: u64,
    submitted_at: Option<u64>,
    upid: Option<String>,
}
impl FirstStart {
    pub(in crate::proxmox_direct::actions) fn without_network_observation(&mut self) {
        self.guest_network = None;
        self.network_check = None;
    }
    pub(in crate::proxmox_direct::actions) fn retained_digest<'a>(
        &'a self,
        op: &'a Operation,
    ) -> &'a str {
        op.post_snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.accepted_digest())
            .unwrap_or(self.expected.config_digest.as_str())
    }

    pub(in crate::proxmox_direct::actions) fn valid(&self, target: &Target) -> bool {
        uuid::Uuid::parse_str(&self.id).is_ok()
            && self.expected.valid()
            && self.cloud_probe.as_ref().is_none_or(|probe| {
                self.phase == StartPhase::Started && probe.valid(&self.expected.config_digest)
            })
            && self
                .network_check
                .as_ref()
                .is_none_or(|id| uuid::Uuid::parse_str(id).is_ok())
            && self.guest_network.as_ref().is_none_or(|network| {
                self.phase == StartPhase::Started && self.network_check.is_some() && network.valid()
            })
            && (matches!(self.phase, StartPhase::Review | StartPhase::Cancelled)
                == self.submitted_at.is_none())
            && self
                .upid
                .as_ref()
                .is_none_or(|upid| matches_upid(&target.node, "qmstart", target.vmid, upid))
            && (!matches!(self.phase, StartPhase::Running | StartPhase::Started)
                || self.upid.is_some())
            && (!matches!(self.phase, StartPhase::Review | StartPhase::Cancelled)
                || self.upid.is_none())
    }
    pub(in crate::proxmox_direct::actions) fn can_inspect(&self) -> bool {
        self.phase == StartPhase::Cancelled
    }
    pub(in crate::proxmox_direct::actions) fn recover(
        &mut self,
        launch: &str,
    ) -> Option<&'static str> {
        if self.phase == StartPhase::Review && (self.launch != launch || self.expires_at < now()) {
            self.phase = StartPhase::Cancelled;
            return Some("First-start review expired without dispatch.");
        }
        if self.phase == StartPhase::Submitting && self.launch != launch {
            self.phase = StartPhase::Uncertain;
            return Some(UNKNOWN_START);
        }
        None
    }
}
impl Provider {
    async fn first_start_preflight(&self, op: &Operation) -> Result<SeedInspection, String> {
        let regen = op
            .cloud_init
            .as_ref()
            .and_then(|step| step.regeneration.as_ref())
            .ok_or(INVALID)?;
        if !regen.verified() {
            return Err(
                "Seed regeneration must be acknowledged and verified before first start.".into(),
            );
        }
        let fresh = self.inspect_seed(op).await?;
        if !regen.expected.same_content(&fresh) {
            return Err("Configuration or generated previews changed after seed regeneration. Do not start this creation.".into());
        }
        Ok(fresh)
    }
    async fn dispatch_first_start(&self, op: &Operation) -> Result<String, String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.extend([
            "api2",
            "json",
            "nodes",
            &op.target.node,
            "qemu",
            &op.target.vmid.to_string(),
            "status",
            "start",
        ]);
        let response = self
            .client
            .post(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body("")
            .send()
            .await
            .map_err(|_| UNKNOWN_START)?;
        let upid: String = Self::decode(response).await?;
        if !matches_upid(&op.target.node, "qmstart", op.target.vmid, &upid) {
            return Err(UNKNOWN_START.into());
        }
        Ok(upid)
    }
    async fn started_creation(&self, op: &Operation, stage: &FirstStart) -> bool {
        let Some(creation) = op.creation.as_ref() else {
            return false;
        };
        let Ok(config) = creation
            .owned_clone_config_with_power(self, "running")
            .await
        else {
            return false;
        };
        config.get("digest").and_then(Value::as_str)
            == Some(
                op.post_snapshot
                    .as_ref()
                    .and_then(|snapshot| snapshot.accepted_digest())
                    .unwrap_or(stage.expected.config_digest.as_str()),
            )
            && self.require_no_pending(op).await.is_ok()
    }
}
impl DirectProxmox {
    pub(in crate::proxmox_direct::actions) async fn prepare_first_start(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        if op
            .first_start
            .as_ref()
            .is_some_and(|stage| stage.phase != StartPhase::Cancelled)
        {
            return Err(
                "Read the retained first-start stage; another start is not allowed.".into(),
            );
        }
        let expected = provider.first_start_preflight(&op).await?;
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;
            if saved.first_start.as_ref().is_some_and(|stage|stage.phase!=StartPhase::Cancelled){return Err(INVALID.into());}
            saved.first_start=Some(FirstStart{cloud_probe:None,guest_network:None,network_check:None,id:uuid::Uuid::new_v4().to_string(),phase:StartPhase::Review,expected,expires_at:now()+crate::proxmox_direct::actions::PROVISIONING_REVIEW_SECONDS,launch:self.journal.launch.clone(),connection,submitted_at:None,upid:None});
            saved.note="Review first start of the configured owned clone. Guest readiness will require separate checks.".into();Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn confirm_first_start(
        &self,
        connection: u64,
        id: &str,
        stage_id: &str,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Explicitly approve first start of this configured clone.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.first_start.as_ref().ok_or(INVALID)?;
        if stage.id != stage_id {
            return Err(INVALID.into());
        }
        if stage.phase != StartPhase::Review {
            return Ok(op);
        }
        if stage.launch != self.journal.launch
            || stage.connection != connection
            || stage.expires_at < now()
        {
            return Err(INVALID.into());
        }
        let fresh = provider.first_start_preflight(&op).await?;
        if !stage.expected.same_content(&fresh) {
            return Err("First-start inputs changed after review.".into());
        }
        self.provider(connection)?;
        let (op, claimed) = self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved.first_start.as_mut().ok_or(INVALID)?;
            if current.id != stage_id {
                return Err(INVALID.into());
            }
            if current.phase != StartPhase::Review {
                return Ok((saved.clone(), false));
            }
            if current.launch != self.journal.launch
                || current.connection != connection
                || current.expires_at < now()
            {
                return Err(INVALID.into());
            }
            current.phase = StartPhase::Submitting;
            current.submitted_at = Some(now());
            saved.note = "First-start dispatch recorded. Do not resend.".into();
            Ok((saved.clone(), true))
        })?;
        if !claimed {
            return Ok(op);
        }
        let result = provider.dispatch_first_start(&op).await;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;let current=saved.first_start.as_mut().ok_or(INVALID)?;
            if current.id!=stage_id{return Err(INVALID.into());}
            if matches!(current.phase,StartPhase::Submitting|StartPhase::Uncertain) && current.upid.is_none() {
                match result {Ok(upid)=>{current.upid=Some(upid);current.phase=StartPhase::Running;saved.note="First-start task accepted. Read its result; guest readiness remains unverified.".into();},Err(_)=>{current.phase=StartPhase::Uncertain;saved.note=UNKNOWN_START.into();}}
            }
            Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn read_first_start(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.first_start.as_ref().ok_or(INVALID)?;
        if matches!(
            stage.phase,
            StartPhase::Review | StartPhase::Cancelled | StartPhase::Started | StartPhase::Failed
        ) {
            return Ok(op);
        }
        let Some(upid) = stage.upid.as_ref() else {
            return self.journal.edit(|ops| {
                let saved = ops
                    .iter_mut()
                    .find(|saved| saved.id == id && saved.endpoint == endpoint)
                    .ok_or(INVALID)?;
                let current = saved.first_start.as_mut().ok_or(INVALID)?;
                if current.id == stage.id
                    && current.phase == StartPhase::Submitting
                    && current.upid.is_none()
                {
                    current.phase = StartPhase::Uncertain;
                    saved.note = UNKNOWN_START.into();
                }
                Ok(saved.clone())
            });
        };
        let task: Task = provider
            .get(&["nodes", &op.target.node, "tasks", upid, "status"], &[])
            .await?;
        if task.node != op.target.node || task.upid != *upid {
            return Err(INVALID.into());
        }
        let (phase, note) = match (task.status.as_str(), task.exitstatus.as_deref()) {
            ("running", None) => (StartPhase::Running, "First-start task is running."),
            ("stopped", Some("OK")) => {
                if provider.started_creation(&op, stage).await {
                    (StartPhase::Started,"First-start task completed and the owned unchanged clone was observed running. Guest network, SSH, Cloud-Init completion and readiness remain unverified.")
                } else {
                    (StartPhase::Uncertain,"Start task completed but the owned unchanged running clone could not be verified. Do not start again.")
                }
            }
            ("stopped", Some(value)) if !value.trim().is_empty() => (
                StartPhase::Failed,
                "First-start task failed. Inspect Proxmox; no automatic retry or cleanup.",
            ),
            _ => return Err("Unsupported first-start task status.".into()),
        };
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved.first_start.as_mut().ok_or(INVALID)?;
            if current.id != stage.id {
                return Err(INVALID.into());
            }
            if !matches!(current.phase, StartPhase::Started | StartPhase::Failed) {
                current.phase = phase;
                saved.note = note.into();
            }
            Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) fn cancel_first_start(
        &self,
        connection: u64,
        id: &str,
        stage_id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let stage = saved.first_start.as_mut().ok_or(INVALID)?;
            if stage.id != stage_id
                || !matches!(stage.phase, StartPhase::Review | StartPhase::Cancelled)
            {
                return Err(INVALID.into());
            }
            stage.phase = StartPhase::Cancelled;
            saved.note = "First-start review cancelled without dispatch.".into();
            Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn attach_first_start_task(
        &self,
        connection: u64,
        id: &str,
        stage_id: &str,
        upid: String,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err(
                "Explicitly verify this target's start task and its submission time.".into(),
            );
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.first_start.as_ref().ok_or(INVALID)?;
        if stage.id != stage_id
            || stage.phase != StartPhase::Uncertain
            || stage.upid.is_some()
            || !matches_upid(&op.target.node, "qmstart", op.target.vmid, &upid)
        {
            return Err(INVALID.into());
        }
        let stamp =
            u64::from_str_radix(upid.split(':').nth(4).ok_or(INVALID)?, 16).map_err(|_| INVALID)?;
        let submitted = stage.submitted_at.ok_or(INVALID)?;
        if stamp < submitted.saturating_sub(300) || stamp > submitted.saturating_add(300) {
            return Err(INVALID.into());
        }
        let task: Task = provider
            .get(&["nodes", &op.target.node, "tasks", &upid, "status"], &[])
            .await?;
        if task.node != op.target.node || task.upid != upid {
            return Err(INVALID.into());
        }
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved.first_start.as_mut().ok_or(INVALID)?;
            if current.id != stage_id
                || current.phase != StartPhase::Uncertain
                || current.upid.is_some()
            {
                return Err(INVALID.into());
            }
            current.upid = Some(upid);
            current.phase = StartPhase::Running;
            saved.note =
                "First-start task attached after explicit review; no start was resent.".into();
            Ok(saved.clone())
        })
    }
}
#[tauri::command]
pub async fn prepare_proxmox_first_start(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state
        .prepare_first_start(connection_id, &operation_id)
        .await
}
#[tauri::command]
pub async fn confirm_proxmox_first_start(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_first_start(connection_id, &operation_id, &stage_id, confirmed)
        .await
}
#[tauri::command]
pub async fn cancel_proxmox_first_start(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
) -> Result<Operation, String> {
    state.cancel_first_start(connection_id, &operation_id, &stage_id)
}
#[tauri::command]
pub async fn attach_proxmox_first_start_task(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
    upid: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .attach_first_start_task(connection_id, &operation_id, &stage_id, upid, confirmed)
        .await
}

pub(crate) mod guest_network;
