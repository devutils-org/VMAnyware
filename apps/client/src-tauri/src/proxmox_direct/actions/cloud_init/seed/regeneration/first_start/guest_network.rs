//! MAC-bound IPv4 observation; an address is not SSH identity or guest readiness.
use super::super::super::super::{mac_address, network_parts};
use super::*;
use std::net::Ipv4Addr;

const UNVERIFIED:&str="Guest network could not be verified. Check guest-agent availability, token permissions and the retained VM configuration. No guest command or mutation was sent.";
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GuestNetwork {
    pub(in crate::proxmox_direct::actions) ipv4: Ipv4Addr,
    interface: String,
    pub(in crate::proxmox_direct::actions) mac: String,
    pub(in crate::proxmox_direct::actions) observed_at: u64,
}
impl GuestNetwork {
    pub(in crate::proxmox_direct::actions) fn valid(&self) -> bool {
        usable(self.ipv4)
            && valid_name(&self.interface)
            && self.observed_at > 0
            && mac_address(&self.mac).as_deref() == Some(self.mac.as_str())
    }
}
#[derive(Deserialize)]
struct Network {
    result: Vec<Interface>,
}
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Interface {
    name: String,
    hardware_address: Option<String>,
    #[serde(default)]
    ip_addresses: Vec<Address>,
}
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Address {
    ip_address: String,
    ip_address_type: String,
    prefix: u8,
}
fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 15
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn usable(ip: Ipv4Addr) -> bool {
    let b = ip.octets();
    b[0] != 0
        && b[0] < 224
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_unspecified()
        && !ip.is_broadcast()
}
fn select(data: Network, mac: &str) -> Result<Option<GuestNetwork>, String> {
    if data.result.len() > 128 {
        return Err(UNVERIFIED.into());
    }
    let mut matched = false;
    let mut selected = None;
    let mut names = std::collections::HashSet::new();
    for interface in data.result {
        if !valid_name(&interface.name)
            || !names.insert(interface.name.clone())
            || interface.ip_addresses.len() > 128
        {
            return Err(UNVERIFIED.into());
        }
        if !interface
            .hardware_address
            .as_ref()
            .is_some_and(|value| value.eq_ignore_ascii_case(mac))
        {
            continue;
        }
        if matched {
            return Err(UNVERIFIED.into());
        }
        matched = true;
        for address in interface.ip_addresses {
            if address.ip_address_type != "ipv4" {
                continue;
            }
            let ip = address
                .ip_address
                .parse::<Ipv4Addr>()
                .map_err(|_| UNVERIFIED)?;
            if address.prefix == 0 || address.prefix > 32 {
                return Err(UNVERIFIED.into());
            }
            let host_mask = if address.prefix == 32 {
                0
            } else {
                u32::MAX >> address.prefix
            };
            let host = u32::from(ip) & host_mask;
            if usable(ip) && !(address.prefix < 31 && (host == 0 || host == host_mask)) {
                if selected.is_some() {
                    return Err("More than one usable IPv4 address matches the retained MAC. Select a guest address manually after inspection.".into());
                }
                selected = Some(GuestNetwork {
                    ipv4: ip,
                    interface: interface.name.clone(),
                    mac: mac.into(),
                    observed_at: now(),
                });
            }
        }
    }
    Ok(selected)
}
impl Provider {
    async fn network_guard(&self, op: &Operation, stage: &FirstStart) -> Result<(), String> {
        if stage.phase != StartPhase::Started || !self.started_creation(op, stage).await {
            return Err(UNVERIFIED.into());
        }
        let power: Value = self
            .get(
                &[
                    "nodes",
                    &op.target.node,
                    "qemu",
                    &op.target.vmid.to_string(),
                    "status",
                    "current",
                ],
                &[],
            )
            .await?;
        if power.get("vmid").and_then(Value::as_u64) != Some(u64::from(op.target.vmid))
            || power.get("status").and_then(Value::as_str) != Some("running")
            || power
                .get("qmpstatus")
                .is_some_and(|value| value.as_str() != Some("running"))
        {
            return Err(UNVERIFIED.into());
        }
        Ok(())
    }
    pub(in crate::proxmox_direct::actions) async fn guest_network(
        &self,
        op: &Operation,
    ) -> Result<Option<GuestNetwork>, String> {
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            let stage = op.first_start.as_ref().ok_or(INVALID)?;
            self.network_guard(op, stage).await?;
            let mac = network_parts(&op.cloud_init.as_ref().ok_or(INVALID)?.network)
                .ok_or(INVALID)?
                .mac;
            let network: Network = self
                .get(
                    &[
                        "nodes",
                        &op.target.node,
                        "qemu",
                        &op.target.vmid.to_string(),
                        "agent",
                        "network-get-interfaces",
                    ],
                    &[],
                )
                .await?;
            let result = select(network, &mac)?;
            self.network_guard(op, stage).await?;
            Ok(result)
        })
        .await
        .map_err(|_| UNVERIFIED)?
    }
}
impl Provider {
    /// The same machine as created, by its ownership marker, and running. A
    /// provisioned environment may change afterwards (snapshots, rollbacks,
    /// edits), so this deliberately does not pin the creation-time digest.
    async fn environment_guard(&self, op: &Operation) -> Result<(), String> {
        let creation = op.creation.as_ref().ok_or(INVALID)?;
        let vmid = op.target.vmid.to_string();
        let config: Value = self
            .get(
                &["nodes", &op.target.node, "qemu", &vmid, "config"],
                &[("current", "1")],
            )
            .await?;
        let template = config
            .get("template")
            .is_some_and(|value| value.as_u64() == Some(1) || value.as_bool() == Some(true));
        if template
            || config.get("description").and_then(Value::as_str) != Some(creation.marker().as_str())
        {
            return Err("This VM no longer carries the environment's ownership marker. No guest command was sent.".into());
        }
        let power: Value = self
            .get(
                &["nodes", &op.target.node, "qemu", &vmid, "status", "current"],
                &[],
            )
            .await?;
        if power.get("vmid").and_then(Value::as_u64) != Some(u64::from(op.target.vmid))
            || power.get("status").and_then(Value::as_str) != Some("running")
            || power
                .get("qmpstatus")
                .is_some_and(|value| value.as_str() != Some("running"))
        {
            return Err("The VM is not running. Start it, then open the terminal again.".into());
        }
        Ok(())
    }
    /// Read-only MAC-bound address of a provisioned environment, for SSH.
    pub(in crate::proxmox_direct::actions) async fn environment_guest_network(
        &self,
        op: &Operation,
    ) -> Result<Option<GuestNetwork>, String> {
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            self.environment_guard(op).await?;
            let mac = network_parts(&op.cloud_init.as_ref().ok_or(INVALID)?.network)
                .ok_or(INVALID)?
                .mac;
            let network: Network = self
                .get(
                    &["nodes", &op.target.node, "qemu", &op.target.vmid.to_string(), "agent", "network-get-interfaces"],
                    &[],
                )
                .await
                .map_err(|_| "The guest agent did not answer. Wait for the VM to finish booting, then try again.".to_string())?;
            let result = select(network, &mac)?;
            self.environment_guard(op).await?;
            Ok(result)
        })
        .await
        .map_err(|_| "The guest address check timed out. Try again.".to_string())?
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestSshTarget {
    host: String,
    port: u16,
    username: String,
    label: String,
}
impl GuestSshTarget {
    pub(in crate::proxmox_direct::actions) fn from_operation(
        operation: &Operation,
        network: &GuestNetwork,
    ) -> Result<Self, String> {
        Ok(Self {
            host: network.ipv4.to_string(),
            port: 22,
            username: operation
                .creation
                .as_ref()
                .ok_or(INVALID)?
                .guest_user()
                .to_string(),
            label: format!(
                "{} · {} / {}",
                operation.name, operation.target.node, operation.target.vmid
            ),
        })
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestSshPreparation {
    operation: Operation,
    target: GuestSshTarget,
}
impl DirectProxmox {
    pub(in crate::proxmox_direct::actions) async fn read_guest_network(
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
            let stage = saved.first_start.as_mut().ok_or(INVALID)?;
            if stage.phase != StartPhase::Started {
                return Err(
                    "Complete first-start task verification before observing the guest network."
                        .into(),
                );
            }
            stage.guest_network = None;
            stage.network_check = Some(check.clone());
            saved.note = "Reading MAC-bound guest network; readiness remains unverified.".into();
            Ok(saved.clone())
        })?;
        let result = provider.guest_network(&op).await;
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;let stage=saved.first_start.as_mut().ok_or(INVALID)?;
            if stage.network_check.as_deref()!=Some(&check){return Err("A newer guest-network observation superseded this result.".into());}
            match result {
                Ok(Some(network))=>{stage.guest_network=Some(network);saved.note="Guest-agent IPv4 observed on the retained MAC. Reachability, SSH identity, Cloud-Init completion and readiness remain unverified.".into();}
                Ok(None)=>{stage.guest_network=None;saved.note="No usable IPv4 address was observed on the retained MAC. Guest networking may still be starting; readiness is unverified.".into();}
                Err(_)=>{stage.guest_network=None;saved.note=UNVERIFIED.into();}
            }Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn prepare_guest_ssh(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<GuestSshPreparation, String> {
        let operation = self.read_guest_network(connection, id).await?;
        let network=operation.first_start.as_ref().and_then(|stage|stage.guest_network.as_ref()).ok_or("No freshly verified guest address is available. Read the network or enter an inspected address manually in SSH sessions.")?;
        let target = GuestSshTarget::from_operation(&operation, network)?;
        Ok(GuestSshPreparation { operation, target })
    }
}
#[tauri::command]
pub async fn read_proxmox_guest_network(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state.read_guest_network(connection_id, &operation_id).await
}
#[tauri::command]
pub async fn prepare_proxmox_guest_ssh(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<GuestSshPreparation, String> {
    state.prepare_guest_ssh(connection_id, &operation_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn network(ip: &str, prefix: u8) -> Network {
        serde_json::from_value(serde_json::json!({"result":[{"name":"ens18","hardware-address":"02:00:00:00:04:01","ip-addresses":[{"ip-address":ip,"ip-address-type":"ipv4","prefix":prefix}]}]})).unwrap()
    }
    #[test]
    fn guest_network_parser_rejects_non_host_ipv4_and_ambiguous_or_unbounded_metadata() {
        let mac = "02:00:00:00:04:01";
        assert_eq!(
            select(network("192.0.2.41", 24), mac)
                .unwrap()
                .unwrap()
                .ipv4
                .to_string(),
            "192.0.2.41"
        );
        for ip in [
            "0.0.0.0",
            "0.1.2.3",
            "127.0.0.1",
            "169.254.1.1",
            "224.0.0.1",
            "255.255.255.255",
            "192.0.2.0",
            "192.0.2.255",
        ] {
            assert!(select(network(ip, 24), mac).unwrap().is_none(), "{ip}");
        }
        assert!(select(network("192.0.2.0", 31), mac).unwrap().is_some());
        assert!(select(network("192.0.2.41", 32), mac).unwrap().is_some());
        for (ip, prefix) in [("invalid", 24), ("192.0.2.41", 0), ("192.0.2.41", 33)] {
            assert!(select(network(ip, prefix), mac).is_err());
        }
        let mut data = network("192.0.2.41", 24);
        data.result[0].name = "bad/name".into();
        assert!(select(data, mac).is_err());
        let mut data = network("192.0.2.41", 24);
        data.result[0].ip_addresses = (0..129)
            .map(|_| Address {
                ip_address: "192.0.2.41".into(),
                ip_address_type: "ipv4".into(),
                prefix: 24,
            })
            .collect();
        assert!(select(data, mac).is_err());
        let data = Network {
            result: (0..129)
                .map(|index| Interface {
                    name: format!("eth{index}"),
                    hardware_address: None,
                    ip_addresses: vec![],
                })
                .collect(),
        };
        assert!(select(data, mac).is_err());
    }

    /// Seeded generator: no dependency, and a failure names the seed to replay.
    struct Seeded(u64);
    impl Seeded {
        fn next(&mut self, n: u32) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) % u64::from(n)) as u32
        }
        fn address(&mut self) -> Address {
            let ip = Ipv4Addr::from((self.next(1 << 16) << 16) | self.next(1 << 16));
            Address {
                ip_address: ip.to_string(),
                ip_address_type: if self.next(5) == 0 { "ipv6" } else { "ipv4" }.into(),
                prefix: 1 + self.next(32) as u8,
            }
        }
    }
    fn outcome(result: Result<Option<GuestNetwork>, String>) -> Result<Option<Ipv4Addr>, String> {
        result.map(|found| found.map(|network| network.ipv4))
    }

    #[test]
    fn guest_network_selection_ignores_decoys_order_and_mac_case() {
        // Hex letters, so the upper-case variant really differs.
        let mac = "02:ab:cd:00:04:ef";
        for seed in 1..=2000u64 {
            let mut pick = Seeded(seed);
            let own = (0..pick.next(3))
                .map(|_| pick.address())
                .collect::<Vec<_>>();
            let decoys = (0..pick.next(4))
                .map(|index| Interface {
                    name: format!("eth{index}"),
                    hardware_address: (pick.next(3) > 0)
                        .then(|| format!("02:00:00:00:05:{index:02x}")),
                    ip_addresses: (0..pick.next(3)).map(|_| pick.address()).collect(),
                })
                .collect::<Vec<_>>();
            let build = |case_mac: &str, decoys: &[Interface], first: bool| {
                let clone = |a: &Address| Address {
                    ip_address: a.ip_address.clone(),
                    ip_address_type: a.ip_address_type.clone(),
                    prefix: a.prefix,
                };
                let own = Interface {
                    name: "ens18".into(),
                    hardware_address: Some(case_mac.into()),
                    ip_addresses: own.iter().map(clone).collect(),
                };
                let mut result = decoys
                    .iter()
                    .map(|d| Interface {
                        name: d.name.clone(),
                        hardware_address: d.hardware_address.clone(),
                        ip_addresses: d.ip_addresses.iter().map(clone).collect(),
                    })
                    .collect::<Vec<_>>();
                if first {
                    result.insert(0, own)
                } else {
                    result.push(own)
                }
                Network { result }
            };
            let alone = outcome(select(build(mac, &[], true), mac));
            assert_eq!(
                outcome(select(build(mac, &decoys, true), mac)),
                alone,
                "seed {seed}: decoys changed the result"
            );
            assert_eq!(
                outcome(select(build(mac, &decoys, false), mac)),
                alone,
                "seed {seed}: interface order changed the result"
            );
            assert_eq!(
                outcome(select(build(&mac.to_uppercase(), &decoys, true), mac)),
                alone,
                "seed {seed}: MAC case changed the result"
            );
            if let Ok(Some(ip)) = alone {
                let address = own.iter().find(|a| a.ip_address == ip.to_string()).unwrap();
                let mask = if address.prefix == 32 {
                    0
                } else {
                    u32::MAX >> address.prefix
                };
                let host = u32::from(ip) & mask;
                assert!(
                    usable(ip),
                    "seed {seed}: {ip} is not a unicast host address"
                );
                assert!(
                    address.prefix >= 31 || (host != 0 && host != mask),
                    "seed {seed}: {ip}/{} is a network or broadcast address",
                    address.prefix
                );
            }
        }
    }
}

pub(crate) mod cloud_probe;
