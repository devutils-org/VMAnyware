//! Retained absolute primary-disk expansion; never infer guest filesystem growth.
use super::*;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiskPhase {
    Review,
    Submitting,
    Running,
    Applied,
    Uncertain,
    Failed,
    Cancelled,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiskStep {
    pub(super) id: String,
    pub(super) phase: DiskPhase,
    digest: String,
    device: String,
    volume: String,
    source_bytes: u64,
    target_bytes: u64,
    created_at: u64,
    pub(super) expires_at: u64,
    pub(super) launch: String,
    connection: u64,
    confirmed: bool,
    upid: Option<String>,
}
fn valid_volume(volume: &str, storage: &str, vmid: u32) -> bool {
    let Some((store, name)) = volume.split_once(':') else {
        return false;
    };
    store == storage
        && volume.len() <= 256
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
        && name
            .split('/')
            .all(|part| !part.is_empty() && !matches!(part, "." | ".."))
        && name.rsplit('/').next().is_some_and(|file| {
            file.strip_prefix(&format!("vm-{vmid}-disk-"))
                .is_some_and(|tail| !tail.is_empty())
        })
}
impl DiskStep {
    pub(super) fn valid(
        &self,
        creation: &super::super::provisioning::plan::CreationReview,
        target: &Target,
    ) -> bool {
        uuid::Uuid::parse_str(&self.id).is_ok()
            && self.digest.len() == 40
            && self.digest.bytes().all(|b| b.is_ascii_hexdigit())
            && self.device == creation.disk_device()
            && valid_volume(&self.volume, creation.storage(), target.vmid)
            && self.source_bytes > 0
            && self.source_bytes <= self.target_bytes
            && self.target_bytes
                == u64::from(creation.desired_resources().disk_gib) * 1024_u64.pow(3)
            && (matches!(self.phase, DiskPhase::Review | DiskPhase::Cancelled) || self.confirmed)
            && self
                .upid
                .as_ref()
                .is_none_or(|upid| matches_upid(&target.node, "resize", target.vmid, upid))
            && (!matches!(self.phase, DiskPhase::Review | DiskPhase::Cancelled)
                || self.upid.is_none())
            && (self.phase != DiskPhase::Running || self.upid.is_some())
            && (self.phase != DiskPhase::Applied
                || self.source_bytes == self.target_bytes
                || self.upid.is_some())
    }
}

pub(super) fn volume_size(value: &str, volume: &str) -> Option<u64> {
    let mut fields = value.split(',');
    if fields.next()? != volume {
        return None;
    }
    let mut size = None;
    let mut keys = std::collections::HashSet::new();
    for field in fields {
        let (key, value) = field.split_once('=')?;
        if key.is_empty()
            || value.is_empty()
            || !keys.insert(key)
            || (key == "media" && value != "disk")
        {
            return None;
        }
        if key == "size" {
            let (digits, power) = match value.as_bytes().last()? {
                b'K' => (&value[..value.len() - 1], 1),
                b'M' => (&value[..value.len() - 1], 2),
                b'G' => (&value[..value.len() - 1], 3),
                b'T' => (&value[..value.len() - 1], 4),
                _ => (value, 0),
            };
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            size = Some(
                digits
                    .parse::<u64>()
                    .ok()?
                    .checked_mul(1024_u64.pow(power))?,
            );
        }
    }
    size
}
impl Provider {
    async fn disk_config(&self, op: &Operation) -> Result<(Value, String, u64), String> {
        let config = self.resource_config(op).await?;
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let resources = op.resources.as_ref().ok_or(INVALID)?;
        if resources.phase != resources::ResourcePhase::Applied
            || !resources::matches_settings(&config, resources)
        {
            return Err("CPU/memory settings must still match before disk expansion.".into());
        }
        let value = config
            .get(creation.disk_device())
            .and_then(Value::as_str)
            .ok_or("Primary disk is missing.")?;
        let volume = value.split(',').next().ok_or(INVALID)?.to_string();
        if !valid_volume(&volume, creation.storage(), op.target.vmid) {
            return Err("Primary volume is not a supported volume belonging to this clone.".into());
        }
        let size = volume_size(value, &volume)
            .filter(|size| *size > 0)
            .ok_or("Primary disk size is unknown or ambiguous.".to_string())?;
        Ok((config, volume, size))
    }
    pub(super) async fn configured_disk_config(&self, op: &Operation) -> Result<Value, String> {
        let (config, volume, size) = self.disk_config(op).await?;
        let step = op.disk.as_ref().ok_or(INVALID)?;
        if step.phase != DiskPhase::Applied || volume != step.volume || size != step.target_bytes {
            return Err(
                "Retained primary disk no longer matches its verified volume and size.".into(),
            );
        }
        Ok(config)
    }
    async fn disk_capacity(&self, op: &Operation, extra: u64) -> Result<(), String> {
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let stores: Vec<super::super::provisioning::Storage> = self
            .get(&["nodes", &op.target.node, "storage"], &[])
            .await?;
        let mut ids = std::collections::HashSet::new();
        if stores.len() > 1024 || stores.iter().any(|store| !ids.insert(&store.storage)) {
            return Err("Storage capacity metadata is ambiguous.".into());
        }
        if !stores.iter().any(|store| {
            store.storage == creation.storage()
                && store.active
                && store.enabled
                && store.content.split(',').any(|value| value == "images")
                && store.avail.is_some_and(|bytes| bytes >= extra)
        }) {
            return Err(
                "Known available storage must cover the disk expansion. Space is not reserved."
                    .into(),
            );
        }
        Ok(())
    }
    async fn resize_disk(&self, op: &Operation, step: &DiskStep) -> Result<String, String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.extend([
            "api2",
            "json",
            "nodes",
            &op.target.node,
            "qemu",
            &op.target.vmid.to_string(),
            "resize",
        ]);
        let mut form = reqwest::Url::parse("https://form.invalid/").expect("static URL");
        form.query_pairs_mut()
            .append_pair("disk", &step.device)
            .append_pair("size", &format!("{}G", step.target_bytes / 1024_u64.pow(3)))
            .append_pair("digest", &step.digest);
        let response = self
            .client
            .put(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form.query().unwrap_or_default().to_string())
            .send()
            .await
            .map_err(|_| "Disk resize outcome is unknown; do not resend.")?;
        let upid: String = Self::decode(response).await?;
        if !matches_upid(&op.target.node, "resize", op.target.vmid, &upid) {
            return Err("Disk task does not match this target.".into());
        }
        Ok(upid)
    }
}
impl DirectProxmox {
    pub(super) async fn prepare_disk(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        if op.phase != Phase::ResourcesConfigured
            || op
                .disk
                .as_ref()
                .is_some_and(|step| step.phase != DiskPhase::Cancelled)
        {
            return Err("Read the existing disk stage before preparing another review.".into());
        }
        let (config, volume, size) = provider.disk_config(&op).await?;
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let target = u64::from(creation.desired_resources().disk_gib) * 1024_u64.pow(3);
        if size > target {
            return Err(
                "Requested disk is smaller than the current disk. Shrinking is unsupported.".into(),
            );
        }
        if size < target {
            provider.disk_capacity(&op, target - size).await?;
        }
        let step = DiskStep {
            id: uuid::Uuid::new_v4().to_string(),
            phase: DiskPhase::Review,
            digest: config
                .get("digest")
                .and_then(Value::as_str)
                .ok_or(INVALID)?
                .into(),
            device: creation.disk_device().into(),
            volume,
            source_bytes: size,
            target_bytes: target,
            created_at: now(),
            expires_at: now() + crate::proxmox_direct::actions::PROVISIONING_REVIEW_SECONDS,
            launch: self.journal.launch.clone(),
            connection,
            confirmed: false,
            upid: None,
        };
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            if saved.phase != Phase::ResourcesConfigured
                || saved
                    .disk
                    .as_ref()
                    .is_some_and(|step| step.phase != DiskPhase::Cancelled)
            {
                return Err(INVALID.into());
            }
            saved.disk = Some(step);
            saved.note =
                "Review primary disk volume and absolute target size. Shrinking is unsupported."
                    .into();
            Ok(saved.clone())
        })
    }
    pub(super) async fn confirm_disk(
        &self,
        connection: u64,
        id: &str,
        step_id: &str,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Confirm this exact disk expansion.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let step = op.disk.as_ref().ok_or(INVALID)?;
        if step.id != step_id {
            return Err(INVALID.into());
        }
        if step.phase != DiskPhase::Review {
            return Ok(op);
        }
        if step.launch != self.journal.launch
            || step.connection != connection
            || step.expires_at < now()
        {
            return Err(INVALID.into());
        }
        let (config, volume, size) = provider.disk_config(&op).await?;
        if volume != step.volume
            || size != step.source_bytes
            || config.get("digest").and_then(Value::as_str) != Some(step.digest.as_str())
        {
            return Err(
                "Disk identity, size or configuration changed. Cancel and review again.".into(),
            );
        }
        if size < step.target_bytes {
            provider
                .disk_capacity(&op, step.target_bytes - size)
                .await?;
        }
        self.provider(connection)?;
        let (op, claimed) = self.journal.edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == id && saved.endpoint == endpoint).ok_or(INVALID)?;
            let current = saved.disk.as_mut().ok_or(INVALID)?;
            if current.id != step_id { return Err(INVALID.into()); }
            if current.phase != DiskPhase::Review { return Ok((saved.clone(), false)); }
            if current.launch != self.journal.launch || current.connection != connection || current.expires_at < now() { return Err(INVALID.into()); }
            current.confirmed = true;
            if current.source_bytes == current.target_bytes {
                current.phase = DiskPhase::Applied;
                saved.phase = Phase::DiskConfigured;
                saved.note = "Desired primary disk size already observed; no resize was sent. Guest filesystem unverified.".into();
            } else {
                current.phase = DiskPhase::Submitting;
                saved.note = "Disk resize submission started. Do not resend.".into();
            }
            Ok((saved.clone(), true))
        })?;
        if !claimed || op.phase == Phase::DiskConfigured {
            return Ok(op);
        }
        let result = provider
            .resize_disk(&op, op.disk.as_ref().ok_or(INVALID)?)
            .await;
        self.journal.edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == id && saved.endpoint == endpoint).ok_or(INVALID)?;
            let current = saved.disk.as_mut().ok_or(INVALID)?;
            if current.id != step_id { return Err(INVALID.into()); }
            if matches!(current.phase, DiskPhase::Submitting | DiskPhase::Uncertain) && current.upid.is_none() {
                match result {
                    Ok(upid) => {
                        current.upid = Some(upid);
                        current.phase = DiskPhase::Running;
                        saved.note = "Disk resize task accepted; waiting for completion.".into();
                    }
                    Err(_) => {
                        current.phase = DiskPhase::Uncertain;
                        saved.note = "Disk resize outcome is unknown. Attach the matching target task; do not resend.".into();
                    }
                }
            }
            Ok(saved.clone())
        })
    }

    pub(super) async fn read_disk(&self, connection: u64, id: &str) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let step = op.disk.as_ref().ok_or(INVALID)?;
        if matches!(
            step.phase,
            DiskPhase::Review | DiskPhase::Cancelled | DiskPhase::Applied | DiskPhase::Failed
        ) {
            return Ok(op);
        }
        let Some(upid) = &step.upid else {
            return self.journal.edit(|ops|{let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;
let current=saved.disk.as_mut().ok_or(INVALID)?;
if current.id!=step.id{return Err(INVALID.into());}
if current.phase==DiskPhase::Submitting&&current.upid.is_none(){current.phase=DiskPhase::Uncertain;saved.note="Disk submission has no known task. Inspect and attach its resize task; do not resend.".into();}
Ok(saved.clone())});
        };
        let task: Task = provider
            .get(&["nodes", &op.target.node, "tasks", upid, "status"], &[])
            .await?;
        if task.node != op.target.node || task.upid != *upid {
            return Err(INVALID.into());
        }
        let(phase,note)=match(task.status.as_str(),task.exitstatus.as_deref()){
            ("running",None)=>(DiskPhase::Running,"Disk resize task is running."),
            ("stopped",Some("OK"))=>{let verified=provider.disk_config(&op).await.is_ok_and(|(_,volume,size)|volume==step.volume&&size==step.target_bytes);
if verified{(DiskPhase::Applied,"Disk task completed and exact primary volume size observed. Guest partition/filesystem and remaining provisioning are unverified.")}else{(DiskPhase::Uncertain,"Disk task completed but exact owned volume/size could not be verified. Do not resize again.")}},
            ("stopped",Some(value))if!value.trim().is_empty()=>(DiskPhase::Failed,"Disk task failed; inspect Proxmox and partial allocation. No automatic retry or cleanup."),
            _=>return Err("Unsupported disk task status.".into()),};
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved.disk.as_mut().ok_or(INVALID)?;
            if current.id != step.id {
                return Err(INVALID.into());
            }
            if !matches!(current.phase, DiskPhase::Applied | DiskPhase::Failed) {
                current.phase = phase;
                if current.phase == DiskPhase::Applied {
                    saved.phase = Phase::DiskConfigured;
                }
                saved.note = note.into();
            }
            Ok(saved.clone())
        })
    }
}

#[tauri::command]
pub async fn prepare_proxmox_primary_disk(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state.prepare_disk(connection_id, &operation_id).await
}
#[tauri::command]
pub async fn confirm_proxmox_primary_disk(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    step_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_disk(connection_id, &operation_id, &step_id, confirmed)
        .await
}
#[tauri::command]
pub async fn cancel_proxmox_primary_disk(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    step_id: String,
) -> Result<Operation, String> {
    let provider = state.provider(connection_id)?;
    let endpoint = provider.endpoint.to_string();
    state.journal.edit(|ops| {
        let op = ops
            .iter_mut()
            .find(|op| op.id == operation_id && op.endpoint == endpoint)
            .ok_or(INVALID)?;
        let step = op.disk.as_mut().ok_or(INVALID)?;
        if step.id != step_id || !matches!(step.phase, DiskPhase::Review | DiskPhase::Cancelled) {
            return Err(INVALID.into());
        }
        step.phase = DiskPhase::Cancelled;
        op.note = "Disk review cancelled without resize.".into();
        Ok(op.clone())
    })
}
impl DirectProxmox {
    pub(super) async fn attach_disk_task(
        &self,
        connection_id: u64,
        operation_id: String,
        step_id: String,
        upid: String,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Confirm the matching disk resize task.".into());
        }
        let provider = self.provider(connection_id)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, &operation_id)?;
        let step = op.disk.as_ref().ok_or(INVALID)?;
        if step.id != step_id
            || step.phase != DiskPhase::Uncertain
            || step.upid.is_some()
            || !matches_upid(&op.target.node, "resize", op.target.vmid, &upid)
        {
            return Err(INVALID.into());
        }
        let stamp =
            u64::from_str_radix(upid.split(':').nth(4).ok_or(INVALID)?, 16).map_err(|_| INVALID)?;
        if stamp < step.created_at.saturating_sub(300)
            || stamp > step.created_at.saturating_add(300)
        {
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
            let current = op.disk.as_mut().ok_or(INVALID)?;
            if current.id != step_id
                || current.phase != DiskPhase::Uncertain
                || current.upid.is_some()
            {
                return Err(INVALID.into());
            }
            current.upid = Some(upid);
            current.phase = DiskPhase::Running;
            op.note = "Disk task attached after explicit review; no resize was resent.".into();
            Ok(op.clone())
        })
    }
}
#[tauri::command]
pub async fn attach_proxmox_primary_disk_task(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    step_id: String,
    upid: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .attach_disk_task(connection_id, operation_id, step_id, upid, confirmed)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primary_volume_parser_refuses_ambiguous_sizes_media_and_foreign_paths() {
        let volume = "local-lvm:vm-401-disk-0";
        assert_eq!(
            volume_size(&format!("{volume},size=4096M,iothread=1"), volume),
            Some(4 * 1024_u64.pow(3))
        );
        for value in [
            format!("{volume},size=4G,size=8G"),
            format!("{volume},size=+4G"),
            format!("{volume},size=4.5G"),
            format!("{volume},size=18446744073709551615T"),
            format!("{volume},media=cdrom,size=4G"),
            "other:vm-401-disk-0,size=4G".into(),
        ] {
            assert!(volume_size(&value, volume).is_none());
        }
        assert!(valid_volume(volume, "local-lvm", 401));
        assert!(valid_volume("local:401/vm-401-disk-0.qcow2", "local", 401));
        for volume in [
            "local:../vm-401-disk-0",
            "local:vm-999-disk-0",
            "local:base-401-disk-0",
            "/dev/sda",
        ] {
            assert!(!valid_volume(volume, "local", 401));
        }
    }
}
