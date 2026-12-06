//! Read-only definition-to-template plan; no reservation, consent or dispatch.
use super::{valid_id, DirectProxmox};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub definition_name: String,
    pub definition_hash: String,
    pub node: String,
    pub template_vmid: u32,
    pub target_vmid: u32,
    pub storage: String,
    pub bridge: String,
    pub disk_device: String,
    pub guest_user: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Inputs {
    endpoint: String,
    request: Request,
    image: String,
    resources: vmanyware_definition::Resources,
    template_digest: String,
    source_disk_bytes: u64,
    cloud_init_drive: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    plan_hash: String,
    inputs: Inputs,
    unverified: Vec<&'static str>,
}

fn disk_bytes(value: &str) -> Option<u64> {
    let (digits, power) = match value.as_bytes().last()? {
        b'K' => (&value[..value.len() - 1], 1),
        b'M' => (&value[..value.len() - 1], 2),
        b'G' => (&value[..value.len() - 1], 3),
        b'T' => (&value[..value.len() - 1], 4),
        _ => (value, 0),
    };
    digits.parse::<u64>().ok()?.checked_mul(1024_u64.pow(power))
}

fn drive(key: &str) -> bool {
    ["ide", "scsi", "sata", "virtio"].iter().any(|prefix| {
        key.strip_prefix(prefix)
            .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()))
    })
}

impl DirectProxmox {
    pub(crate) async fn creation_plan(
        &self,
        connection: u64,
        request: Request,
        definition: vmanyware_definition::Definition,
    ) -> Result<Plan, String> {
        if definition.metadata.name != request.definition_name
            || definition.hash().map_err(|e| e.to_string())? != request.definition_hash
            || !(100..=999999999).contains(&request.target_vmid)
            || request.target_vmid == request.template_vmid
            || !["scsi0", "virtio0", "sata0"].contains(&request.disk_device.as_str())
            || !valid_id(&request.storage)
            || !valid_id(&request.bridge)
            || request.guest_user.is_empty()
            || request.guest_user.len() > 32
            || request.guest_user.starts_with('-')
            || !request
                .guest_user
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        {
            return Err("Select an unchanged local definition and valid target VMID, disk, storage, network and guest username.".into());
        }
        let provider = self.provider(connection)?;
        let choices = self.creation_resources(connection, &request.node).await?;
        let template = choices
            .templates
            .iter()
            .find(|template| template.vmid == request.template_vmid)
            .ok_or("The selected template is no longer visible on this node.")?;
        if template.status != "stopped" {
            return Err("The source template must be stopped.".into());
        }
        let disk_capacity = u64::from(definition.spec.resources.disk_gib) * 1024_u64.pow(3);
        let storage = choices
            .storages
            .iter()
            .find(|storage| storage.storage == request.storage)
            .ok_or("The selected VM disk storage is unavailable.")?;
        if storage
            .avail
            .is_none_or(|available| available < disk_capacity)
        {
            return Err("Known available storage must cover the requested primary disk. Space is not reserved by this check.".into());
        }
        if !choices
            .networks
            .iter()
            .any(|network| network.iface == request.bridge)
        {
            return Err("The selected bridge or virtual network is unavailable.".into());
        }
        let config: Value = provider
            .get(
                &[
                    "nodes",
                    &request.node,
                    "qemu",
                    &request.template_vmid.to_string(),
                    "config",
                ],
                &[("current", "1")],
            )
            .await?;
        let config = config
            .as_object()
            .ok_or("Unsupported template configuration.")?;
        let template_flag = config
            .get("template")
            .is_some_and(|v| v.as_bool() == Some(true) || v.as_u64() == Some(1));
        let digest = config
            .get("digest")
            .and_then(Value::as_str)
            .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("Template configuration has no valid digest.")?;
        if !template_flag || config.contains_key("lock") || config.contains_key("cicustom") {
            return Err(
                "The source must remain an unlocked template without custom Cloud-Init overrides."
                    .into(),
            );
        }
        let source_disk = config
            .get(&request.disk_device)
            .and_then(Value::as_str)
            .ok_or("The selected primary disk is missing.")?;
        let sizes: Vec<_> = source_disk
            .split(',')
            .filter_map(|part| part.strip_prefix("size="))
            .collect();
        let source_disk_bytes = if sizes.len() == 1 { disk_bytes(sizes[0]) } else { None }.filter(|size| *size > 0 && *size <= disk_capacity).ok_or("Primary disk size is unknown or larger than the requested disk. Shrinking is unsupported.")?;
        if !source_disk.split(',').next().is_some_and(|volume| {
            volume.contains(':') && !volume.starts_with('/') && !volume.contains("..")
        }) || source_disk.split(',').any(|part| part == "media=cdrom")
        {
            return Err("Select a stored primary disk, not a CD-ROM or host device.".into());
        }
        let cloud_init_drives: Vec<_> = config
            .iter()
            .filter(|(key, value)| {
                drive(key)
                    && value.as_str().is_some_and(|value| {
                        value
                            .split(',')
                            .next()
                            .and_then(|volume| volume.split_once(':'))
                            .is_some_and(|(_, path)| {
                                let file = path.rsplit('/').next().unwrap_or(path);
                                let expected = format!("vm-{}-cloudinit", request.template_vmid);
                                file == expected
                                    || file.strip_suffix(".qcow2") == Some(expected.as_str())
                                    || file.strip_suffix(".raw") == Some(expected.as_str())
                            })
                    })
            })
            .map(|(key, _)| key.clone())
            .collect();
        if cloud_init_drives.len() != 1 || cloud_init_drives[0] == request.disk_device {
            return Err("A distinct single Cloud-Init drive is required; guest Cloud-Init software remains unverified.".into());
        }
        let id: Value = provider
            .get(
                &["cluster", "nextid"],
                &[("vmid", &request.target_vmid.to_string())],
            )
            .await?;
        let observed = match id {
            Value::Number(number) => number.as_u64(),
            Value::String(value) => value
                .parse::<u64>()
                .ok()
                .filter(|number| number.to_string() == value),
            _ => None,
        };
        if observed != Some(u64::from(request.target_vmid)) {
            return Err(
                "Proxmox did not confirm the requested VMID as free. Nothing has been reserved."
                    .into(),
            );
        }
        self.provider(connection)?;
        let inputs = Inputs {
            endpoint: provider.endpoint.to_string(),
            request,
            image: definition.spec.image,
            resources: definition.spec.resources,
            template_digest: digest.into(),
            source_disk_bytes,
            cloud_init_drive: cloud_init_drives[0].clone(),
        };
        let bytes = serde_json::to_vec(&inputs).map_err(|_| "Cannot encode creation plan.")?;
        Ok(Plan {
            plan_hash: format!("{:x}", Sha256::digest(bytes)),
            inputs,
            unverified: vec![
                "Image software, default-user security and Cloud-Init inside the guest",
                "Clone/configure/start permissions and storage backend support",
                "Additional disks, allocation overhead, CPU and memory capacity",
                "DHCP/routing, SSH reachability, packages and guest readiness",
            ],
        })
    }
}

#[tauri::command]
pub async fn read_proxmox_creation_plan(
    state: tauri::State<'_, DirectProxmox>,
    definitions: tauri::State<'_, crate::local_definitions::LocalDefinitions>,
    connection_id: u64,
    request: Request,
) -> Result<Plan, String> {
    let store = definitions.inner().clone();
    let lookup = request.clone();
    let definition = tauri::async_runtime::spawn_blocking(move || {
        store.definition(&lookup.definition_name, &lookup.definition_hash)
    })
    .await
    .map_err(|_| "Cannot load the selected local definition.")??;
    state
        .creation_plan(connection_id, request, definition)
        .await
}

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateAttestation {
    pub image_verified: bool,
    pub default_user_password_locked: bool,
    pub default_user_no_authorized_keys: bool,
}
impl TemplateAttestation {
    fn complete(&self) -> bool {
        self.image_verified
            && self.default_user_password_locked
            && self.default_user_no_authorized_keys
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreationReview {
    pub instance_id: String,
    pub canonical_yaml: String,
    pub plan_hash: String,
    pub inputs: Inputs,
    pub attestation: TemplateAttestation,
}
impl CreationReview {
    pub(crate) fn valid(&self) -> bool {
        let Ok(definition) = vmanyware_definition::Definition::parse(&self.canonical_yaml) else {
            return false;
        };
        self.attestation.complete()
            && uuid::Uuid::parse_str(&self.instance_id)
                .is_ok_and(|id| id.simple().to_string() == self.instance_id)
            && definition
                .canonical_yaml()
                .is_ok_and(|yaml| yaml == self.canonical_yaml)
            && definition
                .hash()
                .is_ok_and(|hash| hash == self.inputs.request.definition_hash)
            && definition.metadata.name == self.inputs.request.definition_name
            && definition.spec.image == self.inputs.image
            && definition.spec.resources == self.inputs.resources
            && serde_json::to_vec(&self.inputs)
                .is_ok_and(|bytes| format!("{:x}", Sha256::digest(bytes)) == self.plan_hash)
    }
    pub(crate) fn desired_resources(&self) -> &vmanyware_definition::Resources {
        &self.inputs.resources
    }
    pub(crate) fn guest_user(&self) -> &str {
        &self.inputs.request.guest_user
    }
    pub(crate) fn bridge(&self) -> &str {
        &self.inputs.request.bridge
    }
    pub(crate) fn cloud_init_device(&self) -> &str {
        &self.inputs.cloud_init_drive
    }
    pub(crate) fn disk_device(&self) -> &str {
        &self.inputs.request.disk_device
    }
    pub(crate) fn source_vmid(&self) -> u32 {
        self.inputs.request.template_vmid
    }
    pub(crate) fn storage(&self) -> &str {
        &self.inputs.request.storage
    }
    pub(crate) fn marker(&self) -> String {
        format!(
            "VMAnyware instance {}\ndefinition-sha256: {}\nplan-sha256: {}",
            self.instance_id, self.inputs.request.definition_hash, self.plan_hash
        )
    }
    pub(crate) async fn revalidate_clone(
        &self,
        state: &DirectProxmox,
        connection: u64,
    ) -> Result<(), String> {
        let definition = vmanyware_definition::Definition::parse(&self.canonical_yaml)
            .map_err(|error| error.to_string())?;
        let current = state
            .creation_plan(connection, self.inputs.request.clone(), definition)
            .await?;
        if current.plan_hash != self.plan_hash {
            return Err("The retained creation plan changed. Cancel and review it again.".into());
        }
        let provider = state.provider(connection)?;
        let config: Value = provider
            .get(
                &[
                    "nodes",
                    &self.inputs.request.node,
                    "qemu",
                    &self.source_vmid().to_string(),
                    "config",
                ],
                &[("current", "1")],
            )
            .await?;
        let config = config
            .as_object()
            .ok_or("Unsupported template configuration.")?;
        let autostart = config
            .get("onboot")
            .is_some_and(|value| value.as_bool() != Some(false) && value.as_u64() != Some(0));
        if autostart
            || config.get("digest").and_then(Value::as_str)
                != Some(self.inputs.template_digest.as_str())
            || config.keys().any(|key| {
                (drive(key)
                    && key != &self.inputs.request.disk_device
                    && key != &self.inputs.cloud_init_drive)
                    || ["hookscript", "args", "vmstate", "efidisk0", "tpmstate0"]
                        .contains(&key.as_str())
                    || ["hostpci", "usb", "serial", "parallel", "unused", "virtiofs"]
                        .iter()
                        .any(|prefix| key.starts_with(prefix))
                    || (key.starts_with("net") && key != "net0")
            })
        {
            return Err("The template changed or has additional disks, host devices, hooks or network interfaces that require separate review before cloning.".into());
        }
        #[derive(Deserialize)]
        struct Feature {
            #[serde(
                rename = "hasFeature",
                deserialize_with = "super::super::template_flag"
            )]
            supported: bool,
        }
        let feature: Feature = provider
            .get(
                &[
                    "nodes",
                    &self.inputs.request.node,
                    "qemu",
                    &self.source_vmid().to_string(),
                    "feature",
                ],
                &[("feature", "clone")],
            )
            .await?;
        if !feature.supported {
            return Err("Proxmox reports that cloning this template is unsupported.".into());
        }
        state.provider(connection)?;
        Ok(())
    }
    pub(in crate::proxmox_direct) async fn owned_clone_config(
        &self,
        provider: &crate::proxmox_direct::Provider,
    ) -> Result<Value, String> {
        self.owned_clone_config_with_power(provider, "stopped")
            .await
    }
    pub(in crate::proxmox_direct) async fn owned_clone_config_with_power(
        &self,
        provider: &crate::proxmox_direct::Provider,
        expected_power: &str,
    ) -> Result<Value, String> {
        if !["stopped", "running"].contains(&expected_power) {
            return Err("Unsupported expected power state.".into());
        }
        let target = self.target();
        let config: Value = provider
            .get(
                &[
                    "nodes",
                    &target.node,
                    "qemu",
                    &target.vmid.to_string(),
                    "config",
                ],
                &[("current", "1")],
            )
            .await?;
        let object = config.clone();
        let config = config
            .as_object()
            .ok_or("Unsupported clone configuration.")?;
        let not_template = config
            .get("template")
            .is_none_or(|value| value.as_bool() == Some(false) || value.as_u64() == Some(0));
        let valid = not_template
            && config
                .get("onboot")
                .is_none_or(|value| value.as_bool() == Some(false) || value.as_u64() == Some(0))
            && !config.contains_key("lock")
            && config.get("name").and_then(Value::as_str) == Some(self.name())
            && config.get("description").and_then(Value::as_str) == Some(self.marker().as_str())
            && config
                .get("digest")
                .and_then(Value::as_str)
                .is_some_and(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            && provider.power(&target).await? == expected_power;
        if !valid {
            return Err(
                "The target is not the owned unlocked clone in the expected power state.".into(),
            );
        }
        Ok(object)
    }
    pub(in crate::proxmox_direct) async fn observe_clone(
        &self,
        provider: &crate::proxmox_direct::Provider,
    ) -> Result<bool, String> {
        self.owned_clone_config(provider).await.map(|_| true)
    }
    pub(crate) fn endpoint(&self) -> &str {
        &self.inputs.endpoint
    }
    pub(crate) fn target(&self) -> crate::proxmox_direct::actions::Target {
        crate::proxmox_direct::actions::Target {
            node: self.inputs.request.node.clone(),
            vmid: self.inputs.request.target_vmid,
            kind: crate::proxmox_direct::MachineKind::Qemu,
        }
    }
    pub(crate) fn name(&self) -> &str {
        &self.inputs.request.definition_name
    }
    pub(crate) fn digest(&self) -> &str {
        &self.inputs.template_digest
    }
}

impl DirectProxmox {
    pub(crate) async fn creation_review(
        &self,
        connection: u64,
        request: Request,
        definition: vmanyware_definition::Definition,
        expected_plan: &str,
        attestation: TemplateAttestation,
    ) -> Result<super::super::actions::Operation, String> {
        if !attestation.complete() {
            return Err("Verify the selected image and that the selected default user has a locked password and no inherited authorized keys before saving a creation review.".into());
        }
        let canonical_yaml = definition
            .canonical_yaml()
            .map_err(|error| error.to_string())?;
        let plan = self.creation_plan(connection, request, definition).await?;
        if plan.plan_hash != expected_plan {
            return Err(
                "The creation plan changed. Check and review it again before continuing.".into(),
            );
        }
        let review = CreationReview {
            instance_id: uuid::Uuid::new_v4().simple().to_string(),
            canonical_yaml,
            plan_hash: plan.plan_hash,
            inputs: plan.inputs,
            attestation,
        };
        self.retain_creation_review(connection, review)
    }
}

#[tauri::command]
pub async fn prepare_proxmox_creation(
    state: tauri::State<'_, DirectProxmox>,
    definitions: tauri::State<'_, crate::local_definitions::LocalDefinitions>,
    connection_id: u64,
    request: Request,
    plan_hash: String,
    attestation: TemplateAttestation,
) -> Result<super::super::actions::Operation, String> {
    let store = definitions.inner().clone();
    let lookup = request.clone();
    let definition = tauri::async_runtime::spawn_blocking(move || {
        store.definition(&lookup.definition_name, &lookup.definition_hash)
    })
    .await
    .map_err(|_| "Cannot load the selected local definition.")??;
    state
        .creation_review(connection_id, request, definition, &plan_hash, attestation)
        .await
}
