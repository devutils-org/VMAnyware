//! Historical provisioning completion, distinct from live health and SSH readiness.
use super::*;
use cloud_init::seed::regeneration::first_start::{guest_network::GuestNetwork, StartPhase};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Provisioned {
    network: GuestNetwork,
    observed_at: u64,
}

fn prerequisites(op: &Operation) -> bool {
    op.action == Action::Create
        && op.creation_confirmed
        && op.upid.is_some()
        && op.first_start.as_ref().is_some_and(|start| {
            start.phase == StartPhase::Started
                && start
                    .cloud_probe
                    .as_ref()
                    .is_some_and(|probe| probe.is_clean())
        })
        && op
            .packages
            .as_ref()
            .is_some_and(|packages| packages.completed())
        && op
            .post_snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.completed())
}
impl Provisioned {
    pub(super) fn valid(&self, op: &Operation) -> bool {
        prerequisites(op)
            && self.network.valid()
            && self.observed_at >= self.network.observed_at
            && self.observed_at - self.network.observed_at <= 20
            && op
                .cloud_init
                .as_ref()
                .and_then(|step| cloud_init::network_parts(&step.network))
                .is_some_and(|network| network.mac == self.network.mac)
    }
}
impl DirectProxmox {
    pub(super) async fn finish_provisioning(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        if op.phase == Phase::Provisioned {
            return Ok(op);
        }
        if op.phase != Phase::CloudInitConfigured || !prerequisites(&op) {
            return Err("Complete Cloud-Init, package verification and the definition's snapshot gate before finishing provisioning.".into());
        }
        // GET-only observation; never repeat completed guest processes to recover output.
        let network = provider.guest_network(&op).await?.ok_or(
            "No usable MAC-bound guest IPv4 address was observed. Provisioning remains unfinished.",
        )?;
        self.provider(connection)?;
        let proof = Provisioned {
            network,
            observed_at: now(),
        };
        if !proof.valid(&op) {
            return Err(INVALID.into());
        }
        self.journal.edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == id && saved.endpoint == endpoint).ok_or(INVALID)?;
            if saved.phase == Phase::Provisioned { return Ok(saved.clone()); }
            if serde_json::to_value(&*saved).map_err(|_| INVALID)? != serde_json::to_value(&op).map_err(|_| INVALID)? {
                return Err("The retained operation changed during final observation. Read its current state and try again; no mutation was sent.".into());
            }
            saved.provisioned = Some(proof);
            saved.phase = Phase::Provisioned;
            saved.note = "Provisioning completed with retained stage evidence and a fresh owned running/MAC-bound network observation. This is historical evidence; current reachability and SSH identity/authentication remain separate checks.".into();
            Ok(saved.clone())
        })
    }
}
#[tauri::command]
pub async fn finish_proxmox_provisioning(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state
        .finish_provisioning(connection_id, &operation_id)
        .await
}
