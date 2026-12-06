//! Read-only cluster dependencies. Empty permission-filtered lists need visibility proof.
use super::*;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct DeletionManagement {
    pub ha_managed: bool,
    pub replication_jobs: Vec<String>,
}
fn vmid(value: &str) -> Option<u32> {
    let id = value.parse::<u32>().ok()?;
    ((100..=999999999).contains(&id) && id.to_string() == value).then_some(id)
}
#[derive(Deserialize)]
struct Ha {
    sid: String,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Guest {
    Number(u32),
    Text(String),
}
#[derive(Deserialize)]
struct Replication {
    id: String,
    guest: Guest,
}
impl Provider {
    async fn deletion_audit_visibility(&self, target: &Target) -> Result<(), String> {
        let path = format!("/vms/{}", target.vmid);
        let permissions: Value = self
            .get(&["access", "permissions"], &[("path", path.as_str())])
            .await?;
        let permissions = permissions.as_object().ok_or(INVALID.to_string())?;
        let Some(privileges) = permissions.get(&path) else {
            return Err(
                "Cannot establish effective VM.Audit visibility for this target.".to_string(),
            );
        };
        let privileges = privileges.as_object().ok_or(INVALID.to_string())?;
        let Some(value) = privileges.get("VM.Audit") else {
            return Err(
                "Cannot establish effective VM.Audit visibility for this target.".to_string(),
            );
        };
        // The value denotes propagation, not whether the privilege is granted.
        match value {
            Value::Bool(_) => Ok(()),
            value if matches!(value.as_u64(), Some(0 | 1)) => Ok(()),
            _ => Err(INVALID.to_string()),
        }
    }
    pub(super) async fn deletion_management(
        &self,
        target: &Target,
    ) -> Result<DeletionManagement, String> {
        self.deletion_audit_visibility(target).await?;
        let resources: Vec<Ha> = self.get(&["cluster", "ha", "resources"], &[]).await?;
        if resources.len() > 4096 {
            return Err("Management response exceeds deletion review limits.".to_string());
        }
        let mut seen = BTreeSet::new();
        let mut ha_managed = false;
        for resource in resources {
            let (kind, id) = resource.sid.split_once(':').ok_or(INVALID.to_string())?;
            if !matches!(kind, "vm" | "ct")
                || vmid(id).is_none()
                || !seen.insert(resource.sid.clone())
            {
                return Err(INVALID.to_string());
            }
            ha_managed |= kind == "vm" && vmid(id) == Some(target.vmid);
        }
        let jobs: Vec<Replication> = self.get(&["cluster", "replication"], &[]).await?;
        if jobs.len() > 4096 {
            return Err("Management response exceeds deletion review limits.".to_string());
        }
        let mut seen = BTreeSet::new();
        let mut replication_jobs = BTreeSet::new();
        for job in jobs {
            let guest = match job.guest {
                Guest::Number(id) if (100..=999999999).contains(&id) => id,
                Guest::Text(value) => vmid(&value).ok_or(INVALID.to_string())?,
                _ => return Err(INVALID.to_string()),
            };
            let (id, index) = job.id.split_once('-').ok_or(INVALID.to_string())?;
            let number = index.parse::<u32>().map_err(|_| INVALID.to_string())?;
            if job.id.len() > 64
                || vmid(id) != Some(guest)
                || number.to_string() != index
                || !seen.insert(job.id.clone())
            {
                return Err(INVALID.to_string());
            }
            if guest == target.vmid {
                replication_jobs.insert(job.id);
            }
        }
        self.deletion_audit_visibility(target).await?;
        Ok(DeletionManagement {
            ha_managed,
            replication_jobs: replication_jobs.into_iter().collect(),
        })
    }
}
