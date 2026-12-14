//! Reviewed passwordless image-default-user NoCloud settings, not guest readiness.
use super::*;
use serde_json::Value;
use std::fmt::Write;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CloudInitPhase {
    Review,
    Submitting,
    Applied,
    Uncertain,
    Cancelled,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CloudInitStep {
    pub(super) id: String,
    pub(super) phase: CloudInitPhase,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) seed: Option<seed::SeedInspection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed_check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) regeneration: Option<seed::regeneration::Regeneration>,
    digest: String,
    source_network: Option<String>,
    pub(super) network: String,
    guest_user: String,
    keys: Vec<String>,
    pub(super) expires_at: u64,
    pub(super) launch: String,
    connection: u64,
    confirmed: bool,
    default_user_confirmed: bool,
}
fn mac_address(value: &str) -> Option<String> {
    let bytes = value
        .split(':')
        .map(|part| {
            if part.len() == 2 {
                u8::from_str_radix(part, 16).ok()
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()?;
    if bytes.len() != 6 || bytes[0] & 1 != 0 || bytes.iter().all(|byte| *byte == 0) {
        return None;
    }
    Some(value.to_ascii_uppercase())
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct NetworkParts {
    pub(super) mac: String,
    pub(super) firewall: Option<bool>,
    pub(super) bridge: String,
    pub(super) model: &'static str,
    pub(super) tag: Option<u16>,
}
pub(super) fn network_parts(value: &str) -> Option<NetworkParts> {
    if value.len() > 256 {
        return None;
    }
    let mut fields = value.split(',');
    let (model, address) = fields.next()?.split_once('=')?;
    let model = match model {
        "virtio" => "virtio",
        "e1000" => "e1000",
        "e1000e" => "e1000e",
        _ => return None,
    };
    let mac = mac_address(address)?;
    let mut bridge = None;
    let mut firewall = None;
    let mut tag = None;
    let mut names = std::collections::HashSet::new();
    for field in fields {
        let (key, value) = field.split_once('=')?;
        if !names.insert(key) {
            return None;
        }
        match key {
            "bridge"
                if !value.is_empty()
                    && value.len() <= 15
                    && value.as_bytes()[0].is_ascii_alphanumeric()
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte)) =>
            {
                bridge = Some(value.into())
            }
            "tag" => {
                let parsed = value.parse::<u16>().ok()?;
                if !(1..=4094).contains(&parsed) || parsed.to_string() != value {
                    return None;
                }
                tag = Some(parsed);
            }
            "firewall" => {
                firewall = Some(match value {
                    "0" => false,
                    "1" => true,
                    _ => return None,
                })
            }
            _ => return None,
        }
    }
    Some(NetworkParts {
        mac,
        firewall,
        bridge: bridge?,
        model,
        tag,
    })
}
/// Keep the same supported network boundary before clone and before configuration.
pub(crate) fn supported_primary_network(
    config: &serde_json::Map<String, Value>,
    tag: Option<u16>,
) -> bool {
    config.get("net0").is_none_or(|value| {
        value
            .as_str()
            .and_then(network_parts)
            .is_some_and(|network| network.tag.is_none_or(|inherited| Some(inherited) == tag))
    }) && !config.keys().any(|key| {
        (key.starts_with("net") && key != "net0")
            || (key.starts_with("ipconfig") && key != "ipconfig0")
    })
}
fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            write!(&mut out, "%{byte:02X}").expect("string write");
        }
    }
    out
}
impl CloudInitStep {
    pub(super) fn valid(
        &self,
        creation: &super::super::provisioning::plan::CreationReview,
    ) -> bool {
        let Some(network) = network_parts(&self.network) else {
            return false;
        };
        let source_matches = match &self.source_network {
            Some(source) => network_parts(source).is_some_and(|source| {
                source.mac == network.mac
                    && source.firewall == network.firewall
                    && source.model == network.model
                    && source.tag.is_none_or(|tag| Some(tag) == network.tag)
            }),
            None => {
                network.mac.starts_with("02:")
                    && network.firewall == Some(true)
                    && network.model == "virtio"
            }
        };
        let keys = vmanyware_definition::Definition::parse(&creation.canonical_yaml)
            .and_then(|definition| definition.normalized_public_keys());
        uuid::Uuid::parse_str(&self.id).is_ok()
            && self
                .seed_check
                .as_ref()
                .is_none_or(|id| uuid::Uuid::parse_str(id).is_ok())
            && self.seed.as_ref().is_none_or(|seed| {
                self.phase == CloudInitPhase::Applied && self.seed_check.is_some() && seed.valid()
            })
            && self
                .regeneration
                .as_ref()
                .is_none_or(|stage| self.phase == CloudInitPhase::Applied && stage.valid())
            && self.digest.len() == 40
            && self.digest.bytes().all(|byte| byte.is_ascii_hexdigit())
            && source_matches
            && network.bridge == creation.bridge()
            && network.tag == creation.vlan_tag()
            && self.guest_user == creation.guest_user()
            && keys.is_ok_and(|keys| keys == self.keys)
            && (matches!(
                self.phase,
                CloudInitPhase::Review | CloudInitPhase::Cancelled
            ) || (self.confirmed && self.default_user_confirmed))
    }
}
fn settings_match(config: &Value, step: &CloudInitStep) -> bool {
    config
        .get("net0")
        .and_then(Value::as_str)
        .and_then(network_parts)
        == network_parts(&step.network)
        && config.get("ipconfig0").and_then(Value::as_str) == Some("ip=dhcp")
        && config.get("citype").and_then(Value::as_str) == Some("nocloud")
        && config.get("ciupgrade").and_then(resources::integer) == Some(0)
        && config.get("sshkeys").and_then(Value::as_str)
            == Some(encode(&step.keys.join("\n")).as_str())
        && [
            "ciuser",
            "cipassword",
            "cicustom",
            "nameserver",
            "searchdomain",
        ]
        .iter()
        .all(|key| config.get(key).is_none())
}
impl Provider {
    async fn cloud_init_base(&self, op: &Operation) -> Result<Value, String> {
        let config = self.configured_disk_config(op).await?;
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let object = config.as_object().ok_or(INVALID)?;
        if !supported_primary_network(object, creation.vlan_tag()) {
            return Err("Unsupported primary network model/options or additional guest interfaces. Review the stopped clone before configuration.".into());
        }
        let drive = config
            .get(creation.cloud_init_device())
            .and_then(Value::as_str)
            .ok_or("Cloud-Init drive is missing.")?;
        let mut fields = drive.split(',');
        let volume = fields.next().ok_or(INVALID)?;
        let Some((storage, path)) = volume.split_once(':') else {
            return Err(INVALID.into());
        };
        let expected = format!("vm-{}-cloudinit", op.target.vmid);
        let file = path.rsplit('/').next().unwrap_or(path);
        if volume.len() > 256
            || !path
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-/".contains(&byte))
            || storage != creation.storage()
            || path
                .split('/')
                .any(|part| part.is_empty() || matches!(part, "." | ".."))
            || !(file == expected
                || file.strip_suffix(".raw") == Some(expected.as_str())
                || file.strip_suffix(".qcow2") == Some(expected.as_str()))
        {
            return Err("Cloud-Init volume does not belong to this clone.".into());
        }
        let mut keys = std::collections::HashSet::new();
        let mut cdrom = false;
        for field in fields {
            let (key, value) = field.split_once('=').ok_or(INVALID)?;
            if !keys.insert(key) {
                return Err(INVALID.into());
            }
            match (key, value) {
                ("media", "cdrom") => cdrom = true,
                ("size", "4M") => {}
                _ => return Err("Unsupported Cloud-Init drive options.".into()),
            }
        }
        if !cdrom {
            return Err("Cloud-Init must be a CD-ROM drive.".into());
        }
        let networks: Vec<super::super::provisioning::Network> = self
            .get(&["nodes", &op.target.node, "network"], &[])
            .await?;
        let mut ids = std::collections::HashSet::new();
        if networks.len() > 4096
            || networks.iter().any(|network| !ids.insert(&network.iface))
            || !networks.iter().any(|network| {
                network.iface == creation.bridge()
                    && network.active
                    && ["bridge", "OVSBridge", "vnet"].contains(&network.kind.as_str())
                    && network.supports_access_vlan(creation.vlan_tag())
            })
        {
            return Err("The selected guest bridge is unavailable or ambiguous.".into());
        }
        Ok(config)
    }
    async fn put_cloud_init(&self, op: &Operation, step: &CloudInitStep) -> Result<(), String> {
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
            .append_pair("net0", &step.network)
            .append_pair("ipconfig0", "ip=dhcp")
            .append_pair("citype", "nocloud")
            .append_pair("ciupgrade", "0")
            .append_pair("sshkeys", &encode(&step.keys.join("\n")))
            .append_pair(
                "delete",
                "cicustom,cipassword,ciuser,nameserver,searchdomain",
            );
        let response = self
            .client
            .put(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form.query().unwrap_or_default().to_string())
            .send()
            .await
            .map_err(|_| "Network/Cloud-Init outcome is unknown; read settings, do not resend.")?;
        let result: Value = Self::decode(response).await?;
        if !result.is_null() {
            return Err(
                "Unrecognized Network/Cloud-Init reply; read settings, do not resend.".into(),
            );
        }
        Ok(())
    }
}
impl DirectProxmox {
    pub(super) async fn prepare_cloud_init(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        if op.phase != Phase::DiskConfigured
            || op
                .cloud_init
                .as_ref()
                .is_some_and(|step| step.phase != CloudInitPhase::Cancelled)
        {
            return Err(
                "Read the retained network/Cloud-Init stage before preparing another review."
                    .into(),
            );
        }
        let config = provider.cloud_init_base(&op).await?;
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let source_network = config
            .get("net0")
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_string)
                    .ok_or("Unsupported primary network configuration.")
            })
            .transpose()?;
        let (mac, firewall, model) = if let Some(source) = &source_network {
            let network = network_parts(source)
                .ok_or("Review unsupported network model/options before configuration.")?;
            (network.mac, network.firewall, network.model)
        } else {
            let id = uuid::Uuid::new_v4();
            let bytes = id.as_bytes();
            (
                format!(
                    "02:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                    bytes[0], bytes[1], bytes[2], bytes[3], bytes[4]
                ),
                Some(true),
                "virtio",
            )
        };
        let network = format!(
            "{model}={mac},bridge={}{}{}",
            creation.bridge(),
            firewall
                .map(|value| format!(",firewall={}", u8::from(value)))
                .unwrap_or_default(),
            creation
                .vlan_tag()
                .map(|tag| format!(",tag={tag}"))
                .unwrap_or_default()
        );
        let definition = vmanyware_definition::Definition::parse(&creation.canonical_yaml)
            .map_err(|error| error.to_string())?;
        let step = CloudInitStep {
            id: uuid::Uuid::new_v4().to_string(),
            phase: CloudInitPhase::Review,
            regeneration: None,
            seed: None,
            seed_check: None,
            digest: config
                .get("digest")
                .and_then(Value::as_str)
                .ok_or(INVALID)?
                .into(),
            source_network,
            network,
            guest_user: creation.guest_user().into(),
            keys: definition
                .normalized_public_keys()
                .map_err(|error| error.to_string())?,
            expires_at: now() + crate::proxmox_direct::actions::PROVISIONING_REVIEW_SECONDS,
            launch: self.journal.launch.clone(),
            connection,
            confirmed: false,
            default_user_confirmed: false,
        };
        if !step.valid(creation) {
            return Err("Unsupported retained network/Cloud-Init inputs.".into());
        }
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            if saved.phase != Phase::DiskConfigured
                || saved
                    .cloud_init
                    .as_ref()
                    .is_some_and(|step| step.phase != CloudInitPhase::Cancelled)
            {
                return Err(INVALID.into());
            }
            saved.cloud_init = Some(step);
            saved.note =
                "Review passwordless image-default-user NoCloud settings and DHCP network.".into();
            Ok(saved.clone())
        })
    }
    pub(super) async fn confirm_cloud_init(
        &self,
        connection: u64,
        id: &str,
        step_id: &str,
        confirmed: bool,
        default_user_confirmed: bool,
    ) -> Result<Operation, String> {
        if !confirmed || !default_user_confirmed {
            return Err("Confirm settings and verify the retained username is the image's default Cloud-Init user.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let step = op.cloud_init.as_ref().ok_or(INVALID)?;
        if step.id != step_id {
            return Err(INVALID.into());
        }
        if step.phase != CloudInitPhase::Review {
            return Ok(op);
        }
        if step.launch != self.journal.launch
            || step.connection != connection
            || step.expires_at < now()
        {
            return Err(INVALID.into());
        }
        let config = provider.cloud_init_base(&op).await?;
        if config.get("digest").and_then(Value::as_str) != Some(step.digest.as_str())
            || config.get("net0").and_then(Value::as_str) != step.source_network.as_deref()
        {
            return Err(
                "Clone configuration/network changed since review. Cancel and review again.".into(),
            );
        }
        self.provider(connection)?;
        let (op, claimed) = self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let step = saved.cloud_init.as_mut().ok_or(INVALID)?;
            if step.id != step_id {
                return Err(INVALID.into());
            }
            if step.phase != CloudInitPhase::Review {
                return Ok((saved.clone(), false));
            }
            if step.launch != self.journal.launch
                || step.connection != connection
                || step.expires_at < now()
            {
                return Err(INVALID.into());
            }
            step.confirmed = true;
            step.default_user_confirmed = true;
            step.phase = CloudInitPhase::Submitting;
            saved.note = "Network/Cloud-Init submission recorded. Do not resend.".into();
            Ok((saved.clone(), true))
        })?;
        if !claimed {
            return Ok(op);
        }
        let result = provider
            .put_cloud_init(&op, op.cloud_init.as_ref().ok_or(INVALID)?)
            .await;
        if result.is_err() {
            return self.journal.edit(|ops| {
                let saved = ops
                    .iter_mut()
                    .find(|saved| saved.id == id && saved.endpoint == endpoint)
                    .ok_or(INVALID)?;
                let step = saved.cloud_init.as_mut().ok_or(INVALID)?;
                if step.phase == CloudInitPhase::Submitting {
                    step.phase = CloudInitPhase::Uncertain;
                    saved.note =
                        "Network/Cloud-Init update is uncertain. Read settings; do not resend."
                            .into();
                }
                Ok(saved.clone())
            });
        }
        self.read_cloud_init(connection, id).await
    }
    pub(super) async fn read_cloud_init(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let step = op.cloud_init.as_ref().ok_or(INVALID)?;
        if matches!(
            step.phase,
            CloudInitPhase::Review | CloudInitPhase::Cancelled | CloudInitPhase::Applied
        ) {
            return Ok(op);
        }
        let config = provider.cloud_init_base(&op).await?;
        let matched = settings_match(&config, step);
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == id && saved.endpoint == endpoint).ok_or(INVALID)?;
            let current = saved.cloud_init.as_mut().ok_or(INVALID)?;
            if current.id != step.id { return Err(INVALID.into()); }
            if current.phase != CloudInitPhase::Applied {
                current.phase = if matched { CloudInitPhase::Applied } else { CloudInitPhase::Uncertain };
                if matched { saved.phase = Phase::CloudInitConfigured; }
                saved.note = if matched {
                    "Network/Cloud-Init config verified. Generated seed, guest boot, SSH and readiness remain unverified."
                } else {
                    "Network/Cloud-Init config differs from the retained settings. Inspect Proxmox; do not resend."
                }.into();
            }
            Ok(saved.clone())
        })
    }
}
#[tauri::command]
pub async fn prepare_proxmox_cloud_init(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state.prepare_cloud_init(connection_id, &operation_id).await
}
#[tauri::command]
pub async fn confirm_proxmox_cloud_init(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    step_id: String,
    confirmed: bool,
    default_user_confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_cloud_init(
            connection_id,
            &operation_id,
            &step_id,
            confirmed,
            default_user_confirmed,
        )
        .await
}
#[tauri::command]
pub async fn cancel_proxmox_cloud_init(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    step_id: String,
) -> Result<Operation, String> {
    let provider = state.provider(connection_id)?;
    let endpoint = provider.endpoint.to_string();
    state.journal.edit(|ops| {
        let saved = ops
            .iter_mut()
            .find(|saved| saved.id == operation_id && saved.endpoint == endpoint)
            .ok_or(INVALID)?;
        let step = saved.cloud_init.as_mut().ok_or(INVALID)?;
        if step.id != step_id
            || !matches!(
                step.phase,
                CloudInitPhase::Review | CloudInitPhase::Cancelled
            )
        {
            return Err(INVALID.into());
        }
        step.phase = CloudInitPhase::Cancelled;
        saved.note = "Network/Cloud-Init review cancelled without update.".into();
        Ok(saved.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_parser_preserves_mac_model_firewall_and_single_access_vlan() {
        for model in ["virtio", "e1000", "e1000e"] {
            for tag in [None, Some(1), Some(42), Some(4094)] {
                let suffix = tag.map(|tag| format!(",tag={tag}")).unwrap_or_default();
                assert_eq!(
                    network_parts(&format!(
                        "{model}=02:aa:bb:cc:dd:ee,firewall=0,bridge=vmbr0{suffix}"
                    )),
                    Some(NetworkParts {
                        mac: "02:AA:BB:CC:DD:EE".into(),
                        firewall: Some(false),
                        bridge: "vmbr0".into(),
                        model,
                        tag
                    })
                );
            }
            for suffix in [
                ",e1000=02:00:00:00:00:02",
                ",model=e1000",
                ",firewall=0,firewall=1",
                ",rate=10",
                ",link_down=1",
                ",mtu=1500",
                ",trunks=1;2",
                ",tag=0",
                ",tag=4095",
                ",tag=042",
                ",tag=-1",
                ",tag=42,tag=42",
                ",tag=42,tag=43",
                ",tag=42 ",
            ] {
                assert!(
                    network_parts(&format!("{model}=02:aa:bb:cc:dd:ee,bridge=vmbr0{suffix}"))
                        .is_none()
                );
            }
        }
        for raw in [
            "virtio=01:00:00:00:00:01,bridge=vmbr0",
            "virtio=00:00:00:00:00:00,bridge=vmbr0",
            "virtio=02:00:00:00:00:01,bridge=vmbr0,bridge=vmbr1",
            "virtio=02:00:00:00:00:01,bridge=vmbr0,firewall=2",
        ] {
            assert!(network_parts(raw).is_none());
        }
        assert!(network_parts(&"x".repeat(257)).is_none());
        assert_eq!(encode("ssh-ed25519 A+/=\n"), "ssh-ed25519%20A%2B%2F%3D%0A");
    }
}

pub(crate) mod seed;
