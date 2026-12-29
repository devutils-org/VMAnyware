//! Read-only comparison of a VM's current Proxmox settings with what VMAnyware
//! created: its definition's resources and its retained network card.
//! Reports differences; never corrects them.
use super::*;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Cpu,
    Memory,
    Disk,
    NetworkModel,
    Mac,
    Bridge,
    Vlan,
    NetworkCards,
    Package,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Difference {
    pub(in crate::proxmox_direct::actions) setting: Setting,
    pub(in crate::proxmox_direct::actions) expected: String,
    pub(in crate::proxmox_direct::actions) actual: String,
}
impl Difference {
    pub(super) fn valid(&self) -> bool {
        [&self.expected, &self.actual]
            .iter()
            .all(|text| !text.is_empty() && text.len() <= 160 && !text.contains(char::is_control))
            && self.expected != self.actual
    }
}

const MISSING: &str = "missing";
const UNREADABLE: &str = "unreadable";
const NONE: &str = "none";

fn number(config: &Value, key: &str, default: u64) -> Option<u64> {
    config.get(key).map_or(Some(default), resources::integer)
}
fn gib(bytes: u64) -> String {
    if bytes.is_multiple_of(1024_u64.pow(3)) {
        format!("{} GiB", bytes / 1024_u64.pow(3))
    } else {
        format!("{} MiB", bytes / 1024_u64.pow(2))
    }
}
fn tag(value: Option<u16>) -> String {
    value.map_or(NONE.into(), |tag| tag.to_string())
}

/// Every setting whose current value differs from the creation, in a fixed order.
/// `config` is the VM's current configuration as Proxmox returns it.
pub(super) fn differences(config: &Value, op: &Operation) -> Result<Vec<Difference>, String> {
    let creation = op.creation.as_ref().ok_or(INVALID)?;
    let wanted = creation.desired_resources();
    let created = op
        .cloud_init
        .as_ref()
        .and_then(|step| cloud_init::network_parts(&step.network))
        .ok_or(INVALID)?;
    let mut found = Vec::new();
    let mut differ = |setting, expected: String, actual: String| {
        if expected != actual {
            found.push(Difference {
                setting,
                expected,
                actual,
            });
        }
    };

    // Proxmox defaults: one socket, one core, 512 MiB.
    let cpu = number(config, "sockets", 1)
        .zip(number(config, "cores", 1))
        .and_then(|(sockets, cores)| sockets.checked_mul(cores));
    differ(
        Setting::Cpu,
        wanted.cpu.to_string(),
        cpu.map_or(UNREADABLE.into(), |cpu| cpu.to_string()),
    );
    differ(
        Setting::Memory,
        format!("{} MiB", wanted.memory_mib),
        number(config, "memory", 512).map_or(UNREADABLE.into(), |mib| format!("{mib} MiB")),
    );

    let disk = match config.get(creation.disk_device()).and_then(Value::as_str) {
        None => MISSING.to_string(),
        Some(value) => value
            .split(',')
            .next()
            .and_then(|volume| disk::volume_size(value, volume))
            .map_or(UNREADABLE.into(), gib),
    };
    differ(
        Setting::Disk,
        gib(u64::from(wanted.disk_gib) * 1024_u64.pow(3)),
        disk,
    );

    match config.get("net0").and_then(Value::as_str) {
        None => differ(Setting::Mac, created.mac.clone(), MISSING.into()),
        Some(value) => match cloud_init::network_parts(value) {
            None => differ(Setting::Mac, created.mac.clone(), UNREADABLE.into()),
            Some(now) => {
                differ(
                    Setting::NetworkModel,
                    created.model.into(),
                    now.model.into(),
                );
                differ(Setting::Mac, created.mac.clone(), now.mac);
                differ(Setting::Bridge, created.bridge.clone(), now.bridge);
                differ(Setting::Vlan, tag(created.tag), tag(now.tag));
            }
        },
    }
    let cards = config.as_object().map_or(0, |config| {
        config
            .keys()
            .filter(|key| {
                key.strip_prefix("net")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
            .count()
    });
    differ(Setting::NetworkCards, "1".into(), cards.to_string());
    Ok(found)
}
