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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vlan_tag: Option<u16>,
    pub disk_device: String,
    pub guest_user: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecreationSource {
    pub instance_id: String,
    pub operation_id: String,
    pub target: crate::proxmox_direct::actions::Target,
    pub definition_hash: String,
    pub plan_hash: String,
    pub deletion_attempt_id: String,
    pub retired_at: u64,
    pub origin: crate::proxmox_direct::actions::environments::Origin,
}
impl RecreationSource {
    fn valid(&self, inputs: &Inputs) -> bool {
        uuid::Uuid::parse_str(&self.instance_id)
            .is_ok_and(|id| id.simple().to_string() == self.instance_id)
            && uuid::Uuid::parse_str(&self.operation_id).is_ok()
            && uuid::Uuid::parse_str(&self.deletion_attempt_id).is_ok()
            && self.target.valid()
            && self.target.kind == crate::proxmox_direct::MachineKind::Qemu
            && self.definition_hash == inputs.request.definition_hash
            && self.plan_hash.len() == 64
            && self.plan_hash.bytes().all(|b| b.is_ascii_hexdigit())
            && self.retired_at > 0
    }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) firmware: Option<Box<super::firmware::Firmware>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recreation_source: Option<RecreationSource>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    plan_hash: String,
    inputs: Inputs,
    unverified: Vec<&'static str>,
}

fn guest_agent_enabled(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(value)) => value.as_u64() == Some(1),
        Some(Value::String(value)) if !value.is_empty() && value.len() <= 256 => {
            let mut enabled = false;
            let mut names = std::collections::BTreeSet::new();
            for (index, field) in value.split(',').enumerate() {
                let (key, value) = match field.split_once('=') {
                    Some(pair) => pair,
                    None if index == 0 => ("enabled", field),
                    None => return false,
                };
                let key = if key == "freeze-fs-on-backup" {
                    "freeze-fs"
                } else {
                    key
                };
                if !names.insert(key) {
                    return false;
                }
                match key {
                    "enabled" if matches!(value, "0" | "1") => enabled = value == "1",
                    "freeze-fs" | "fstrim_cloned_disks" | "sync-time-on-resume"
                        if matches!(value, "0" | "1") => {}
                    "type" if matches!(value, "virtio" | "isa") => {}
                    _ => return false,
                }
            }
            enabled
        }
        _ => false,
    }
}
const AGENT_PREPARATION: &str = "The template's QEMU Guest Agent option is disabled or unsupported. Enable it in Proxmox Options and prepare qemu-guest-agent inside the image before planning creation.";

pub(super) fn disk_bytes(value: &str) -> Option<u64> {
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
        self.creation_plan_with_source(connection, request, definition, None)
            .await
    }
    pub(crate) async fn recreation_plan(
        &self,
        connection: u64,
        instance: &str,
        request: Request,
    ) -> Result<Plan, String> {
        let (definition, source) = self.retained_recreation_source(connection, instance)?;
        self.creation_plan_with_source(connection, request, definition, Some(source))
            .await
    }
    async fn creation_plan_with_source(
        &self,
        connection: u64,
        request: Request,
        definition: vmanyware_definition::Definition,
        source: Option<RecreationSource>,
    ) -> Result<Plan, String> {
        if definition.metadata.name != request.definition_name
            || definition.hash().map_err(|e| e.to_string())? != request.definition_hash
            || !(100..=999999999).contains(&request.target_vmid)
            || request.target_vmid == request.template_vmid
            || !["scsi0", "virtio0", "sata0"].contains(&request.disk_device.as_str())
            || !valid_id(&request.storage)
            || request
                .vlan_tag
                .is_some_and(|tag| !(1..=4094).contains(&tag))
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
        if !choices.networks.iter().any(|network| {
            network.iface == request.bridge && network.supports_access_vlan(request.vlan_tag)
        }) {
            return Err("The selected network is unavailable or does not permit the chosen access VLAN. Tagged mode requires a VLAN-aware Linux bridge with an allowed VLAN.".into());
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
        if !guest_agent_enabled(config.get("agent")) {
            return Err(AGENT_PREPARATION.into());
        }
        if !super::super::actions::cloud_init::supported_primary_network(config, request.vlan_tag) {
            return Err("The template needs at most one supported primary network: VirtIO, e1000 or e1000e with a MAC address, bridge and optional firewall flag. An inherited VLAN must match the selected access tag. Trunk, rate, MTU and additional interfaces require separate support.".into());
        }
        if crate::proxmox_direct::unsupported_serial_console(config) {
            return Err("The direct client supports only a virtual serial0 socket console. Host serial ports and additional serial devices require separate support.".into());
        }
        let firmware = super::firmware::inspect(config, request.template_vmid, None, true)?;
        let required = disk_capacity
            .checked_add(super::firmware::capacity_allowance(&firmware))
            .ok_or("Requested disk capacity exceeds supported bounds.")?;
        if storage.avail.is_none_or(|available| available < required) {
            return Err("Available target storage must cover the primary disk plus a 16 MiB allowance for EFI variables. Backend allocation overhead remains unverified.".into());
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
            firmware: firmware.map(Box::new),
            recreation_source: source,
        };
        if inputs
            .recreation_source
            .as_ref()
            .is_some_and(|source| !source.valid(&inputs))
        {
            return Err(
                "The retained recreation source does not match this definition and plan.".into(),
            );
        }
        let bytes = serde_json::to_vec(&inputs).map_err(|_| "Cannot encode creation plan.")?;
        Ok(Plan {
            plan_hash: format!("{:x}", Sha256::digest(bytes)),
            inputs,
            unverified: vec![
                "Image software, default-user security, working Cloud-Init and guest-agent service preparation inside the image",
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
    retained_instance_id: Option<String>,
) -> Result<Plan, String> {
    if let Some(instance) = retained_instance_id {
        return state
            .recreation_plan(connection_id, &instance, request)
            .await;
    }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest_agent_prepared: Option<bool>,
}
impl TemplateAttestation {
    fn retained_valid(&self) -> bool {
        self.image_verified
            && self.default_user_password_locked
            && self.default_user_no_authorized_keys
            && self.guest_agent_prepared != Some(false)
    }
    fn complete(&self) -> bool {
        self.retained_valid() && self.guest_agent_prepared == Some(true)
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) efi_volume: Option<String>,
}
impl CreationReview {
    pub(crate) fn valid(&self) -> bool {
        let Ok(definition) = vmanyware_definition::Definition::parse(&self.canonical_yaml) else {
            return false;
        };
        self.inputs
            .request
            .vlan_tag
            .is_none_or(|tag| (1..=4094).contains(&tag))
            && self
                .inputs
                .firmware
                .as_ref()
                .is_none_or(|firmware| firmware.valid())
            && self.efi_volume.as_ref().is_none_or(|volume| {
                self.inputs.firmware.is_some()
                    && super::firmware::volume(
                        volume,
                        self.inputs.request.target_vmid,
                        Some(self.storage()),
                        false,
                    )
            })
            && self.inputs.recreation_source.as_ref().is_none_or(|source| {
                source.valid(&self.inputs) && source.instance_id != self.instance_id
            })
            && self.attestation.retained_valid()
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
    pub(crate) fn firmware(&self) -> Option<&super::firmware::Firmware> {
        self.inputs.firmware.as_deref()
    }
    pub(crate) fn vlan_tag(&self) -> Option<u16> {
        self.inputs.request.vlan_tag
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
        if !self.attestation.complete() {
            return Err("This review lacks explicit guest-agent image preparation confirmation. Cancel it and prepare a fresh creation review.".into());
        }
        let definition = vmanyware_definition::Definition::parse(&self.canonical_yaml)
            .map_err(|error| error.to_string())?;
        let current = match &self.inputs.recreation_source {
            Some(source) => {
                state
                    .recreation_plan(connection, &source.instance_id, self.inputs.request.clone())
                    .await?
            }
            None => {
                state
                    .creation_plan(connection, self.inputs.request.clone(), definition)
                    .await?
            }
        };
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
        if super::firmware::inspect(config, self.source_vmid(), None, true)?.as_ref()
            != self.firmware()
        {
            return Err("The reviewed template firmware changed. Review the plan again.".into());
        }
        let autostart = config
            .get("onboot")
            .is_some_and(|value| value.as_bool() != Some(false) && value.as_u64() != Some(0));
        if !guest_agent_enabled(config.get("agent")) {
            return Err(AGENT_PREPARATION.into());
        }
        if !super::super::actions::cloud_init::supported_primary_network(config, self.vlan_tag())
            || autostart
            || crate::proxmox_direct::unsupported_serial_console(config)
            || config.get("digest").and_then(Value::as_str)
                != Some(self.inputs.template_digest.as_str())
            || config.keys().any(|key| {
                (drive(key)
                    && key != &self.inputs.request.disk_device
                    && key != &self.inputs.cloud_init_drive)
                    || ["hookscript", "args", "vmstate", "tpmstate0"].contains(&key.as_str())
                    || ["hostpci", "usb", "parallel", "unused", "virtiofs"]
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
        let firmware_matches =
            super::firmware::inspect(config, target.vmid, Some(self.storage()), false)?.as_ref()
                == self.firmware();
        let same_efi_volume = self
            .efi_volume
            .as_deref()
            .is_none_or(|expected| super::firmware::backing(config) == Some(expected));
        let valid = same_efi_volume
            && firmware_matches
            && not_template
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
    ) -> Result<Option<String>, String> {
        let config = self.owned_clone_config(provider).await?;
        Ok(super::firmware::backing(
            config
                .as_object()
                .ok_or("Unsupported clone configuration.")?,
        )
        .map(str::to_string))
    }
    pub(crate) fn recreation_source(&self) -> Option<&RecreationSource> {
        self.inputs.recreation_source.as_ref()
    }
    pub(crate) fn mapping(&self) -> Request {
        self.inputs.request.clone()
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
        self.creation_review_with_source(
            connection,
            request,
            definition,
            expected_plan,
            attestation,
            None,
        )
        .await
    }
    pub(crate) async fn recreation_review(
        &self,
        connection: u64,
        instance: &str,
        request: Request,
        expected_plan: &str,
        attestation: TemplateAttestation,
    ) -> Result<super::super::actions::Operation, String> {
        let (definition, source) = self.retained_recreation_source(connection, instance)?;
        self.creation_review_with_source(
            connection,
            request,
            definition,
            expected_plan,
            attestation,
            Some(source),
        )
        .await
    }
    async fn creation_review_with_source(
        &self,
        connection: u64,
        request: Request,
        definition: vmanyware_definition::Definition,
        expected_plan: &str,
        attestation: TemplateAttestation,
        source: Option<RecreationSource>,
    ) -> Result<super::super::actions::Operation, String> {
        if !attestation.complete() {
            return Err("Verify the selected image, installed guest-agent service prepared for boot, and the selected default user with locked password and no inherited authorized keys before saving a creation review.".into());
        }
        let canonical_yaml = definition
            .canonical_yaml()
            .map_err(|error| error.to_string())?;
        let plan = self
            .creation_plan_with_source(connection, request, definition, source)
            .await?;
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
            efi_volume: None,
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
    retained_instance_id: Option<String>,
) -> Result<super::super::actions::Operation, String> {
    if let Some(instance) = retained_instance_id {
        return state
            .recreation_review(connection_id, &instance, request, &plan_hash, attestation)
            .await;
    }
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
