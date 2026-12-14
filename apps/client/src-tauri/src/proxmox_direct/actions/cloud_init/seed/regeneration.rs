//! One reviewed regeneration request; preview reads cannot prove a lost request.
use super::*;

const UNCERTAIN: &str = "Seed regeneration outcome is unknown. Generated previews cannot prove that the attached seed was regenerated. Do not resend or start this creation.";
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RegenerationPhase {
    Review,
    Submitting,
    Acknowledged,
    Verified,
    Uncertain,
    Cancelled,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Regeneration {
    pub(in crate::proxmox_direct::actions) id: String,
    pub(in crate::proxmox_direct::actions) phase: RegenerationPhase,
    expected: SeedInspection,
    expires_at: u64,
    launch: String,
    connection: u64,
    confirmed: bool,
}
impl Regeneration {
    pub(in crate::proxmox_direct::actions) fn verified(&self) -> bool {
        self.phase == RegenerationPhase::Verified
    }
    pub(in crate::proxmox_direct::actions) fn valid(&self) -> bool {
        uuid::Uuid::parse_str(&self.id).is_ok()
            && self.expected.valid()
            && (matches!(
                self.phase,
                RegenerationPhase::Review | RegenerationPhase::Cancelled
            ) || self.confirmed)
    }
    pub(super) fn can_inspect(&self) -> bool {
        matches!(
            self.phase,
            RegenerationPhase::Cancelled | RegenerationPhase::Verified
        )
    }
    pub(in crate::proxmox_direct::actions) fn recover(
        &mut self,
        launch: &str,
    ) -> Option<&'static str> {
        if self.phase == RegenerationPhase::Review
            && (self.launch != launch || self.expires_at < now())
        {
            self.phase = RegenerationPhase::Cancelled;
            return Some("Seed regeneration review expired without dispatch.");
        }
        if self.phase == RegenerationPhase::Submitting && self.launch != launch {
            self.phase = RegenerationPhase::Uncertain;
            return Some(UNCERTAIN);
        }
        None
    }
}
impl Provider {
    async fn put_seed_regeneration(&self, op: &Operation) -> Result<(), String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.extend([
            "api2",
            "json",
            "nodes",
            &op.target.node,
            "qemu",
            &op.target.vmid.to_string(),
            "cloudinit",
        ]);
        // Endpoint accepts no digest or task ID. Pre/post checks do not provide CAS.
        let response = self
            .client
            .put(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body("")
            .send()
            .await
            .map_err(|_| UNCERTAIN)?;
        let value: Value = Self::decode(response).await?;
        if !value.is_null() {
            return Err(UNCERTAIN.into());
        }
        Ok(())
    }
}
impl DirectProxmox {
    pub(in crate::proxmox_direct::actions) async fn prepare_seed_regeneration(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let step = op.cloud_init.as_ref().ok_or(INVALID)?;
        if step
            .regeneration
            .as_ref()
            .is_some_and(|stage| stage.phase != RegenerationPhase::Cancelled)
        {
            return Err(
                "Read the retained regeneration stage; another dispatch is not allowed.".into(),
            );
        }
        let previous = step
            .seed
            .as_ref()
            .ok_or("Inspect generated Cloud-Init previews before reviewing regeneration.")?;
        let expected = provider.inspect_seed(&op).await?;
        if !previous.same_content(&expected) {
            return Err(
                "Generated previews changed. Inspect them again before reviewing regeneration."
                    .into(),
            );
        }
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let step = saved.cloud_init.as_mut().ok_or(INVALID)?;
            if step
                .regeneration
                .as_ref()
                .is_some_and(|stage| stage.phase != RegenerationPhase::Cancelled)
                || !step
                    .seed
                    .as_ref()
                    .is_some_and(|seed| seed.same_content(previous))
            {
                return Err(INVALID.into());
            }
            step.regeneration = Some(Regeneration {
                id: uuid::Uuid::new_v4().to_string(),
                phase: RegenerationPhase::Review,
                expected,
                expires_at: now() + crate::proxmox_direct::actions::PROVISIONING_REVIEW_SECONDS,
                launch: self.journal.launch.clone(),
                connection,
                confirmed: false,
            });
            saved.note =
                "Review regeneration of the attached Cloud-Init seed. This does not start the VM."
                    .into();
            Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn confirm_seed_regeneration(
        &self,
        connection: u64,
        id: &str,
        stage_id: &str,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Explicitly approve regeneration for this stopped clone.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op
            .cloud_init
            .as_ref()
            .and_then(|step| step.regeneration.as_ref())
            .ok_or(INVALID)?;
        if stage.id != stage_id {
            return Err(INVALID.into());
        }
        if stage.phase != RegenerationPhase::Review {
            return Ok(op);
        }
        if stage.launch != self.journal.launch
            || stage.connection != connection
            || stage.expires_at < now()
        {
            return Err(INVALID.into());
        }
        let fresh = provider.inspect_seed(&op).await?;
        if !stage.expected.same_content(&fresh) {
            return Err(
                "Configuration or generated previews changed. Cancel and review again.".into(),
            );
        }
        self.provider(connection)?;
        let (op, claimed) = self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved
                .cloud_init
                .as_mut()
                .and_then(|step| step.regeneration.as_mut())
                .ok_or(INVALID)?;
            if current.id != stage_id {
                return Err(INVALID.into());
            }
            if current.phase != RegenerationPhase::Review {
                return Ok((saved.clone(), false));
            }
            if current.launch != self.journal.launch
                || current.connection != connection
                || current.expires_at < now()
            {
                return Err(INVALID.into());
            }
            current.confirmed = true;
            current.phase = RegenerationPhase::Submitting;
            saved.note = "Seed regeneration dispatch recorded. Do not resend.".into();
            Ok((saved.clone(), true))
        })?;
        if !claimed {
            return Ok(op);
        }
        let accepted = provider.put_seed_regeneration(&op).await.is_ok();
        // Persist an explicit null acknowledgement before any post-check. Without
        // this evidence, later preview equality must never promote uncertainty.
        let saved = self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved
                .cloud_init
                .as_mut()
                .and_then(|step| step.regeneration.as_mut())
                .ok_or(INVALID)?;
            if current.id != stage_id {
                return Err(INVALID.into());
            }
            if matches!(
                current.phase,
                RegenerationPhase::Submitting | RegenerationPhase::Uncertain
            ) {
                current.phase = if accepted {
                    RegenerationPhase::Acknowledged
                } else {
                    RegenerationPhase::Uncertain
                };
                saved.note = if accepted {
                    "Proxmox acknowledged regeneration; post-check remains pending."
                } else {
                    UNCERTAIN
                }
                .into();
            }
            Ok(saved.clone())
        })?;
        if accepted {
            self.read_seed_regeneration(connection, id).await
        } else {
            Ok(saved)
        }
    }
    pub(in crate::proxmox_direct::actions) async fn read_seed_regeneration(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op
            .cloud_init
            .as_ref()
            .and_then(|step| step.regeneration.as_ref())
            .ok_or(INVALID)?;
        if stage.phase != RegenerationPhase::Acknowledged {
            return Ok(op);
        }
        let result = provider.inspect_seed(&op).await;
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id && saved.endpoint==endpoint).ok_or(INVALID)?;
            let current=saved.cloud_init.as_mut().and_then(|step|step.regeneration.as_mut()).ok_or(INVALID)?;
            if current.id!=stage.id{return Err(INVALID.into());}
            if current.phase==RegenerationPhase::Acknowledged {
                if result.as_ref().is_ok_and(|fresh|current.expected.same_content(fresh)) {
                    current.phase=RegenerationPhase::Verified;
                    saved.note="Proxmox acknowledged seed regeneration and generated previews still match. Attached ISO bytes, guest boot and readiness remain unverified.".into();
                }else{saved.note="Regeneration was acknowledged but preview post-check did not match or could not complete. Read again; do not resend or start.".into();}
            }
            Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) fn cancel_seed_regeneration(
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
            let stage = saved
                .cloud_init
                .as_mut()
                .and_then(|step| step.regeneration.as_mut())
                .ok_or(INVALID)?;
            if stage.id != stage_id
                || !matches!(
                    stage.phase,
                    RegenerationPhase::Review | RegenerationPhase::Cancelled
                )
            {
                return Err(INVALID.into());
            }
            stage.phase = RegenerationPhase::Cancelled;
            saved.note = "Seed regeneration review cancelled without dispatch.".into();
            Ok(saved.clone())
        })
    }
}
#[tauri::command]
pub async fn prepare_proxmox_seed_regeneration(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state
        .prepare_seed_regeneration(connection_id, &operation_id)
        .await
}
#[tauri::command]
pub async fn confirm_proxmox_seed_regeneration(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_seed_regeneration(connection_id, &operation_id, &stage_id, confirmed)
        .await
}
#[tauri::command]
pub async fn cancel_proxmox_seed_regeneration(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
) -> Result<Operation, String> {
    state.cancel_seed_regeneration(connection_id, &operation_id, &stage_id)
}

pub(crate) mod first_start;
