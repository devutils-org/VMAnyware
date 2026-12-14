//! Reviewed one-shot CPU/memory update of an owned stopped clone.
use super::*;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResourcePhase {
    Review,
    Submitting,
    Applied,
    Uncertain,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceStep {
    pub(super) id: String,
    pub(super) phase: ResourcePhase,
    digest: String,
    pub(super) cpu: u16,
    pub(super) memory_mib: u32,
    pub(super) expires_at: u64,
    pub(super) launch: String,
    connection: u64,
    confirmed: bool,
}
impl ResourceStep {
    pub(super) fn valid(
        &self,
        creation: &super::super::provisioning::plan::CreationReview,
    ) -> bool {
        uuid::Uuid::parse_str(&self.id).is_ok()
            && self.digest.len() == 40
            && self.digest.bytes().all(|b| b.is_ascii_hexdigit())
            && self.cpu == creation.desired_resources().cpu
            && self.memory_mib == creation.desired_resources().memory_mib
            && (matches!(self.phase, ResourcePhase::Review | ResourcePhase::Cancelled)
                || self.confirmed)
    }
}
pub(super) fn integer(value: &Value) -> Option<u64> {
    match value {
        Value::String(text) => text.parse::<u64>().ok().filter(|n| n.to_string() == *text),
        _ => value.as_u64(),
    }
}

impl Provider {
    pub(super) async fn resource_config(&self, op: &Operation) -> Result<Value, String> {
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let config = creation.owned_clone_config(self).await?;
        self.require_no_pending(op).await?;
        Ok(config)
    }
    pub(super) async fn require_no_pending(&self, op: &Operation) -> Result<(), String> {
        let pending: Vec<Value> = self
            .get(
                &[
                    "nodes",
                    &op.target.node,
                    "qemu",
                    &op.target.vmid.to_string(),
                    "pending",
                ],
                &[],
            )
            .await?;
        if pending.len() > 4096
            || pending.iter().any(|entry| {
                entry.as_object().is_none_or(|entry| {
                    entry
                        .get("key")
                        .and_then(Value::as_str)
                        .is_none_or(|key| key.is_empty() || key.len() > 64)
                        || entry.contains_key("pending")
                        || entry.get("delete").is_some_and(|value| {
                            value.as_bool() != Some(false) && value.as_u64() != Some(0)
                        })
                })
            })
        {
            return Err(
                "Resolve pending configuration changes before continuing provisioning.".into(),
            );
        }
        Ok(())
    }
    async fn put_resources(&self, op: &Operation, step: &ResourceStep) -> Result<(), String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.extend([
            "api2",
            "json",
            "nodes",
            &op.target.node,
            "qemu",
            &op.target.vmid.to_string(),
            "config",
        ]);
        let mut form = reqwest::Url::parse("https://form.invalid/").expect("static URL");
        form.query_pairs_mut()
            .append_pair("digest", &step.digest)
            .append_pair("sockets", "1")
            .append_pair("cores", &step.cpu.to_string())
            .append_pair("vcpus", &step.cpu.to_string())
            .append_pair("cpulimit", "0")
            .append_pair("memory", &step.memory_mib.to_string())
            .append_pair("balloon", "0");
        let response = self
            .client
            .put(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form.query().unwrap_or_default().to_string())
            .send()
            .await
            .map_err(|_| {
                "CPU/memory update outcome is unknown. Read its settings; do not resend."
            })?;
        let value: Value = Self::decode(response).await?;
        if !value.is_null() {
            return Err(
                "CPU/memory update reply is unrecognized. Read its settings; do not resend.".into(),
            );
        }
        Ok(())
    }
}

impl DirectProxmox {
    pub(super) async fn prepare_resources(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        if op.phase != Phase::Cloned
            || op
                .resources
                .as_ref()
                .is_some_and(|s| s.phase != ResourcePhase::Cancelled)
        {
            return Err("This creation cannot start another CPU/memory review. Read its existing stage first.".into());
        }
        let config = provider.resource_config(&op).await?;
        let digest = config
            .get("digest")
            .and_then(Value::as_str)
            .ok_or(INVALID)?
            .to_string();
        let desired = op.creation.as_ref().ok_or(INVALID)?.desired_resources();
        let step = ResourceStep {
            id: uuid::Uuid::new_v4().to_string(),
            phase: ResourcePhase::Review,
            digest,
            cpu: desired.cpu,
            memory_mib: desired.memory_mib,
            expires_at: now() + crate::proxmox_direct::actions::PROVISIONING_REVIEW_SECONDS,
            launch: self.journal.launch.clone(),
            connection,
            confirmed: false,
        };
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|v| v.id == id && v.endpoint == endpoint)
                .ok_or(INVALID)?;
            if saved.phase != Phase::Cloned
                || saved
                    .resources
                    .as_ref()
                    .is_some_and(|s| s.phase != ResourcePhase::Cancelled)
            {
                return Err(INVALID.into());
            }
            saved.resources = Some(step);
            saved.note = "Review exact CPU/memory settings for the owned stopped clone.".into();
            Ok(saved.clone())
        })
    }
    pub(super) async fn confirm_resources(
        &self,
        connection: u64,
        id: &str,
        step_id: &str,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Confirm the reviewed CPU/memory update.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let step = op.resources.as_ref().ok_or(INVALID)?;
        if step.id != step_id {
            return Err(INVALID.into());
        }
        if step.phase != ResourcePhase::Review {
            return Ok(op);
        }
        if step.launch != self.journal.launch
            || step.connection != connection
            || step.expires_at < now()
        {
            return Err(INVALID.into());
        }
        let config = provider.resource_config(&op).await?;
        if config.get("digest").and_then(Value::as_str) != Some(step.digest.as_str()) {
            return Err(
                "Clone configuration changed since CPU/memory review. Cancel and review again."
                    .into(),
            );
        }
        self.provider(connection)?;
        let (op, claimed) = self.journal.edit(|ops| {
            let op = ops
                .iter_mut()
                .find(|v| v.id == id && v.endpoint == endpoint)
                .ok_or(INVALID)?;
            let step = op.resources.as_mut().ok_or(INVALID)?;
            if step.id != step_id {
                return Err(INVALID.into());
            }
            if step.phase != ResourcePhase::Review {
                return Ok((op.clone(), false));
            }
            if step.expires_at < now()
                || step.launch != self.journal.launch
                || step.connection != connection
            {
                return Err(INVALID.into());
            }
            step.confirmed = true;
            step.phase = ResourcePhase::Submitting;
            op.note = "CPU/memory submission started. Do not resend.".into();
            Ok((op.clone(), true))
        })?;
        if !claimed {
            return Ok(op);
        }
        let result = provider
            .put_resources(&op, op.resources.as_ref().ok_or(INVALID)?)
            .await;
        if result.is_err() {
            return self.journal.edit(|ops|{
            let op=ops.iter_mut().find(|v|v.id==id&&v.endpoint==endpoint).ok_or(INVALID)?;
            if let Some(step)=&mut op.resources {if step.phase==ResourcePhase::Submitting {step.phase=ResourcePhase::Uncertain;op.note="CPU/memory update outcome is unknown. Read applied settings; do not resend.".into();}}
            Ok(op.clone())
        });
        }
        self.read_resources(connection, id).await
    }
    pub(super) async fn read_resources(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let step = op.resources.as_ref().ok_or(INVALID)?;
        if matches!(
            step.phase,
            ResourcePhase::Review | ResourcePhase::Cancelled | ResourcePhase::Applied
        ) {
            return Ok(op);
        }
        let config = provider.resource_config(&op).await?;
        let matched = matches_settings(&config, step);
        self.provider(connection)?;
        self.journal.edit(|ops|{
            let saved=ops.iter_mut().find(|v|v.id==id&&v.endpoint==endpoint).ok_or(INVALID)?;let current=saved.resources.as_mut().ok_or(INVALID)?;
            if current.id!=step.id {return Err(INVALID.into());}
            if current.phase!=ResourcePhase::Applied {current.phase=if matched{ResourcePhase::Applied}else{ResourcePhase::Uncertain};if matched {saved.phase=Phase::ResourcesConfigured;}saved.note=if matched{"Desired CPU/memory settings independently observed on owned stopped clone. Remaining provisioning is incomplete."}else{"CPU/memory settings do not match the retained update. Inspect Proxmox; do not resend."}.into();}
            Ok(saved.clone())
        })
    }
}

#[tauri::command]
pub async fn prepare_proxmox_cpu_memory(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state.prepare_resources(connection_id, &operation_id).await
}
#[tauri::command]
pub async fn confirm_proxmox_cpu_memory(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    step_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_resources(connection_id, &operation_id, &step_id, confirmed)
        .await
}
#[tauri::command]
pub async fn cancel_proxmox_cpu_memory(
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
            .find(|v| v.id == operation_id && v.endpoint == endpoint)
            .ok_or(INVALID)?;
        let step = op.resources.as_mut().ok_or(INVALID)?;
        if step.id != step_id
            || !matches!(step.phase, ResourcePhase::Review | ResourcePhase::Cancelled)
        {
            return Err(INVALID.into());
        }
        step.phase = ResourcePhase::Cancelled;
        op.note = "CPU/memory review cancelled without dispatch.".into();
        Ok(op.clone())
    })
}

pub(super) fn matches_settings(config: &Value, step: &ResourceStep) -> bool {
    [
        ("sockets", 1),
        ("cores", u64::from(step.cpu)),
        ("vcpus", u64::from(step.cpu)),
        ("cpulimit", 0),
        ("memory", u64::from(step.memory_mib)),
        ("balloon", 0),
    ]
    .iter()
    .all(|(key, value)| config.get(key).and_then(integer) == Some(*value))
}
