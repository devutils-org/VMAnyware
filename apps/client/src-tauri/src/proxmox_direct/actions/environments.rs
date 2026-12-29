//! Retained completed instances, independent of clearable action history.
use super::*;
use cloud_init::seed::regeneration::first_start::guest_network::{GuestNetwork, GuestSshTarget};
use serde_json::Value;

const MAX_ENVIRONMENTS: usize = 128;
const HISTORICAL: &str =
    "Retained historical provisioning evidence; not current health or SSH readiness.";

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Provisioned,
    IncompleteCleanup,
}
const INCOMPLETE: &str =
    "Retained incomplete creation evidence for cleanup; never provisioning success.";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Environment {
    #[serde(default)]
    origin: Origin,
    pub(super) source: Box<Operation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) deletion: Option<Box<super::deletion::Review>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) deletion_check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) deletion_attempt: Option<Box<super::deletion::execution::Attempt>>,
    observation: Option<Observation>,
    check: Option<String>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ObservationKind {
    Owned,
    IdentityMismatch,
    NotVisible,
    Unavailable,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Observation {
    kind: ObservationKind,
    power: Option<String>,
    configuration_changed: Option<bool>,
    locked: Option<bool>,
    // Settings that no longer match the creation; absent in records read before it existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    differences: Option<Vec<super::drift::Difference>>,
    // Whether declared packages were read inside the guest (running, agent answering).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    packages: Option<PackageCheck>,
    observed_at: u64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PackageCheck {
    Checked,
    NotChecked,
}
impl Observation {
    fn new(kind: ObservationKind) -> Self {
        Self {
            kind,
            power: None,
            configuration_changed: None,
            locked: None,
            differences: None,
            packages: None,
            observed_at: now(),
        }
    }
    fn valid(&self) -> bool {
        self.observed_at > 0
            && if self.kind == ObservationKind::Owned {
                self.power
                    .as_deref()
                    .is_some_and(|p| matches!(p, "running" | "stopped"))
                    && self.configuration_changed.is_some()
                    && self.locked.is_some()
                    && self.differences.as_ref().is_none_or(|found| {
                        found.len() <= 8 + 128 && found.iter().all(super::drift::Difference::valid)
                    })
                    && (self.packages.is_none() || self.differences.is_some())
            } else {
                self.power.is_none()
                    && self.configuration_changed.is_none()
                    && self.locked.is_none()
                    && self.differences.is_none()
                    && self.packages.is_none()
            }
    }
}
fn normalized(op: &Operation) -> Operation {
    let mut op = op.clone();
    op.workflow = None;
    op.note = HISTORICAL.into();
    if let Some(start) = op.first_start.as_mut() {
        start.without_network_observation();
    }
    op
}
fn incomplete_source(op: &Operation) -> Operation {
    let mut op = normalized(op);
    op.note = INCOMPLETE.into();
    op
}
impl Environment {
    pub(super) fn cleanup_operation(&self) -> Option<&str> {
        (self.origin == Origin::IncompleteCleanup).then_some(self.source.id.as_str())
    }
    pub(super) fn from_incomplete(
        source: &Operation,
        review: deletion::Review,
    ) -> Result<Self, String> {
        let record = Self {
            origin: Origin::IncompleteCleanup,
            source: Box::new(incomplete_source(source)),
            deletion: Some(Box::new(review)),
            deletion_check: None,
            deletion_attempt: None,
            observation: None,
            check: None,
        };
        if !record.valid() {
            return Err(STORAGE.into());
        }
        Ok(record)
    }

    pub(super) fn invalidate_observation(&mut self) {
        self.observation = None;
        self.check = None;
    }

    pub(super) fn instance_id(&self) -> &str {
        &self
            .source
            .creation
            .as_ref()
            .expect("validated creation")
            .instance_id
    }
    fn valid(&self) -> bool {
        (match self.origin {
            Origin::Provisioned => {
                self.source.phase == Phase::Provisioned && self.source.note == HISTORICAL
            }
            Origin::IncompleteCleanup => {
                creation_recovery::retain(&self.source)
                    && self.source.provisioned.is_none()
                    && self.source.note == INCOMPLETE
                    && self.observation.is_none()
                    && self.check.is_none()
            }
        }) && self.source.validate()
            && self
                .deletion
                .as_ref()
                .is_none_or(|review| review.valid(&self.source))
            && self
                .deletion_check
                .as_ref()
                .is_none_or(|id| uuid::Uuid::parse_str(id).is_ok())
            && self.deletion_attempt.as_ref().is_none_or(|a| {
                a.valid(&self.source)
                    && self
                        .deletion
                        .as_ref()
                        .is_some_and(|review| a.matches_review(review))
            })
            && self.source.workflow.is_none()
            && serde_json::to_value(&self.source).ok()
                == serde_json::to_value(match self.origin {
                    Origin::Provisioned => normalized(&self.source),
                    Origin::IncompleteCleanup => incomplete_source(&self.source),
                })
                .ok()
            && self.observation.as_ref().is_none_or(Observation::valid)
            && self
                .check
                .as_ref()
                .is_none_or(|id| uuid::Uuid::parse_str(id).is_ok())
    }
}
pub(super) fn valid_registry(records: &[Environment]) -> bool {
    let mut identities = std::collections::HashSet::new();
    records.len() <= MAX_ENVIRONMENTS
        && records.iter().all(|record| {
            record.valid()
                && identities.insert((record.source.endpoint.as_str(), record.instance_id()))
        })
}
pub(super) fn capture(
    operations: &[Operation],
    records: &mut Vec<Environment>,
) -> Result<(), String> {
    for op in operations
        .iter()
        .filter(|op| op.phase == Phase::Provisioned)
    {
        let source = normalized(op);
        let instance = &source.creation.as_ref().ok_or(STORAGE)?.instance_id;
        if let Some(existing) = records
            .iter()
            .find(|r| r.source.endpoint == source.endpoint && r.instance_id() == instance)
        {
            if serde_json::to_value(&existing.source).map_err(|_| STORAGE)?
                != serde_json::to_value(&source).map_err(|_| STORAGE)?
            {
                return Err("Retained environment evidence conflicts with its completed operation. Nothing was replaced.".into());
            }
        } else {
            if records.len() >= MAX_ENVIRONMENTS {
                return Err("Retained environment capacity reached. Existing records were preserved; no automatic eviction.".into());
            }
            records.push(Environment {
                origin: Origin::Provisioned,
                source: Box::new(source),
                deletion: None,
                deletion_attempt: None,
                deletion_check: None,
                observation: None,
                check: None,
            });
        }
    }
    Ok(())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    origin: Origin,
    recreated_from: Option<crate::proxmox_direct::provisioning::plan::RecreationSource>,
    recreation: Option<crate::proxmox_direct::provisioning::plan::Request>,
    instance_id: String,
    operation_id: String,
    endpoint: String,
    target: Target,
    name: String,
    definition_hash: String,
    canonical_yaml: String,
    plan_hash: String,
    guest_user: String,
    provisioned: Option<provisioned::Provisioned>,
    observation: Option<Observation>,
    deletion: Option<Box<super::deletion::Review>>,
    deletion_attempt: Option<Box<super::deletion::execution::Attempt>>,
}
pub(super) fn summary(record: &Environment) -> Result<Summary, String> {
    let source = &record.source;
    let creation = source.creation.as_ref().ok_or(STORAGE)?;
    let definition =
        vmanyware_definition::Definition::parse(&creation.canonical_yaml).map_err(|_| STORAGE)?;
    Ok(Summary {
        origin: record.origin,
        recreated_from: creation.recreation_source().cloned(),
        recreation: record
            .deletion_attempt
            .as_ref()
            .filter(|attempt| attempt.retired())
            .map(|_| creation.mapping()),
        instance_id: creation.instance_id.clone(),
        operation_id: source.id.clone(),
        endpoint: source.endpoint.clone(),
        target: source.target.clone(),
        name: source.name.clone(),
        definition_hash: definition.hash().map_err(|_| STORAGE)?,
        canonical_yaml: creation.canonical_yaml.clone(),
        plan_hash: creation.plan_hash.clone(),
        guest_user: creation.guest_user().into(),
        provisioned: source.provisioned.clone(),
        observation: record.observation.clone(),
        deletion: record.deletion.clone(),
        deletion_attempt: record.deletion_attempt.clone(),
    })
}
impl Provider {
    async fn observe_environment(
        &self,
        source: &Operation,
        connection: u64,
    ) -> Result<Observation, String> {
        tokio::time::timeout(std::time::Duration::from_secs(50), async {
            let inventory = self.inventory(connection).await?;
            if !inventory.machines.iter().any(|m| {
                m.node == source.target.node
                    && m.vmid == source.target.vmid
                    && m.kind == MachineKind::Qemu
            }) {
                return Ok(Observation::new(ObservationKind::NotVisible));
            }
            let path = [
                "nodes",
                &source.target.node,
                "qemu",
                &source.target.vmid.to_string(),
                "config",
            ];
            let before: Value = self.get(&path, &[("current", "1")]).await?;
            let config: Config = serde_json::from_value(before.clone()).map_err(|_| INVALID)?;
            let creation = source.creation.as_ref().ok_or(INVALID)?;
            if config.template
                || before.get("description").and_then(Value::as_str)
                    != Some(creation.marker().as_str())
            {
                return Ok(Observation::new(ObservationKind::IdentityMismatch));
            }
            if config.digest.len() != 40 || !config.digest.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(INVALID.into());
            }
            let power = self.power(&source.target).await?;
            let after: Value = self.get(&path, &[("current", "1")]).await?;
            if before != after {
                return Err("Configuration changed during observation.".into());
            }
            let mut differences = super::drift::differences(&before, source)?;
            // Inside the guest, only when it runs; a failed read is reported, not guessed.
            let packages = if power == "running" {
                match self.package_drift(source).await {
                    Ok(found) => {
                        differences.extend(found);
                        PackageCheck::Checked
                    }
                    Err(_) => PackageCheck::NotChecked,
                }
            } else {
                PackageCheck::NotChecked
            };
            let expected = source
                .first_start
                .as_ref()
                .ok_or(INVALID)?
                .retained_digest(source);
            Ok(Observation {
                kind: ObservationKind::Owned,
                power: Some(power),
                configuration_changed: Some(config.digest != expected),
                locked: Some(config.lock.is_some()),
                differences: Some(differences),
                packages: Some(packages),
                observed_at: now(),
            })
        })
        .await
        .map_err(|_| "Environment observation timed out.")?
    }
}
impl DirectProxmox {
    pub(super) fn list_environments(&self) -> Result<Vec<Summary>, String> {
        self.journal.access(|saved| {
            let mut rows: Vec<_> = saved
                .environments
                .iter()
                .map(summary)
                .collect::<Result<_, _>>()?;
            rows.sort_by(|a, b| {
                a.endpoint
                    .cmp(&b.endpoint)
                    .then(a.name.cmp(&b.name))
                    .then(a.instance_id.cmp(&b.instance_id))
            });
            Ok(rows)
        })
    }
    pub(super) async fn observe_retained_environment(
        &self,
        connection: u64,
        instance: &str,
    ) -> Result<Summary, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let check = uuid::Uuid::new_v4().to_string();
        let source = self.journal.access(|saved| {
            let record = saved
                .environments
                .iter_mut()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .ok_or(INVALID)?;
            if record.origin != Origin::Provisioned || record.deletion_attempt.is_some() {return Err("Read the retained deletion outcome; this instance cannot be observed as an active guest.".into());}
            record.observation = None;
            record.check = Some(check.clone());
            Ok(record.source.clone())
        })?;
        let result = provider.observe_environment(&source, connection).await;
        self.provider(connection)?;
        self.journal.access(|saved| {
            let record = saved
                .environments
                .iter_mut()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .ok_or(INVALID)?;
            if record.check.as_deref() != Some(&check) {
                return Err("A newer environment observation superseded this response.".into());
            }
            record.observation =
                Some(result.unwrap_or_else(|_| Observation::new(ObservationKind::Unavailable)));
            record.check = None;
            summary(record)
        })
    }
    pub(super) async fn prepare_environment_ssh(
        &self,
        connection: u64,
        instance: &str,
    ) -> Result<EnvironmentSsh, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let source = self.journal.access(|saved| {
            saved
                .environments
                .iter()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .filter(|r|r.origin == Origin::Provisioned && r.deletion_attempt.is_none())
                .map(|r| r.source.clone())
                .ok_or_else(|| "Deletion/retirement or missing identity prevents SSH preparation for this saved instance.".to_string())
        })?;
        let network = provider
            .environment_guest_network(&source)
            .await?
            .ok_or("The guest reports no usable IPv4 address on the VM's network card yet.")?;
        self.provider(connection)?;
        Ok(EnvironmentSsh {
            target: GuestSshTarget::from_operation(&source, &network)?,
            network,
        })
    }
}
#[derive(Serialize)]
pub struct EnvironmentSsh {
    target: GuestSshTarget,
    network: GuestNetwork,
}

#[tauri::command]
pub fn list_local_proxmox_environments(
    state: tauri::State<'_, DirectProxmox>,
) -> Result<Vec<Summary>, String> {
    state.list_environments()
}
#[tauri::command]
pub async fn observe_proxmox_environment(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    instance_id: String,
) -> Result<Summary, String> {
    state
        .observe_retained_environment(connection_id, &instance_id)
        .await
}
#[tauri::command]
pub async fn prepare_proxmox_environment_ssh(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    instance_id: String,
) -> Result<EnvironmentSsh, String> {
    state
        .prepare_environment_ssh(connection_id, &instance_id)
        .await
}

fn recreation_source(
    record: &Environment,
) -> Result<crate::proxmox_direct::provisioning::plan::RecreationSource, String> {
    let (attempt, retired_at) = record
        .deletion_attempt
        .as_ref()
        .and_then(|a| a.retirement())
        .ok_or("Recreation requires independently verified retirement of this saved instance.")?;
    let creation = record.source.creation.as_ref().ok_or(STORAGE)?;
    Ok(
        crate::proxmox_direct::provisioning::plan::RecreationSource {
            instance_id: record.instance_id().into(),
            operation_id: record.source.id.clone(),
            target: record.source.target.clone(),
            definition_hash: creation.mapping().definition_hash,
            plan_hash: creation.plan_hash.clone(),
            deletion_attempt_id: attempt.into(),
            retired_at,
            origin: record.origin,
        },
    )
}
impl DirectProxmox {
    pub(crate) fn retained_recreation_source(
        &self,
        connection: u64,
        instance: &str,
    ) -> Result<
        (
            vmanyware_definition::Definition,
            crate::proxmox_direct::provisioning::plan::RecreationSource,
        ),
        String,
    > {
        let endpoint = self.provider(connection)?.endpoint.to_string();
        self.journal.access(|saved| {
            let record = saved
                .environments
                .iter()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .ok_or(INVALID)?;
            let source = recreation_source(record)?;
            let definition = vmanyware_definition::Definition::parse(
                &record
                    .source
                    .creation
                    .as_ref()
                    .ok_or(STORAGE)?
                    .canonical_yaml,
            )
            .map_err(|_| STORAGE)?;
            Ok((definition, source))
        })
    }
}
pub(super) fn valid_recreation_sources(saved: &Saved) -> bool {
    saved
        .operations
        .iter()
        .chain(saved.environments.iter().map(|r| r.source.as_ref()))
        .all(|op| {
            op.creation
                .as_ref()
                .and_then(|c| c.recreation_source())
                .is_none_or(|source| {
                    source.operation_id != op.id
                        && saved
                            .environments
                            .iter()
                            .find(|r| {
                                r.source.endpoint == op.endpoint
                                    && r.instance_id() == source.instance_id
                            })
                            .and_then(|record| recreation_source(record).ok())
                            .is_some_and(|actual| actual == *source)
                })
        })
}

// A frozen operation is historical even after cleanup, never resumable.
pub(super) fn cleanup_retired(records: &[Environment], op: &Operation) -> bool {
    records.iter().any(|r| {
        r.source.endpoint == op.endpoint
            && r.cleanup_operation() == Some(op.id.as_str())
            && r.deletion_attempt.as_ref().is_some_and(|a| a.retired())
    })
}
pub(super) fn unfinished(op: &Operation, records: &[Environment]) -> bool {
    !op.phase.terminal() && !cleanup_retired(records, op)
}
pub(super) fn frozen_operations(
    saved: &Saved,
) -> Result<Vec<(String, String, serde_json::Value)>, String> {
    saved
        .operations
        .iter()
        .filter(|op| {
            saved.environments.iter().any(|r| {
                r.source.endpoint == op.endpoint && r.cleanup_operation() == Some(op.id.as_str())
            })
        })
        .map(|op| {
            Ok((
                op.endpoint.clone(),
                op.id.clone(),
                serde_json::to_value(op).map_err(|_| STORAGE)?,
            ))
        })
        .collect()
}
pub(super) fn preserve_frozen(
    saved: &Saved,
    before: &[(String, String, serde_json::Value)],
) -> Result<(), String> {
    for (endpoint, id, original) in before {
        if let Some(op) = saved
            .operations
            .iter()
            .find(|op| &op.endpoint == endpoint && &op.id == id)
        {
            if serde_json::to_value(op).map_err(|_| STORAGE)? != *original {
                return Err("This creation is frozen for cleanup. Its historical provisioning commands cannot run again.".into());
            }
        } else if !saved.environments.iter().any(|r| {
            &r.source.endpoint == endpoint
                && r.cleanup_operation() == Some(id.as_str())
                && r.deletion_attempt.as_ref().is_some_and(|a| a.retired())
        }) {
            return Err(
                "Keep frozen creation evidence until independent cleanup retirement.".into(),
            );
        }
    }
    Ok(())
}
