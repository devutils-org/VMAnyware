//! Read-only generated previews, never proof of attached ISO or guest readiness.
use super::*;
use sha2::{Digest, Sha256};

const SEED_INVALID: &str = "Could not verify generated Cloud-Init previews. Check access, current settings and supported content. No regeneration or start was performed.";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SeedInspection {
    config_digest: String,
    user_data_hash: String,
    network_data_hash: String,
    observed_at: u64,
}
impl SeedInspection {
    fn same_content(&self, other: &Self) -> bool {
        self.config_digest == other.config_digest
            && self.user_data_hash == other.user_data_hash
            && self.network_data_hash == other.network_data_hash
    }
    pub(super) fn valid(&self) -> bool {
        [
            (self.config_digest.as_str(), 40),
            (self.user_data_hash.as_str(), 64),
            (self.network_data_hash.as_str(), 64),
        ]
        .iter()
        .all(|(value, len)| value.len() == *len && value.bytes().all(|b| b.is_ascii_hexdigit()))
            && self.observed_at > 0
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UserData {
    hostname: String,
    manage_etc_hosts: bool,
    fqdn: String,
    users: Vec<String>,
    ssh_authorized_keys: Vec<String>,
    chpasswd: PasswordPolicy,
    #[serde(default)]
    package_upgrade: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordPolicy {
    expire: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Network {
    version: u8,
    config: Vec<NetworkEntry>,
}
#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum NetworkEntry {
    #[serde(rename = "physical")]
    Physical {
        name: String,
        mac_address: String,
        subnets: Vec<Subnet>,
    },
    #[serde(rename = "nameserver")]
    Nameserver {
        #[serde(default)]
        address: Vec<String>,
        #[serde(default)]
        search: Vec<String>,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Subnet {
    #[serde(rename = "type")]
    kind: String,
}
fn domain(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 253
        && value.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.as_bytes()[0].is_ascii_alphanumeric()
                && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
fn validate(user: &str, network: &str, name: &str, step: &CloudInitStep) -> Result<(), String> {
    if user.len() > 65536 || network.len() > 65536 || !user.starts_with("#cloud-config\n") {
        return Err(SEED_INVALID.into());
    }
    let data: UserData = serde_norway::from_str(user).map_err(|_| SEED_INVALID)?;
    if data.hostname != name
        || !data.manage_etc_hosts
        || !(data.fqdn == name
            || data
                .fqdn
                .strip_prefix(&format!("{name}."))
                .is_some_and(domain))
        || data.users != ["default"]
        || data.chpasswd.expire
        || data.package_upgrade
        || data.ssh_authorized_keys.len() != step.keys.len()
    {
        return Err(SEED_INVALID.into());
    }
    let mut keys = Vec::new();
    for key in data.ssh_authorized_keys {
        let mut key = ssh_key::PublicKey::from_openssh(&key).map_err(|_| SEED_INVALID)?;
        key.set_comment("");
        keys.push(key.to_openssh().map_err(|_| SEED_INVALID)?);
    }
    if keys != step.keys {
        return Err(SEED_INVALID.into());
    }
    let data: Network = serde_norway::from_str(network).map_err(|_| SEED_INVALID)?;
    if data.version != 1 || data.config.is_empty() || data.config.len() > 2 {
        return Err(SEED_INVALID.into());
    }
    let mac = network_parts(&step.network).ok_or(SEED_INVALID)?.mac;
    let mut physical = false;
    let mut dns = false;
    for entry in data.config {
        match entry {
            NetworkEntry::Physical {
                name,
                mac_address,
                subnets,
            } => {
                if physical
                    || name != "eth0"
                    || mac_address.to_ascii_uppercase() != mac
                    || subnets.len() != 1
                    || subnets[0].kind != "dhcp4"
                {
                    return Err(SEED_INVALID.into());
                }
                physical = true;
            }
            NetworkEntry::Nameserver { address, search } => {
                if dns
                    || address.len() > 8
                    || search.len() > 8
                    || address
                        .iter()
                        .any(|value| value.parse::<std::net::IpAddr>().is_err())
                    || search.iter().any(|value| !domain(value))
                {
                    return Err(SEED_INVALID.into());
                }
                dns = true;
            }
        }
    }
    if !physical {
        return Err(SEED_INVALID.into());
    }
    Ok(())
}
impl Provider {
    async fn seed_config(&self, op: &Operation) -> Result<Value, String> {
        let step = op.cloud_init.as_ref().ok_or(INVALID)?;
        if op.phase != Phase::CloudInitConfigured || step.phase != CloudInitPhase::Applied {
            return Err(INVALID.into());
        }
        let config = self.cloud_init_base(op).await?;
        if !settings_match(&config, step) {
            return Err(SEED_INVALID.into());
        }
        Ok(config)
    }
    async fn inspect_seed(&self, op: &Operation) -> Result<SeedInspection, String> {
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            let before = self.seed_config(op).await?;
            let path = [
                "nodes",
                &op.target.node,
                "qemu",
                &op.target.vmid.to_string(),
                "cloudinit",
                "dump",
            ];
            let user: String = self.get(&path, &[("type", "user")]).await?;
            let network: String = self.get(&path, &[("type", "network")]).await?;
            validate(
                &user,
                &network,
                &op.name,
                op.cloud_init.as_ref().ok_or(INVALID)?,
            )?;
            let after = self.seed_config(op).await?;
            if before.get("digest") != after.get("digest") {
                return Err(SEED_INVALID.into());
            }
            let result = SeedInspection {
                config_digest: after
                    .get("digest")
                    .and_then(Value::as_str)
                    .ok_or(INVALID)?
                    .into(),
                user_data_hash: format!("{:x}", Sha256::digest(user.as_bytes())),
                network_data_hash: format!("{:x}", Sha256::digest(network.as_bytes())),
                observed_at: now(),
            };
            if !result.valid() {
                return Err(SEED_INVALID.into());
            }
            Ok(result)
        })
        .await
        .map_err(|_| {
            "Cloud-Init preview inspection timed out; no regeneration or start was performed."
        })?
    }
}
impl DirectProxmox {
    pub(in super::super) async fn inspect_cloud_init_seed(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let check = uuid::Uuid::new_v4().to_string();
        let op = self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            if saved.first_start.as_ref().is_some_and(|stage|!stage.can_inspect()){return Err("The first-start stage blocks further seed inspection.".into());}
            let step = saved.cloud_init.as_mut().ok_or(INVALID)?;
            if saved.phase != Phase::CloudInitConfigured || step.phase != CloudInitPhase::Applied {
                return Err(INVALID.into());
            }
            if step.regeneration.as_ref().is_some_and(|stage| !stage.can_inspect()) {return Err("Finish or cancel the retained seed regeneration stage before a new inspection.".into());}
            step.seed = None;
            step.seed_check = Some(check.clone());
            saved.note =
                "Generated Cloud-Init preview inspection pending; no regeneration or start.".into();
            Ok(saved.clone())
        })?;
        let result = provider.inspect_seed(&op).await;
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id && saved.endpoint==endpoint).ok_or(INVALID)?;
            let step=saved.cloud_init.as_mut().ok_or(INVALID)?;
            if step.seed_check.as_deref()!=Some(&check) {return Err("A newer Cloud-Init inspection superseded this result.".into());}
            match result {
                Ok(seed)=>{step.seed=Some(seed);saved.note="Generated previews matched the retained settings at inspection time. Attached seed, guest boot and readiness remain unverified.".into();}
                Err(_)=>{step.seed=None;saved.note=SEED_INVALID.into();}
            }
            Ok(saved.clone())
        })
    }
}
#[tauri::command]
pub async fn inspect_proxmox_cloud_init_seed(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state
        .inspect_cloud_init_seed(connection_id, &operation_id)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_seed_parser_requires_exact_default_user_keys_and_dhcp_shape() {
        let definition = vmanyware_definition::Definition::parse(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../examples/kernel-lab.yaml"
        )))
        .unwrap();
        let keys = definition.normalized_public_keys().unwrap();
        let step = CloudInitStep {
            id: String::new(),
            phase: CloudInitPhase::Applied,
            regeneration: None,
            seed: None,
            seed_check: None,
            digest: String::new(),
            source_network: None,
            network: "virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1".into(),
            guest_user: "debian".into(),
            keys: keys.clone(),
            expires_at: 0,
            launch: String::new(),
            connection: 0,
            confirmed: true,
            default_user_confirmed: true,
        };
        let base = serde_json::json!({"hostname":"kernel-lab","manage_etc_hosts":true,"fqdn":"kernel-lab.example.test","users":["default"],"ssh_authorized_keys":keys,"chpasswd":{"expire":false},"package_upgrade":false});
        let user =
            |value: &Value| format!("#cloud-config\n{}", serde_norway::to_string(value).unwrap());
        let network="version: 1\nconfig:\n - type: physical\n   name: eth0\n   mac_address: '02:00:00:00:04:01'\n   subnets:\n    - type: dhcp4\n";
        assert!(validate(&user(&base), network, "kernel-lab", &step).is_ok());
        for (key, value) in [
            ("user", serde_json::json!(null)),
            ("user", serde_json::json!("debian")),
            ("user", serde_json::json!({"name":"debian"})),
            ("users", serde_json::json!(["default", "root"])),
            ("hostname", serde_json::json!("foreign")),
            ("fqdn", serde_json::json!("kernel-lab.-invalid")),
            ("ssh_authorized_keys", serde_json::json!([])),
            ("password", serde_json::json!("private fixture-secret")),
            ("runcmd", serde_json::json!(["unexpected"])),
            ("package_upgrade", serde_json::json!(true)),
            ("chpasswd", serde_json::json!({"expire":true})),
        ] {
            let mut changed = base.clone();
            changed[key] = value;
            let error = validate(&user(&changed), network, "kernel-lab", &step).unwrap_err();
            assert!(!error.contains("fixture-secret"), "{key}");
        }
        for changed in [
            network.replace("dhcp4", "dhcp6"),
            network.replace("eth0", "eth1"),
            network.replace("04:01", "99:99"),
            network.replace("version: 1", "version: 2"),
            network.replace("type: physical", "type: unexpected"),
            format!("{network}   unexpected: true\n"),
            format!("{network} - type: nameserver\n   address: [not-an-ip]\n"),
        ] {
            assert!(validate(&user(&base), &changed, "kernel-lab", &step).is_err());
        }
        assert!(validate(
            &format!("{}hostname: duplicate\n", user(&base)),
            network,
            "kernel-lab",
            &step
        )
        .is_err());
        assert!(validate(&"x".repeat(65537), network, "kernel-lab", &step).is_err());
        assert!(validate(&user(&base), &"x".repeat(65537), "kernel-lab", &step).is_err());
    }
}

pub(crate) mod regeneration;
