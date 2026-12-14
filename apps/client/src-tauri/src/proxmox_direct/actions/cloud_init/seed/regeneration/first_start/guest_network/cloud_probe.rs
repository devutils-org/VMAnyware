//! One reviewed fixed read-only process, strict output validation, no guest-ready claim.
use super::*;

const UNKNOWN_PROBE:&str="Cloud-Init check outcome is unknown. No process ID was safely retained. Do not dispatch it again.";
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProbePhase {
    Review,
    Submitting,
    Pending,
    WaitingCloudInit,
    Clean,
    Failed,
    Uncertain,
    TimedOut,
    Cancelled,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CloudProbe {
    pub(in crate::proxmox_direct::actions) id: String,
    pub(in crate::proxmox_direct::actions) phase: ProbePhase,
    digest: String,
    expires_at: u64,
    launch: String,
    connection: u64,
    deadline: Option<u64>,
    pid: Option<u32>,
    observed_at: Option<u64>,
}
impl CloudProbe {
    pub(in crate::proxmox_direct::actions) fn is_clean(&self) -> bool {
        self.phase == ProbePhase::Clean
    }
    pub(in crate::proxmox_direct::actions) fn valid(&self, digest: &str) -> bool {
        (self.phase == ProbePhase::Clean) == self.observed_at.is_some()
            && self.observed_at.is_none_or(|stamp| stamp > 0)
            && uuid::Uuid::parse_str(&self.id).is_ok()
            && self.digest == digest
            && (matches!(self.phase, ProbePhase::Review | ProbePhase::Cancelled)
                == self.deadline.is_none())
            && self.pid.is_none_or(|pid| pid > 0 && pid <= i32::MAX as u32)
            && (!matches!(
                self.phase,
                ProbePhase::Pending | ProbePhase::WaitingCloudInit | ProbePhase::Clean
            ) || self.pid.is_some())
            && (!matches!(self.phase, ProbePhase::Review | ProbePhase::Cancelled)
                || self.pid.is_none())
    }
    pub(in crate::proxmox_direct::actions) fn recover(
        &mut self,
        launch: &str,
    ) -> Option<&'static str> {
        if self.phase == ProbePhase::Review && (self.launch != launch || self.expires_at < now()) {
            self.phase = ProbePhase::Cancelled;
            return Some("Cloud-Init check review expired without dispatch.");
        }
        if matches!(
            self.phase,
            ProbePhase::Submitting | ProbePhase::Pending | ProbePhase::Uncertain
        ) && self.deadline.is_some_and(|deadline| deadline < now())
        {
            self.phase = ProbePhase::TimedOut;
            return Some(
                "Cloud-Init check deadline expired. No automatic retry or guest-ready claim.",
            );
        }
        if self.phase == ProbePhase::Submitting && self.launch != launch {
            self.phase = ProbePhase::Uncertain;
            return Some(UNKNOWN_PROBE);
        }
        None
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Process {
    pid: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct ProcessStatus {
    #[serde(deserialize_with = "crate::proxmox_direct::template_flag")]
    exited: bool,
    exitcode: Option<u32>,
    signal: Option<u32>,
    out_data: Option<String>,
    err_data: Option<String>,
    #[serde(default, deserialize_with = "crate::proxmox_direct::template_flag")]
    out_truncated: bool,
    #[serde(default, deserialize_with = "crate::proxmox_direct::template_flag")]
    err_truncated: bool,
}
#[derive(Deserialize)]
struct CloudStatus {
    status: String,
    extended_status: String,
    errors: Vec<Value>,
    recoverable_errors: serde_json::Map<String, Value>,
    #[serde(rename = "init-local")]
    init_local: Option<CloudStage>,
    init: Option<CloudStage>,
    #[serde(rename = "modules-config")]
    modules_config: Option<CloudStage>,
    #[serde(rename = "modules-final")]
    modules_final: Option<CloudStage>,
}
#[derive(Deserialize)]
struct CloudStage {
    errors: Vec<Value>,
    recoverable_errors: serde_json::Map<String, Value>,
    start: Option<f64>,
    finished: Option<f64>,
}
enum Observation {
    Failed,
    Running,
    Waiting,
    Clean,
}
fn observe(status: ProcessStatus) -> Result<Observation, String> {
    let invalid="Cloud-Init process output failed strict verification. Inspect the guest; raw output is not retained.";
    if status.signal.is_some()
        || status.out_truncated
        || status.err_truncated
        || status
            .err_data
            .as_ref()
            .is_some_and(|value| !value.is_empty())
    {
        return Err(invalid.into());
    }
    if !status.exited {
        if status.exitcode.is_some() || status.out_data.is_some() {
            return Err(invalid.into());
        }
        return Ok(Observation::Running);
    }
    let output = status
        .out_data
        .as_ref()
        .filter(|value| value.len() <= 65536)
        .ok_or(invalid)?;
    let data: CloudStatus = serde_json::from_str(output).map_err(|_| invalid)?;
    if !data.errors.is_empty() || !data.recoverable_errors.is_empty() {
        return Err(invalid.into());
    }
    let stages = [
        data.init_local.as_ref(),
        data.init.as_ref(),
        data.modules_config.as_ref(),
        data.modules_final.as_ref(),
    ];
    for stage in stages.into_iter().flatten() {
        if !stage.errors.is_empty() || !stage.recoverable_errors.is_empty() {
            return Err(invalid.into());
        }
    }
    if status.exitcode == Some(0)
        && ["running", "not started"].contains(&data.status.as_str())
        && data.extended_status == data.status
    {
        return Ok(Observation::Waiting);
    }
    if status.exitcode != Some(0) || data.status != "done" || data.extended_status != "done" {
        return Err(invalid.into());
    }
    for stage in stages {
        let stage = stage.ok_or(invalid)?;
        let start = stage.start.ok_or(invalid)?;
        let finished = stage.finished.ok_or(invalid)?;
        if !start.is_finite() || !finished.is_finite() || start <= 0.0 || finished < start {
            return Err(invalid.into());
        }
    }
    Ok(Observation::Clean)
}
impl Provider {
    async fn dispatch_cloud_probe(&self, op: &Operation) -> Result<u32, String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.extend([
            "api2",
            "json",
            "nodes",
            &op.target.node,
            "qemu",
            &op.target.vmid.to_string(),
            "agent",
            "exec",
        ]);
        let response = self
            .client
            .post(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .json(
                &serde_json::json!({"command":["/usr/bin/cloud-init","status","--format","json"]}),
            )
            .send()
            .await
            .map_err(|_| UNKNOWN_PROBE)?;
        let process: Process = Self::decode(response).await?;
        if process.pid == 0 || process.pid > i32::MAX as u32 {
            return Err(UNKNOWN_PROBE.into());
        }
        Ok(process.pid)
    }
    async fn observe_cloud_probe(&self, op: &Operation, pid: u32) -> Result<Observation, String> {
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            let stage = op.first_start.as_ref().ok_or(INVALID)?;
            self.network_guard(op, stage).await?;
            let status: ProcessStatus = self
                .get(
                    &[
                        "nodes",
                        &op.target.node,
                        "qemu",
                        &op.target.vmid.to_string(),
                        "agent",
                        "exec-status",
                    ],
                    &[("pid", &pid.to_string())],
                )
                .await?;
            let result = Ok(observe(status).unwrap_or(Observation::Failed));
            self.network_guard(op, stage).await?;
            result
        })
        .await
        .map_err(|_| "Cloud-Init process status read timed out; do not dispatch another process.")?
    }
}
impl DirectProxmox {
    pub(in crate::proxmox_direct::actions) async fn prepare_cloud_probe(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.first_start.as_ref().ok_or(INVALID)?;
        if stage.phase != StartPhase::Started
            || stage.cloud_probe.as_ref().is_some_and(|probe| {
                !matches!(
                    probe.phase,
                    ProbePhase::Cancelled | ProbePhase::WaitingCloudInit
                )
            })
        {
            return Err("Read the retained Cloud-Init check before preparing another one.".into());
        }
        provider.guest_network(&op).await?;
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let stage = saved.first_start.as_mut().ok_or(INVALID)?;
            if stage.phase != StartPhase::Started
                || stage.cloud_probe.as_ref().is_some_and(|probe| {
                    !matches!(
                        probe.phase,
                        ProbePhase::Cancelled | ProbePhase::WaitingCloudInit
                    )
                })
            {
                return Err(INVALID.into());
            }
            stage.cloud_probe = Some(CloudProbe {
                id: uuid::Uuid::new_v4().to_string(),
                phase: ProbePhase::Review,
                digest: stage.expected.config_digest.clone(),
                expires_at: now() + crate::proxmox_direct::actions::PROVISIONING_REVIEW_SECONDS,
                launch: self.journal.launch.clone(),
                connection,
                deadline: None,
                pid: None,
                observed_at: None,
            });
            saved.note =
                "Review one fixed read-only Cloud-Init status process on this started clone."
                    .into();
            Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn confirm_cloud_probe(
        &self,
        connection: u64,
        id: &str,
        probe_id: &str,
        confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Explicitly approve the fixed read-only Cloud-Init status command.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let probe = op
            .first_start
            .as_ref()
            .and_then(|stage| stage.cloud_probe.as_ref())
            .ok_or(INVALID)?;
        if probe.id != probe_id {
            return Err(INVALID.into());
        }
        if probe.phase != ProbePhase::Review {
            return Ok(op);
        }
        if probe.launch != self.journal.launch
            || probe.connection != connection
            || probe.expires_at < now()
        {
            return Err(INVALID.into());
        }
        provider.guest_network(&op).await?;
        self.provider(connection)?;
        let (op, claimed) = self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved
                .first_start
                .as_mut()
                .and_then(|stage| stage.cloud_probe.as_mut())
                .ok_or(INVALID)?;
            if current.id != probe_id {
                return Err(INVALID.into());
            }
            if current.phase != ProbePhase::Review {
                return Ok((saved.clone(), false));
            }
            if current.launch != self.journal.launch
                || current.connection != connection
                || current.expires_at < now()
            {
                return Err(INVALID.into());
            }
            current.phase = ProbePhase::Submitting;
            current.deadline = Some(now() + 300);
            saved.note = "Cloud-Init process dispatch recorded; no automatic replay.".into();
            Ok((saved.clone(), true))
        })?;
        if !claimed {
            return Ok(op);
        }
        let result = provider.dispatch_cloud_probe(&op).await;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let current = saved
                .first_start
                .as_mut()
                .and_then(|stage| stage.cloud_probe.as_mut())
                .ok_or(INVALID)?;
            if current.id != probe_id {
                return Err(INVALID.into());
            }
            if matches!(
                current.phase,
                ProbePhase::Submitting | ProbePhase::Uncertain | ProbePhase::TimedOut
            ) && current.pid.is_none()
            {
                match result {
                    Ok(pid) => {
                        current.pid = Some(pid);
                        if current.phase != ProbePhase::TimedOut {
                            current.phase = ProbePhase::Pending;
                        }
                        saved.note =
                            "Cloud-Init check PID retained. Read its status; no command is resent."
                                .into();
                    }
                    Err(_) => {
                        if current.phase != ProbePhase::TimedOut {
                            current.phase = ProbePhase::Uncertain;
                        }
                        saved.note = UNKNOWN_PROBE.into();
                    }
                }
            }
            Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn read_cloud_probe(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let probe = op
            .first_start
            .as_ref()
            .and_then(|stage| stage.cloud_probe.as_ref())
            .ok_or(INVALID)?;
        if !matches!(
            probe.phase,
            ProbePhase::Submitting | ProbePhase::Pending | ProbePhase::Uncertain
        ) {
            return Ok(op);
        }
        let Some(pid) = probe.pid else {
            return self.journal.edit(|ops| {
                let saved = ops
                    .iter_mut()
                    .find(|saved| saved.id == id && saved.endpoint == endpoint)
                    .ok_or(INVALID)?;
                let current = saved
                    .first_start
                    .as_mut()
                    .and_then(|stage| stage.cloud_probe.as_mut())
                    .ok_or(INVALID)?;
                if current.id == probe.id
                    && current.phase == ProbePhase::Submitting
                    && current.pid.is_none()
                {
                    current.phase = ProbePhase::Uncertain;
                    saved.note = UNKNOWN_PROBE.into();
                }
                Ok(saved.clone())
            });
        };
        let result = provider.observe_cloud_probe(&op, pid).await;
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;let current=saved.first_start.as_mut().and_then(|stage|stage.cloud_probe.as_mut()).ok_or(INVALID)?;
            if current.id!=probe.id{return Err(INVALID.into());}
            if matches!(current.phase,ProbePhase::Pending|ProbePhase::Uncertain){
                match result {
                    Ok(Observation::Failed)=>{current.phase=ProbePhase::Failed;saved.note="Cloud-Init output failed strict verification. Inspect the guest; no process is resent and raw output is not retained.".into();}
                    Ok(Observation::Running)=>{current.phase=ProbePhase::Pending;saved.note="Cloud-Init status process is still running; read its retained PID.".into();}
                    Ok(Observation::Waiting)=>{current.phase=ProbePhase::WaitingCloudInit;saved.note="Status process exited but Cloud-Init is not finished. A new check requires a fresh review and consent.".into();}
                    Ok(Observation::Clean)=>{current.phase=ProbePhase::Clean;current.observed_at=Some(now());saved.note="Cloud-Init reported done with exit 0 and no fatal or recoverable errors across all stages. SSH, packages and full environment readiness remain unverified.".into();}
                    Err(_)=>{current.phase=ProbePhase::Uncertain;saved.note="Cloud-Init status could not be verified. Read the retained PID or inspect the guest; no process is resent.".into();}
                }
            }Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) fn cancel_cloud_probe(
        &self,
        connection: u64,
        id: &str,
        probe_id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let probe = saved
                .first_start
                .as_mut()
                .and_then(|stage| stage.cloud_probe.as_mut())
                .ok_or(INVALID)?;
            if probe.id != probe_id
                || !matches!(probe.phase, ProbePhase::Review | ProbePhase::Cancelled)
            {
                return Err(INVALID.into());
            }
            probe.phase = ProbePhase::Cancelled;
            saved.note = "Cloud-Init check review cancelled without executing a process.".into();
            Ok(saved.clone())
        })
    }
}
#[tauri::command]
pub async fn prepare_proxmox_cloud_probe(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state
        .prepare_cloud_probe(connection_id, &operation_id)
        .await
}
#[tauri::command]
pub async fn confirm_proxmox_cloud_probe(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    probe_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_cloud_probe(connection_id, &operation_id, &probe_id, confirmed)
        .await
}
#[tauri::command]
pub async fn cancel_proxmox_cloud_probe(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    probe_id: String,
) -> Result<Operation, String> {
    state.cancel_cloud_probe(connection_id, &operation_id, &probe_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Value {
        let stage =
            serde_json::json!({"errors":[],"recoverable_errors":{},"start":1.0,"finished":2.0});
        serde_json::json!({"status":"done","extended_status":"done","errors":[],"recoverable_errors":{},"init-local":stage,"init":stage,"modules-config":stage,"modules-final":stage})
    }
    fn process(output: Value) -> ProcessStatus {
        serde_json::from_value(serde_json::json!({"exited":true,"exitcode":0,"out-data":output.to_string(),"out-truncated":false,"err-truncated":0})).unwrap()
    }
    #[test]
    fn cloud_probe_parser_requires_clean_exit_complete_stages_and_no_warnings_or_truncation() {
        assert!(matches!(
            observe(process(report())).unwrap(),
            Observation::Clean
        ));
        for (key, value) in [
            ("errors", serde_json::json!(["private fixture-secret"])),
            (
                "recoverable_errors",
                serde_json::json!({"module":["private fixture-secret"]}),
            ),
            ("status", serde_json::json!("disabled")),
            ("extended_status", serde_json::json!("degraded done")),
            ("init-local", Value::Null),
            (
                "modules-final",
                serde_json::json!({"errors":[],"recoverable_errors":{},"start":2.0,"finished":1.0}),
            ),
        ] {
            let mut changed = report();
            changed[key] = value;
            assert!(observe(process(changed)).is_err(), "{key}");
        }
        let mut changed = report();
        changed["init"]["recoverable_errors"] = serde_json::json!({"x":["warning"]});
        assert!(observe(process(changed)).is_err());
        for (key, value) in [
            ("exitcode", serde_json::json!(2)),
            ("signal", serde_json::json!(9)),
            ("err-data", serde_json::json!("private fixture-secret")),
            ("out-truncated", serde_json::json!(1)),
            ("err-truncated", serde_json::json!(true)),
            ("out-data", serde_json::json!("x".repeat(65537))),
        ] {
            let mut status = serde_json::to_value(
                serde_json::json!({"exited":1,"exitcode":0,"out-data":report().to_string()}),
            )
            .unwrap();
            status[key] = value;
            assert!(
                observe(serde_json::from_value(status).unwrap()).is_err(),
                "{key}"
            );
        }
        assert!(matches!(
            observe(serde_json::from_value(serde_json::json!({"exited":false})).unwrap()).unwrap(),
            Observation::Running
        ));
        assert!(observe(
            serde_json::from_value(serde_json::json!({"exited":false,"exitcode":0})).unwrap()
        )
        .is_err());
        for value in [serde_json::json!(2), serde_json::json!("1")] {
            assert!(
                serde_json::from_value::<ProcessStatus>(serde_json::json!({"exited":value}))
                    .is_err()
            );
        }
        let mut waiting = report();
        waiting["status"] = serde_json::json!("running");
        waiting["extended_status"] = serde_json::json!("running");
        assert!(matches!(
            observe(process(waiting)).unwrap(),
            Observation::Waiting
        ));
    }
}

pub(crate) mod packages;
