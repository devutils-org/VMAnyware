//! Definition-requested disk-only snapshot; never guest consistency or readiness proof.
use super::*;
use crate::proxmox_direct::{
    provisioning::plan::CreationReview,
    snapshots::{SnapshotRequest, SnapshotReview},
};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotPhase {
    NotRequested,
    Review,
    Submitting,
    Running,
    Verified,
    Uncertain,
    Failed,
    Cancelled,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PostSnapshot {
    pub(in crate::proxmox_direct::actions) id: String,
    pub(in crate::proxmox_direct::actions) phase: SnapshotPhase,
    request: SnapshotRequest,
    digest: Option<String>,
    config_hash: Option<String>,
    after_digest: Option<String>,
    created_at: u64,
    expires_at: u64,
    launch: String,
    connection: u64,
    confirmed: bool,
    upid: Option<String>,
}
fn requested(creation: &CreationReview) -> Result<bool, String> {
    vmanyware_definition::Definition::parse(&creation.canonical_yaml)
        .map(|d| d.spec.lifecycle.snapshot_after_provisioning)
        .map_err(|_| INVALID.into())
}
fn request(creation: &CreationReview) -> SnapshotRequest {
    SnapshotRequest {
        name: format!("vma-{}", creation.instance_id),
        description: format!("{}\nPost-provisioning disk snapshot", creation.marker()),
    }
}
fn hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_hexdigit())
}
fn config_hash(config: &Value) -> Result<String, String> {
    let mut value = config.clone();
    let object = value.as_object_mut().ok_or(INVALID)?;
    object.remove("digest");
    object.remove("parent");
    let bytes = serde_json::to_vec(&crate::proxmox_direct::snapshots::canonical(&value))
        .map_err(|_| INVALID)?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}
impl PostSnapshot {
    pub(super) fn completed(&self) -> bool {
        matches!(
            self.phase,
            SnapshotPhase::Verified | SnapshotPhase::NotRequested
        )
    }
    pub(super) fn valid(&self, creation: &CreationReview, target: &Target) -> bool {
        let expected = request(creation);
        uuid::Uuid::parse_str(&self.id).is_ok()
            && requested(creation)
                .is_ok_and(|wanted| wanted == (self.phase != SnapshotPhase::NotRequested))
            && self.request.name == expected.name
            && self.request.description == expected.description
            && SnapshotReview {
                request: self.request.clone(),
                power: "running".into(),
            }
            .valid()
            && (self.phase == SnapshotPhase::NotRequested
                || (self.digest.as_ref().is_some_and(|d| hex(d, 40))
                    && self.config_hash.as_ref().is_some_and(|h| hex(h, 64))))
            && (!matches!(
                self.phase,
                SnapshotPhase::NotRequested | SnapshotPhase::Review | SnapshotPhase::Cancelled
            ) || self.upid.is_none())
            && (matches!(
                self.phase,
                SnapshotPhase::NotRequested | SnapshotPhase::Review | SnapshotPhase::Cancelled
            ) || self.confirmed)
            && self
                .upid
                .as_ref()
                .is_none_or(|u| matches_upid(&target.node, "qmsnapshot", target.vmid, u))
            && (!matches!(self.phase, SnapshotPhase::Running | SnapshotPhase::Verified)
                || self.upid.is_some())
            && ((self.phase == SnapshotPhase::Verified) == self.after_digest.is_some())
            && self.after_digest.as_ref().is_none_or(|d| hex(d, 40))
    }
    pub(super) fn accepted_digest(&self) -> Option<&str> {
        if self.phase == SnapshotPhase::Verified {
            self.after_digest.as_deref()
        } else {
            None
        }
    }
    pub(super) fn recover(&mut self, launch: &str) -> Option<&'static str> {
        if self.phase == SnapshotPhase::Review && (self.launch != launch || self.expires_at < now())
        {
            self.phase = SnapshotPhase::Cancelled;
            return Some("Post-provisioning snapshot review expired without dispatch.");
        }
        if self.phase == SnapshotPhase::Submitting && self.launch != launch {
            self.phase = SnapshotPhase::Uncertain;
            return Some("Post-provisioning snapshot outcome is unknown. Attach its matching task; do not resend.");
        }
        None
    }
}
impl Provider {
    async fn post_snapshot_guard(&self, op: &Operation) -> Result<Value, String> {
        if !op.packages.as_ref().is_some_and(|p| p.completed()) {
            return Err("Verify packages or confirm the empty package set before the provisioning snapshot.".into());
        }
        self.package_guard(op).await?;
        let config = op
            .creation
            .as_ref()
            .ok_or(INVALID)?
            .owned_clone_config_with_power(self, "running")
            .await?;
        self.require_no_pending(op).await?;
        Ok(config)
    }
    async fn dispatch_post_snapshot(
        &self,
        op: &Operation,
        stage: &PostSnapshot,
    ) -> Result<String, String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.extend([
            "api2",
            "json",
            "nodes",
            &op.target.node,
            "qemu",
            &op.target.vmid.to_string(),
            "snapshot",
        ]);
        let mut form = reqwest::Url::parse("https://form.invalid/").expect("static URL");
        form.query_pairs_mut()
            .append_pair("snapname", &stage.request.name)
            .append_pair("description", &stage.request.description)
            .append_pair("vmstate", "0");
        let response = self
            .client
            .post(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form.query().unwrap_or_default().to_string())
            .send()
            .await
            .map_err(|_| "Snapshot outcome unknown; do not resend.")?;
        let upid: String = Self::decode(response).await?;
        if !matches_upid(&op.target.node, "qmsnapshot", op.target.vmid, &upid) {
            return Err(INVALID.into());
        }
        Ok(upid)
    }
    async fn post_snapshot_observed(
        &self,
        op: &Operation,
        stage: &PostSnapshot,
    ) -> Result<Option<String>, String> {
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let config = creation
            .owned_clone_config_with_power(self, "running")
            .await?;
        self.require_no_pending(op).await?;
        if config.get("parent").and_then(Value::as_str) != Some(stage.request.name.as_str())
            || Some(config_hash(&config)?) != stage.config_hash
        {
            return Ok(None);
        }
        let review = SnapshotReview {
            request: stage.request.clone(),
            power: "running".into(),
        };
        if !self
            .snapshot_observed(&op.target, &review, stage.created_at)
            .await?
        {
            return Ok(None);
        }
        let after = creation
            .owned_clone_config_with_power(self, "running")
            .await?;
        self.require_no_pending(op).await?;
        if config.get("digest") != after.get("digest")
            || config_hash(&config)? != config_hash(&after)?
            || after.get("parent").and_then(Value::as_str) != Some(stage.request.name.as_str())
        {
            return Ok(None);
        }
        Ok(Some(
            after
                .get("digest")
                .and_then(Value::as_str)
                .ok_or(INVALID)?
                .into(),
        ))
    }
}
impl DirectProxmox {
    pub(super) async fn prepare_post_snapshot(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        if op
            .post_snapshot
            .as_ref()
            .is_some_and(|s| s.phase != SnapshotPhase::Cancelled)
        {
            return Err(
                "Read the retained provisioning snapshot; another dispatch is not allowed.".into(),
            );
        }
        if !op.packages.as_ref().is_some_and(|p| p.completed()) {
            return Err(
                "Package verification must finish before the provisioning snapshot.".into(),
            );
        }
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let wanted = requested(creation)?;
        let request = request(creation);
        let (digest, hash) = if wanted {
            let config = provider.post_snapshot_guard(&op).await?;
            provider.snapshot_preflight(&op.target, &request).await?;
            (
                Some(
                    config
                        .get("digest")
                        .and_then(Value::as_str)
                        .ok_or(INVALID)?
                        .into(),
                ),
                Some(config_hash(&config)?),
            )
        } else {
            (None, None)
        };
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;
            if saved.post_snapshot.as_ref().is_some_and(|s|s.phase!=SnapshotPhase::Cancelled){return Err(INVALID.into());}
            saved.post_snapshot=Some(PostSnapshot{id:uuid::Uuid::new_v4().to_string(),phase:if wanted{SnapshotPhase::Review}else{SnapshotPhase::NotRequested},request,digest,config_hash:hash,after_digest:None,created_at:now(),expires_at:now()+crate::proxmox_direct::actions::PROVISIONING_REVIEW_SECONDS,launch:self.journal.launch.clone(),connection,confirmed:false,upid:None});
            saved.note=if wanted{"Review the definition-requested disk-only provisioning snapshot."}else{"The saved definition does not request a provisioning snapshot. No snapshot was created."}.into();Ok(saved.clone())
        })
    }
    pub(super) async fn confirm_post_snapshot(
        &self,
        connection: u64,
        id: &str,
        stage_id: &str,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Explicitly approve this post-provisioning disk snapshot.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.post_snapshot.as_ref().ok_or(INVALID)?;
        if stage.id != stage_id {
            return Err(INVALID.into());
        }
        if stage.phase != SnapshotPhase::Review {
            return Ok(op);
        }
        if stage.launch != self.journal.launch
            || stage.connection != connection
            || stage.expires_at < now()
        {
            return Err(INVALID.into());
        }
        let config = provider.post_snapshot_guard(&op).await?;
        provider
            .snapshot_preflight(&op.target, &stage.request)
            .await?;
        if config.get("digest").and_then(Value::as_str) != stage.digest.as_deref()
            || Some(config_hash(&config)?) != stage.config_hash
        {
            return Err("Snapshot inputs changed; cancel and review again.".into());
        }
        self.provider(connection)?;
        let (op, claimed) = self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved.post_snapshot.as_mut().ok_or(INVALID)?;
            if current.id != stage_id {
                return Err(INVALID.into());
            }
            if current.phase != SnapshotPhase::Review {
                return Ok((saved.clone(), false));
            }
            if current.launch != self.journal.launch
                || current.connection != connection
                || current.expires_at < now()
            {
                return Err(INVALID.into());
            }
            current.phase = SnapshotPhase::Submitting;
            current.confirmed = true;
            saved.note = "Provisioning snapshot dispatch recorded. Do not resend.".into();
            Ok((saved.clone(), true))
        })?;
        if !claimed {
            return Ok(op);
        }
        let result = provider
            .dispatch_post_snapshot(&op, op.post_snapshot.as_ref().ok_or(INVALID)?)
            .await;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;let current=saved.post_snapshot.as_mut().ok_or(INVALID)?;
            if current.id!=stage_id{return Err(INVALID.into());}
            if matches!(current.phase,SnapshotPhase::Submitting|SnapshotPhase::Uncertain)&&current.upid.is_none(){match result {Ok(upid)=>{current.upid=Some(upid);current.phase=SnapshotPhase::Running;saved.note="Provisioning snapshot task accepted; read its result.".into();},Err(_)=>{current.phase=SnapshotPhase::Uncertain;saved.note="Snapshot outcome unknown. Attach the matching target task; do not resend.".into();}}}Ok(saved.clone())
        })
    }
    pub(super) async fn read_post_snapshot(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.post_snapshot.as_ref().ok_or(INVALID)?;
        if matches!(
            stage.phase,
            SnapshotPhase::NotRequested
                | SnapshotPhase::Review
                | SnapshotPhase::Cancelled
                | SnapshotPhase::Verified
                | SnapshotPhase::Failed
        ) {
            return Ok(op);
        }
        let Some(upid) = stage.upid.as_ref() else {
            return self.journal.edit(|ops| {
                let saved = ops
                    .iter_mut()
                    .find(|saved| saved.id == id && saved.endpoint == endpoint)
                    .ok_or(INVALID)?;
                let current = saved.post_snapshot.as_mut().ok_or(INVALID)?;
                if current.id == stage.id
                    && current.phase == SnapshotPhase::Submitting
                    && current.upid.is_none()
                {
                    current.phase = SnapshotPhase::Uncertain;
                    saved.note = "Snapshot task unknown; do not resend.".into();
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
        let(phase,digest,note)=match(task.status.as_str(),task.exitstatus.as_deref()) {
            ("running",None)=>(SnapshotPhase::Running,None,"Provisioning snapshot task is running."),
            ("stopped",Some("OK"))=>match provider.post_snapshot_observed(&op,stage).await {Ok(Some(digest))=>(SnapshotPhase::Verified,Some(digest),"Provisioning disk snapshot independently observed with unchanged guest configuration. Application consistency, backup and full readiness are unverified."),_=>(SnapshotPhase::Uncertain,None,"Snapshot task completed but exact snapshot/configuration could not be verified. Do not resend.")},
            ("stopped",Some(value))if!value.trim().is_empty()=>(SnapshotPhase::Failed,None,"Provisioning snapshot task failed. Inspect Proxmox; no automatic retry or cleanup."),
            _=>return Err("Unsupported snapshot task status.".into()),
        };
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved.post_snapshot.as_mut().ok_or(INVALID)?;
            if current.id != stage.id {
                return Err(INVALID.into());
            }
            if !matches!(
                current.phase,
                SnapshotPhase::Verified | SnapshotPhase::Failed
            ) {
                current.phase = phase;
                current.after_digest = digest;
                saved.note = note.into();
            }
            Ok(saved.clone())
        })
    }
    pub(super) fn cancel_post_snapshot(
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
            let current = saved.post_snapshot.as_mut().ok_or(INVALID)?;
            if current.id != stage_id
                || !matches!(
                    current.phase,
                    SnapshotPhase::Review | SnapshotPhase::Cancelled
                )
            {
                return Err(INVALID.into());
            }
            current.phase = SnapshotPhase::Cancelled;
            saved.note = "Provisioning snapshot review cancelled without dispatch.".into();
            Ok(saved.clone())
        })
    }
    pub(super) async fn attach_post_snapshot_task(
        &self,
        connection: u64,
        id: &str,
        stage_id: &str,
        upid: String,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Verify the target snapshot task and its review time explicitly.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.post_snapshot.as_ref().ok_or(INVALID)?;
        if stage.id != stage_id
            || stage.phase != SnapshotPhase::Uncertain
            || stage.upid.is_some()
            || !matches_upid(&op.target.node, "qmsnapshot", op.target.vmid, &upid)
        {
            return Err(INVALID.into());
        }
        let stamp =
            u64::from_str_radix(upid.split(':').nth(4).ok_or(INVALID)?, 16).map_err(|_| INVALID)?;
        if stamp < stage.created_at.saturating_sub(300)
            || stamp > stage.created_at.saturating_add(300)
        {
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
            let current = saved.post_snapshot.as_mut().ok_or(INVALID)?;
            if current.id != stage_id
                || current.phase != SnapshotPhase::Uncertain
                || current.upid.is_some()
            {
                return Err(INVALID.into());
            }
            current.upid = Some(upid);
            current.phase = SnapshotPhase::Running;
            saved.note = "Provisioning snapshot task attached; no snapshot was resent.".into();
            Ok(saved.clone())
        })
    }
}
#[tauri::command]
pub async fn prepare_proxmox_post_snapshot(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state
        .prepare_post_snapshot(connection_id, &operation_id)
        .await
}
#[tauri::command]
pub async fn confirm_proxmox_post_snapshot(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_post_snapshot(connection_id, &operation_id, &stage_id, confirmed)
        .await
}
#[tauri::command]
pub async fn cancel_proxmox_post_snapshot(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
) -> Result<Operation, String> {
    state.cancel_post_snapshot(connection_id, &operation_id, &stage_id)
}
#[tauri::command]
pub async fn attach_proxmox_post_snapshot_task(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
    upid: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .attach_post_snapshot_task(connection_id, &operation_id, &stage_id, upid, confirmed)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn post_snapshot_fingerprint_allows_only_digest_parent_and_ignores_map_order() {
        let before = serde_json::json!({"digest":"before","parent":"old","name":"guest","cores":4,"private-field":"not exported","nested":{"b":2,"a":1}});
        let mut after = before.clone();
        after["digest"] = serde_json::json!("after");
        after["parent"] = serde_json::json!("new");
        assert_eq!(config_hash(&before).unwrap(), config_hash(&after).unwrap());
        let equivalent:Value=serde_json::from_str(r#"{"nested":{"a":1,"b":2},"private-field":"not exported","cores":4,"name":"guest","parent":"new","digest":"after"}"#).unwrap();
        assert_eq!(
            config_hash(&after).unwrap(),
            config_hash(&equivalent).unwrap()
        );
        for (key, value) in [
            ("cores", serde_json::json!(99)),
            ("description", serde_json::json!("foreign")),
            ("name", serde_json::json!("foreign")),
            ("net0", serde_json::json!("foreign")),
        ] {
            let mut changed = after.clone();
            changed[key] = value;
            assert_ne!(
                config_hash(&before).unwrap(),
                config_hash(&changed).unwrap()
            );
        }
        assert!(config_hash(&Value::Null).is_err());
    }
}
