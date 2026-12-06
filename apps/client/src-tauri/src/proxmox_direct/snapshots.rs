//! Snapshot metadata and reviewed disk-only creation; no implicit restore authorization.
use super::{actions::Target, DirectProxmox, Provider};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
}
impl SnapshotRequest {
    fn valid(&self) -> bool {
        (2..=40).contains(&self.name.len())
            && self.name.as_bytes()[0].is_ascii_alphabetic()
            && !["current", "vzdump"].contains(&self.name.as_str())
            && valid_name(&self.name)
            && self.description.len() <= 4096
            && !self
                .description
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SnapshotReview {
    pub request: SnapshotRequest,
    pub power: String,
}
impl SnapshotReview {
    pub(super) fn valid(&self) -> bool {
        self.request.valid() && ["running", "stopped"].contains(&self.power.as_str())
    }
}

impl Provider {
    pub(super) async fn snapshot_preflight(
        &self,
        target: &Target,
        request: &SnapshotRequest,
    ) -> Result<(), String> {
        if !request.valid() {
            return Err("Use a unique snapshot name of 2–40 letters, digits, underscores or hyphens, beginning with a letter, and a description of at most 4096 bytes. Reserved names are not allowed.".into());
        }
        #[derive(Deserialize)]
        struct Feature {
            #[serde(rename = "hasFeature", deserialize_with = "super::template_flag")]
            supported: bool,
        }
        let feature: Feature = self
            .get(
                &[
                    "nodes",
                    &target.node,
                    target.route(),
                    &target.vmid.to_string(),
                    "feature",
                ],
                &[("feature", "snapshot")],
            )
            .await?;
        if !feature.supported {
            return Err("Proxmox reports that this machine's configuration/storage does not support snapshots.".into());
        }
        let snapshots = self.snapshots(target).await?;
        if snapshots.iter().any(|s| s.name == request.name) {
            return Err("This snapshot name already exists. Choose another name.".into());
        }
        if snapshots.iter().any(|s| s.provider_state.is_some()) {
            return Err("An existing snapshot has incomplete provider state. Inspect it in Proxmox before creating another.".into());
        }
        Ok(())
    }

    pub(super) async fn snapshot_observed(
        &self,
        target: &Target,
        review: &SnapshotReview,
        created_at: u64,
    ) -> Result<bool, String> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Ok(self.snapshots(target).await?.iter().any(|snapshot| {
            snapshot.name == review.request.name
                && snapshot.description == review.request.description
                && snapshot.provider_state.is_none()
                && snapshot.created_at.is_some_and(|t| {
                    t >= created_at.saturating_sub(300) && t <= now.saturating_add(300)
                })
                && match target.kind {
                    super::MachineKind::Qemu => snapshot.includes_ram == Some(false),
                    super::MachineKind::Lxc => snapshot.includes_ram != Some(true),
                }
        }))
    }
}

#[tauri::command]
pub async fn prepare_proxmox_snapshot(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    target: Target,
    request: SnapshotRequest,
) -> Result<super::actions::Operation, String> {
    state
        .prepare_action_with_snapshot(
            connection_id,
            target,
            super::actions::Action::Snapshot,
            Some(request),
        )
        .await
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub name: String,
    pub description: String,
    pub created_at: Option<u64>,
    pub includes_ram: Option<bool>,
    pub parent: Option<String>,
    /// Preserve incomplete provider state; its absence is not restore validation.
    pub provider_state: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Memory {
    Boolean(bool),
    Integer(u8),
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    #[serde(default)]
    description: String,
    snaptime: Option<u64>,
    vmstate: Option<Memory>,
    parent: Option<String>,
    snapstate: Option<String>,
}

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

impl Provider {
    pub(super) async fn snapshots(&self, target: &Target) -> Result<Vec<Snapshot>, String> {
        if !target.valid() {
            return Err("Invalid Proxmox machine.".into());
        }
        let entries: Vec<Entry> = self
            .get(
                &[
                    "nodes",
                    &target.node,
                    target.route(),
                    &target.vmid.to_string(),
                    "snapshot",
                ],
                &[],
            )
            .await?;
        if entries.len() > 4096 {
            return Err("Proxmox returned too many snapshots.".into());
        }
        let mut names = HashSet::new();
        let mut snapshots = Vec::new();
        for entry in entries {
            if !valid_name(&entry.name) || !names.insert(entry.name.clone()) {
                return Err("Proxmox returned unsupported snapshot metadata.".into());
            }
            // This synthetic entry describes the live VM, not a restorable snapshot.
            if entry.name == "current" {
                continue;
            }
            if entry.description.len() > 65536
                || entry
                    .parent
                    .as_deref()
                    .is_some_and(|name| !valid_name(name) || name == "current")
                || entry.snapstate.as_ref().is_some_and(|state| {
                    state.is_empty() || state.len() > 64 || state.chars().any(char::is_control)
                })
            {
                return Err("Proxmox returned unsupported snapshot metadata.".into());
            }
            let includes_ram = match entry.vmstate {
                None => None,
                Some(Memory::Boolean(value)) => Some(value),
                Some(Memory::Integer(0)) => Some(false),
                Some(Memory::Integer(1)) => Some(true),
                _ => return Err("Proxmox returned unsupported snapshot metadata.".into()),
            };
            snapshots.push(Snapshot {
                name: entry.name,
                description: entry.description,
                created_at: entry.snaptime.filter(|time| *time != 0),
                includes_ram,
                parent: entry.parent,
                provider_state: entry.snapstate,
            });
        }
        snapshots.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(snapshots)
    }
}

impl DirectProxmox {
    async fn snapshots(
        &self,
        connection_id: u64,
        target: &Target,
    ) -> Result<Vec<Snapshot>, String> {
        let snapshots = self.provider(connection_id)?.snapshots(target).await?;
        self.provider(connection_id)?;
        Ok(snapshots)
    }
}

#[tauri::command]
pub async fn list_proxmox_snapshots(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    target: Target,
) -> Result<Vec<Snapshot>, String> {
    state.snapshots(connection_id, &target).await
}

#[cfg(test)]
mod tests;

// Explicit recursive ordering keeps the hash stable if serde_json preserve_order
// is enabled by another workspace consumer. Values are never logged/returned.
pub(super) fn canonical(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let ordered: std::collections::BTreeMap<_, _> = map.iter().collect();
            serde_json::Value::Object(
                ordered
                    .into_iter()
                    .map(|(key, value)| (key.clone(), canonical(value)))
                    .collect(),
            )
        }
        serde_json::Value::Array(values) => {
            serde_json::Value::Array(values.iter().map(canonical).collect())
        }
        value => value.clone(),
    }
}

/// Read-only prerequisites; this value is not authorization to dispatch rollback.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreInspection {
    pub(super) endpoint: String,
    pub(super) target: Target,
    pub(super) machine_name: String,
    pub(super) snapshot: Snapshot,
    pub(super) config_digest: String,
    pub(super) snapshot_config_hash: String,
}

impl RestoreInspection {
    pub(super) fn valid(&self) -> bool {
        self.target.valid()
            && valid_name(&self.snapshot.name)
            && !["current", "vzdump"].contains(&self.snapshot.name.as_str())
            && self.machine_name.len() <= 1024
            && self.snapshot.description.len() <= 65536
            && self.snapshot.created_at.is_some_and(|time| time > 0)
            && self.snapshot.provider_state.is_none()
            && match self.target.kind {
                super::MachineKind::Qemu => self.snapshot.includes_ram == Some(false),
                super::MachineKind::Lxc => self.snapshot.includes_ram != Some(true),
            }
            && self.snapshot_config_hash.len() == 64
            && self
                .snapshot_config_hash
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
    }
}

impl DirectProxmox {
    pub(super) async fn inspect_restore(
        &self,
        connection: u64,
        target: Target,
        name: &str,
    ) -> Result<RestoreInspection, String> {
        if !target.valid() || !valid_name(name) || ["current", "vzdump"].contains(&name) {
            return Err("Select a valid stored snapshot for this machine.".into());
        }
        let provider = self.provider(connection)?;
        let inventory = provider.inventory(connection).await?;
        let machine = inventory
            .machines
            .iter()
            .find(|m| {
                m.node == target.node
                    && m.vmid == target.vmid
                    && m.kind == target.kind
                    && !m.template
            })
            .ok_or("The selected machine is unavailable or is a template.")?;
        let digest = provider.action_config(&target).await?;
        if provider.power(&target).await? != "stopped" {
            return Err("Stop this machine before reviewing snapshot restoration. Running work would be lost.".into());
        }
        let snapshot = provider
            .snapshots(&target)
            .await?
            .into_iter()
            .find(|s| s.name == name)
            .ok_or("The selected snapshot no longer exists.")?;
        if snapshot.provider_state.is_some()
            || snapshot.created_at.is_none()
            || match target.kind {
                super::MachineKind::Qemu => snapshot.includes_ram != Some(false),
                super::MachineKind::Lxc => snapshot.includes_ram == Some(true),
            }
        {
            return Err(
                "Restoration requires a complete disk-only snapshot with a known creation time."
                    .into(),
            );
        }
        let value: serde_json::Value = provider
            .get(
                &[
                    "nodes",
                    &target.node,
                    target.route(),
                    &target.vmid.to_string(),
                    "snapshot",
                    name,
                    "config",
                ],
                &[],
            )
            .await?;
        let config = value
            .as_object()
            .ok_or("Unsupported saved snapshot configuration.")?;
        if config.contains_key("vmstate")
            || config.contains_key("snapstate")
            || config.contains_key("lock")
            || config.get("snaptime").and_then(serde_json::Value::as_u64) != snapshot.created_at
            || config
                .get("description")
                .map(serde_json::Value::as_str)
                .unwrap_or(Some(""))
                != Some(snapshot.description.as_str())
        {
            return Err("Saved snapshot configuration is incomplete, includes RAM or differs from its listed identity.".into());
        }
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        hash.update(b"vmanyware-direct-restore-config-v1\0");
        hash.update(name.as_bytes());
        hash.update([0]);
        // No raw saved configuration crosses IPC.
        hash.update(
            serde_json::to_vec(&canonical(&value))
                .map_err(|_| "Unsupported saved snapshot configuration.")?,
        );
        self.provider(connection)?;
        Ok(RestoreInspection {
            endpoint: provider.endpoint.to_string(),
            target,
            machine_name: machine.name.clone().unwrap_or_default(),
            snapshot,
            config_digest: digest,
            snapshot_config_hash: format!("{:x}", hash.finalize()),
        })
    }
}

#[tauri::command]
pub async fn inspect_proxmox_restore(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    target: Target,
    snapshot_name: String,
) -> Result<RestoreInspection, String> {
    state
        .inspect_restore(connection_id, target, &snapshot_name)
        .await
}
