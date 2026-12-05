//! Read-only provider inputs for explicit direct provisioning; no clone dispatch.
use super::{valid_node, DirectProxmox, Machine, MachineKind};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const INVALID: &str = "Proxmox returned unsupported creation resources. Refresh and inspect the node's storage/network configuration.";

#[derive(Deserialize, Serialize)]
pub struct Storage {
    pub(super) storage: String,
    #[serde(default, deserialize_with = "super::template_flag")]
    pub(super) active: bool,
    #[serde(default, deserialize_with = "super::template_flag")]
    pub(super) enabled: bool,
    pub(super) content: String,
    pub(super) avail: Option<u64>,
}

#[derive(Deserialize, Serialize)]
pub struct Network {
    pub(super) iface: String,
    #[serde(rename = "type")]
    pub(super) kind: String,
    #[serde(default, deserialize_with = "super::template_flag")]
    pub(super) active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreationResources {
    connection_id: u64,
    node: String,
    templates: Vec<Machine>,
    storages: Vec<Storage>,
    networks: Vec<Network>,
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && ![".", ".."].contains(&value)
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

impl DirectProxmox {
    async fn creation_resources(
        &self,
        connection: u64,
        node: &str,
    ) -> Result<CreationResources, String> {
        if !valid_node(node) {
            return Err("Select a valid Proxmox node.".into());
        }
        let provider = self.provider(connection)?;
        let inventory = provider.inventory(connection).await?;
        if !inventory
            .nodes
            .iter()
            .any(|entry| entry.node == node && entry.status == "online")
        {
            return Err("This node is offline or not visible to the API token.".into());
        }
        let mut storages: Vec<Storage> = provider.get(&["nodes", node, "storage"], &[]).await?;
        let mut networks: Vec<Network> = provider.get(&["nodes", node, "network"], &[]).await?;
        let mut storage_ids = HashSet::new();
        let mut network_ids = HashSet::new();
        if storages.len() > 1024
            || networks.len() > 4096
            || storages.iter().any(|s| {
                !valid_id(&s.storage)
                    || !storage_ids.insert(s.storage.clone())
                    || s.content.len() > 1024
                    || (!s.content.is_empty() && s.content.split(',').any(|item| !valid_id(item)))
            })
            || networks.iter().any(|n| {
                !valid_id(&n.iface) || !valid_id(&n.kind) || !network_ids.insert(n.iface.clone())
            })
        {
            return Err(INVALID.into());
        }
        storages.retain(|s| {
            s.active && s.enabled && s.content.split(',').any(|content| content == "images")
        });
        networks.retain(|n| n.active && ["bridge", "OVSBridge", "vnet"].contains(&n.kind.as_str()));
        storages.sort_by(|a, b| a.storage.cmp(&b.storage));
        networks.sort_by(|a, b| a.iface.cmp(&b.iface));
        let templates: Vec<Machine> = inventory
            .machines
            .into_iter()
            .filter(|machine| {
                machine.node == node && machine.kind == MachineKind::Qemu && machine.template
            })
            .collect();
        let mut template_ids = HashSet::new();
        if templates
            .iter()
            .any(|template| !template_ids.insert(template.vmid))
        {
            return Err(INVALID.into());
        }
        self.provider(connection)?;
        Ok(CreationResources {
            connection_id: connection,
            node: node.into(),
            templates,
            storages,
            networks,
        })
    }
}

#[tauri::command]
pub async fn read_proxmox_creation_resources(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    node: String,
) -> Result<CreationResources, String> {
    state.creation_resources(connection_id, &node).await
}

pub(crate) mod plan;
#[cfg(test)]
mod tests;
