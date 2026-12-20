//! Read-only fixed deletion review. No DELETE transport or destructive consent.
use super::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

mod management;
mod volumes;
use volumes::{fleecing_references, references, volume_id};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VolumeEffect {
    DeleteOwnedVolume,
    FleecingCleanup,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Volume {
    volume: String,
    references: Vec<String>,
    owner_verified: bool,
    effect: VolumeEffect,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Effects {
    version: u8,
    remove_vm_configuration: bool,
    remove_snapshot_metadata: bool,
    remove_vm_permissions: bool,
    remove_vm_firewall: bool,
    cleanup_ipam_references: bool,
    cleanup_fleecing_images: bool,
    purge_jobs: bool,
    destroy_unreferenced_disks: bool,
    retain_definition: bool,
    retain_history: bool,
}
impl Default for Effects {
    fn default() -> Self {
        Self {
            version: 1,
            remove_vm_configuration: true,
            remove_snapshot_metadata: true,
            remove_vm_permissions: true,
            remove_vm_firewall: true,
            cleanup_ipam_references: true,
            cleanup_fleecing_images: true,
            purge_jobs: false,
            destroy_unreferenced_disks: false,
            retain_definition: true,
            retain_history: true,
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scope {
    config_digest: String,
    fingerprint: String,
    volumes: Vec<Volume>,
    snapshots: Vec<String>,
    preserved_media: Vec<String>,
    preserved_owned_volumes: Vec<String>,
    effects: Effects,
    management: management::DeletionManagement,
}
fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn sorted_unique<T: Ord>(items: &[T]) -> bool {
    items.windows(2).all(|pair| pair[0] < pair[1])
}
impl Scope {
    fn valid(&self) -> bool {
        hex(&self.config_digest, 40)
            && hex(&self.fingerprint, 64)
            && self.effects == Effects::default()
            && !self.management.ha_managed
            && self.management.replication_jobs.is_empty()
            && self.snapshots.len() <= 64
            && sorted_unique(&self.snapshots)
            && self.snapshots.iter().all(|s| {
                !s.is_empty()
                    && s.len() <= 128
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                    && s != "current"
            })
            && self.volumes.len() + self.preserved_owned_volumes.len() <= 256
            && self.volumes.windows(2).all(|p| p[0].volume < p[1].volume)
            && self.volumes.iter().all(|v| {
                volume_id(&v.volume).is_some()
                    && v.owner_verified
                    && !v.references.is_empty()
                    && v.references.len() <= 66
                    && sorted_unique(&v.references)
                    && v.references
                        .iter()
                        .all(|r| r.len() <= 180 && !r.chars().any(char::is_control))
            })
            && [&self.preserved_media, &self.preserved_owned_volumes]
                .iter()
                .all(|items| {
                    items.len() <= 256
                        && sorted_unique(items)
                        && items.iter().all(|v| volume_id(v).is_some())
                })
            && self
                .preserved_media
                .iter()
                .chain(&self.preserved_owned_volumes)
                .all(|v| self.volumes.iter().all(|candidate| &candidate.volume != v))
            && self
                .preserved_media
                .iter()
                .all(|v| !self.preserved_owned_volumes.contains(v))
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Review {
    id: String,
    instance_id: String,
    endpoint: String,
    target: Target,
    scope: Scope,
    observed_at: u64,
    expires_at: u64,
    launch: String,
    connection: u64,
    execution_enabled: bool,
}
impl Review {
    pub(super) fn observation(
        source: &Operation,
        scope: Scope,
        launch: &str,
        connection: u64,
    ) -> Result<Self, String> {
        let observed_at = now();
        let review = Self {
            id: uuid::Uuid::new_v4().to_string(),
            instance_id: source.creation.as_ref().ok_or(INVALID)?.instance_id.clone(),
            endpoint: source.endpoint.clone(),
            target: source.target.clone(),
            scope,
            observed_at,
            expires_at: observed_at + 120,
            launch: launch.into(),
            connection,
            execution_enabled: false,
        };
        if !review.valid(source) {
            return Err(INVALID.into());
        }
        Ok(review)
    }

    pub(super) fn valid(&self, source: &Operation) -> bool {
        uuid::Uuid::parse_str(&self.id).is_ok()
            && !self.execution_enabled
            && self.scope.valid()
            && self.observed_at > 0
            && self.expires_at == self.observed_at.saturating_add(120)
            && self.endpoint == source.endpoint
            && self.target == source.target
            && source
                .creation
                .as_ref()
                .is_some_and(|c| c.instance_id == self.instance_id)
    }
}
#[derive(Deserialize)]
struct Image {
    volid: String,
    vmid: Option<u32>,
    format: String,
}
const MAX_SCOPE_BYTES: usize = 512 * 1024;
fn bounded_bytes(value: &impl Serialize) -> Result<usize, String> {
    let bytes = serde_json::to_vec(value).map_err(|_| INVALID)?;
    if bytes.len() > MAX_SCOPE_BYTES {
        return Err("Deletion configuration scope exceeds the 512 KiB mobile review limit.".into());
    }
    Ok(bytes.len())
}
/// Checks that a configuration belongs to the retained instance. A snapshot's
/// configuration carries the snapshot's own description in place of the VM's
/// when one was given at creation, so `snapshot_description` is accepted there
/// as well; the live configuration must always carry the instance marker.
fn identity(
    value: &Value,
    source: &Operation,
    live: bool,
    snapshot_description: Option<&str>,
) -> Result<(), String> {
    let object = value.as_object().ok_or(INVALID)?;
    let creation = source.creation.as_ref().ok_or(INVALID)?;
    let description = object.get("description").and_then(Value::as_str);
    let owned = description == Some(creation.marker().as_str())
        || (!live
            && snapshot_description.is_some_and(|text| !text.is_empty())
            && description == snapshot_description);
    if !owned
        || object
            .get("template")
            .is_some_and(|v| v.as_bool() != Some(false) && v.as_u64() != Some(0))
        || object.contains_key("lock")
        || object.contains_key("snapstate")
    {
        return Err("The retained VM or snapshot identity is unverified, locked or incomplete. No deletion review was saved.".into());
    }
    if crate::proxmox_direct::unsupported_serial_console(object) {
        return Err("Serial devices require separate cleanup support unless only a virtual serial0 socket console is configured.".into());
    }
    if live {
        let protected = match object.get("protection") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(v) if matches!(v.as_u64(), Some(0 | 1)) => v.as_u64() == Some(1),
            _ => return Err(INVALID.into()),
        };
        if protected {
            return Err("This VM is protected. No protection or power setting was changed.".into());
        }
        if object.keys().any(|key| {
            ["args", "hookscript", "ivshmem"].contains(&key.as_str())
                || ["hostpci", "usb", "parallel", "virtiofs"]
                    .iter()
                    .any(|prefix| key.starts_with(prefix))
        }) {
            return Err("Custom host integration or passthrough requires a separately supported deletion scope.".into());
        }
    }
    Ok(())
}
impl Provider {
    async fn deletion_scope(&self, source: &Operation) -> Result<Scope, String> {
        let target = &source.target;
        let vmid = target.vmid.to_string();
        let live: Value = self
            .get(
                &["nodes", &target.node, "qemu", &vmid, "config"],
                &[("current", "1")],
            )
            .await?;
        let mut scope_bytes = bounded_bytes(&live)?;
        identity(&live, source, true, None)?;
        let digest = live
            .get("digest")
            .and_then(Value::as_str)
            .filter(|v| hex(v, 40))
            .ok_or(INVALID)?
            .to_string();
        if self.power(target).await? != "stopped" {
            return Err(
                "Stop the retained instance before reviewing deletion. No power action was sent."
                    .into(),
            );
        }
        self.require_no_pending(source).await?;
        let snapshots = self.snapshots(target).await?;
        if snapshots.len() > 64 || snapshots.iter().any(|s| s.provider_state.is_some()) {
            return Err("Snapshot work is incomplete or exceeds the deletion review limit.".into());
        }
        scope_bytes = scope_bytes
            .checked_add(bounded_bytes(&snapshots)?)
            .filter(|n| *n <= MAX_SCOPE_BYTES)
            .ok_or("Deletion configuration scope exceeds the 512 KiB mobile review limit.")?;
        let mut candidates = BTreeMap::new();
        let mut media = BTreeSet::new();
        if !references(&live, "live", &mut candidates, &mut media)
            || !fleecing_references(&live, &mut candidates)
        {
            return Err("Unsupported or ambiguous storage/special-section scope. Raw paths were not retained.".into());
        }
        let mut configs = BTreeMap::new();
        configs.insert("live".to_string(), live);
        for snapshot in &snapshots {
            let config: Value = self
                .get(
                    &[
                        "nodes",
                        &target.node,
                        "qemu",
                        &vmid,
                        "snapshot",
                        &snapshot.name,
                        "config",
                    ],
                    &[],
                )
                .await?;
            scope_bytes = scope_bytes
                .checked_add(bounded_bytes(&config)?)
                .filter(|n| *n <= MAX_SCOPE_BYTES)
                .ok_or("Deletion configuration scope exceeds the 512 KiB mobile review limit.")?;
            identity(&config, source, false, Some(snapshot.description.as_str()))?;
            if !references(
                &config,
                &format!("snapshot/{}", snapshot.name),
                &mut candidates,
                &mut media,
            ) {
                return Err("A saved snapshot has unsupported volume references.".into());
            }
            configs.insert(format!("snapshot/{}", snapshot.name), config);
        }
        if candidates.len() > 256 || media.len() > 256 {
            return Err("Deletion scope exceeds its volume/media limits.".into());
        }
        let storages: BTreeSet<_> = candidates
            .keys()
            .filter_map(|v| volume_id(v).map(str::to_string))
            .collect();
        let mut owners = BTreeMap::new();
        for storage in storages {
            let entries: Vec<Image> = self
                .get(
                    &["nodes", &target.node, "storage", &storage, "content"],
                    &[("content", "images"), ("vmid", &vmid)],
                )
                .await?;
            if entries.len() > 1024 {
                return Err("Storage image inventory exceeds deletion review limits.".into());
            }
            for entry in entries {
                if volume_id(&entry.volid) != Some(storage.as_str())
                    || owners.contains_key(&entry.volid)
                {
                    return Err(INVALID.into());
                }
                owners.insert(
                    entry.volid,
                    entry.vmid == Some(target.vmid)
                        && matches!(entry.format.as_str(), "raw" | "qcow2" | "vmdk"),
                );
            }
        }
        let preserved_owned_volumes = owners
            .iter()
            .filter(|(volume, owned)| {
                **owned && !candidates.contains_key(*volume) && !media.contains(*volume)
            })
            .map(|(volume, _)| volume.clone())
            .collect::<Vec<_>>();
        if candidates.len() + preserved_owned_volumes.len() > 256 {
            return Err("Combined storage scope exceeds deletion review limits.".into());
        }
        let mut volumes = Vec::new();
        for (volume, references) in candidates {
            if owners.get(&volume) != Some(&true) {
                return Err("Every candidate volume requires authoritative image-inventory owner VMID evidence.".into());
            }
            let effect = if references.contains("live:special/fleecing") {
                VolumeEffect::FleecingCleanup
            } else if references
                .iter()
                .any(|r| r.starts_with("live:") || r.ends_with(":vmstate"))
            {
                VolumeEffect::DeleteOwnedVolume
            } else {
                return Err("A snapshot-only disk has no supported fixed deletion path. Bulk destruction remains disabled.".into());
            };
            volumes.push(Volume {
                volume,
                references: references.into_iter().collect(),
                owner_verified: true,
                effect,
            });
        }
        let effects = Effects::default();
        let material = serde_json::to_vec(&(
            crate::proxmox_direct::snapshots::canonical(
                &serde_json::to_value(configs).map_err(|_| INVALID)?,
            ),
            &snapshots,
            &volumes,
            &media,
            &preserved_owned_volumes,
            &effects,
        ))
        .map_err(|_| INVALID)?;
        Ok(Scope {
            config_digest: digest,
            fingerprint: format!("{:x}", Sha256::digest(material)),
            volumes,
            snapshots: snapshots.into_iter().map(|s| s.name).collect(),
            preserved_media: media.into_iter().collect(),
            preserved_owned_volumes,
            effects,
            management: management::DeletionManagement {
                ha_managed: false,
                replication_jobs: Vec::new(),
            },
        })
    }
    pub(super) async fn review_deletion(&self, source: &Operation) -> Result<Scope, String> {
        tokio::time::timeout(std::time::Duration::from_secs(20),async {
            let vmid=source.target.vmid.to_string();
            let path=["nodes",&source.target.node,"qemu",&vmid,"config"];
            let initial:Value=self.get(&path,&[("current","1")]).await?;
            bounded_bytes(&initial)?;
            identity(&initial,source,true,None)?;
            if self.power(&source.target).await?!="stopped" {return Err("Stop the retained instance before reviewing deletion. No power action was sent.".into());}
            let first_management=self.deletion_management(&source.target).await?;
            if first_management.ha_managed || !first_management.replication_jobs.is_empty() {return Err("Configured HA or replication blocks this fixed deletion scope, including disabled/removal-pending entries.".into());}
            let first=self.deletion_scope(source).await?;
            let second=self.deletion_scope(source).await?;
            let second_management=self.deletion_management(&source.target).await?;
            if first!=second || first_management!=second_management {return Err("Deletion target, storage or management scope changed during review.".into());}
            let final_config:Value=self.get(&path,&[("current","1")]).await?;
            identity(&final_config,source,true,None)?;
            if final_config.get("digest").and_then(Value::as_str)!=Some(second.config_digest.as_str()) {return Err("Configuration changed before deletion review finished.".into());}
            if self.power(&source.target).await?!="stopped" {return Err("The retained instance no longer reports stopped power.".into());}
            self.require_no_pending(source).await?;
            if !second.valid() {return Err(INVALID.into());}
            Ok(second)
        }).await.map_err(|_|"Read-only deletion review timed out; nothing was submitted.")?
    }
}
impl DirectProxmox {
    pub(super) async fn prepare_deletion_review(
        &self,
        connection: u64,
        instance: &str,
    ) -> Result<environments::Summary, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let check = uuid::Uuid::new_v4().to_string();
        let (source, blocked) = self.journal.access(|saved| {
            let selected = saved
                .environments
                .iter()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .ok_or(INVALID)?;
            let vmid = selected.source.target.vmid;
            let excluded = selected.cleanup_operation();
            let conflict = saved.operations.iter().any(|op| {
                op.endpoint == endpoint && op.target.vmid == vmid && Some(op.id.as_str()) != excluded && environments::unfinished(op, &saved.environments)
            });
            let record = saved
                .environments
                .iter_mut()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .ok_or(INVALID)?;
            if record.deletion_attempt.is_some() {return Err("A deletion attempt already exists. Read or attach its retained task; do not prepare another deletion.".into());}
            record.deletion = None;
            record.deletion_check = Some(check.clone());
            Ok((record.source.clone(), conflict))
        })?;
        let result = if blocked {
            Err("This VM has an unfinished local action. Read its status before reviewing deletion.".into())
        } else {
            provider.review_cleanup_or_completed(&source).await
        };
        self.provider(connection)?;
        self.journal.access(|saved| {
            let excluded = saved
                .environments
                .iter()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .and_then(|r| r.cleanup_operation());
            let conflict = saved.operations.iter().any(|op| {
                op.endpoint == endpoint
                    && op.target.vmid == source.target.vmid
                    && Some(op.id.as_str()) != excluded
                    && environments::unfinished(op, &saved.environments)
            });
            let record = saved
                .environments
                .iter_mut()
                .find(|r| r.source.endpoint == endpoint && r.instance_id() == instance)
                .ok_or(INVALID)?;
            if record.deletion_check.as_deref() != Some(&check) {
                return Err("A newer deletion review superseded this response.".into());
            }
            record.deletion_check = None;
            let result = if conflict {
                Err("A local action started during deletion review. Nothing was submitted.".into())
            } else {
                result
            };
            match result {
                Ok(scope) => {
                    let observed_at = now();
                    record.deletion = Some(Box::new(Review {
                        id: uuid::Uuid::new_v4().to_string(),
                        instance_id: instance.into(),
                        endpoint,
                        target: source.target.clone(),
                        scope,
                        observed_at,
                        expires_at: observed_at + 120,
                        launch: self.journal.launch.clone(),
                        connection,
                        execution_enabled: false,
                    }));
                    Ok(Ok(environments::summary(record)?))
                }
                Err(error) => Ok(Err(error)),
            }
        })?
    }
}
#[tauri::command]
pub async fn prepare_proxmox_deletion_review(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    instance_id: String,
) -> Result<environments::Summary, String> {
    state
        .prepare_deletion_review(connection_id, &instance_id)
        .await
}

pub(crate) mod execution;
