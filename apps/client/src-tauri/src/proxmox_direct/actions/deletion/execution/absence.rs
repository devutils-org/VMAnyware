//! Complete storage visibility and positive cluster VMID absence; errors are not absence.
use super::*;
#[derive(Deserialize)]
struct Entry {
    volid: String,
}
impl Provider {
    pub(super) async fn deletion_authorization(&self, target: &Target) -> Result<(), String> {
        let path = format!("/vms/{}", target.vmid);
        let value: Value = self
            .get(&["access", "permissions"], &[("path", &path)])
            .await?;
        match value.get(&path).and_then(|v|v.get("VM.Allocate")) {
            Some(Value::Bool(_))=>Ok(()),Some(v) if matches!(v.as_u64(),Some(0|1))=>Ok(()),
            _=>Err("Deletion requires effective VM.Allocate on the exact retained target. Nothing was submitted.".into()),
        }
    }
    async fn deletion_storage_visibility(&self, storage: &str) -> Result<(), String> {
        let path = format!("/storage/{storage}");
        let value: Value = self
            .get(&["access", "permissions"], &[("path", &path)])
            .await?;
        match value.get(&path).and_then(|v|v.get("Datastore.Allocate")) {
            Some(Value::Bool(_))=>Ok(()),Some(v) if matches!(v.as_u64(),Some(0|1))=>Ok(()),
            _=>Err("Complete post-deletion inventory visibility requires Datastore.Allocate on every reviewed storage.".into()),
        }
    }
    pub(super) async fn deletion_inventory(
        &self,
        target: &Target,
        scope: &Scope,
        absent: bool,
    ) -> Result<(), String> {
        tokio::time::timeout(std::time::Duration::from_secs(20),async {
            let candidate:BTreeSet<_>=scope.volumes.iter().map(|v|v.volume.as_str()).collect();
            let preserved:BTreeSet<_>=scope.preserved_owned_volumes.iter().chain(&scope.preserved_media).map(String::as_str).collect();
            let storages:BTreeSet<_>=candidate.iter().chain(&preserved).map(|v|volume_id(v).ok_or(INVALID)).collect::<Result<_,_>>()?;
            let mut observed=BTreeSet::new();
            for storage in storages {
                self.deletion_storage_visibility(storage).await?;
                // No VMID or content filter: changed owners must not hide a reviewed
                // volume. Proxmox accepts a single content type per request, so the
                // whole storage is read and checked as one inventory.
                let entries:Vec<Entry>=self.get(&["nodes",&target.node,"storage",storage,"content"],&[]).await?;
                if entries.len()>4096{return Err("Complete deletion inventory exceeds its read bound.".into());}
                for entry in entries {if volume_id(&entry.volid)!=Some(storage)||!observed.insert(entry.volid){return Err(INVALID.into());}}
                self.deletion_storage_visibility(storage).await?;
            }
            if candidate.iter().any(|v|observed.contains(*v)==absent)||preserved.iter().any(|v|!observed.contains(*v)){return Err("Reviewed removal/preservation inventory does not match the required independent observation.".into());}
            Ok(())
        }).await.map_err(|_|"Deletion inventory timed out; absence is unverified.")?
    }
    async fn deletion_free_vmid(&self, vmid: u32) -> Result<(), String> {
        let value: Value = self
            .get(&["cluster", "nextid"], &[("vmid", &vmid.to_string())])
            .await?;
        let observed = match value {
            Value::Number(n) => n.as_u64(),
            Value::String(s) => s
                .parse::<u32>()
                .ok()
                .filter(|n| n.to_string() == s)
                .map(u64::from),
            _ => None,
        };
        if observed != Some(u64::from(vmid)) {
            return Err("No authoritative free-VMID observation was obtained.".into());
        }
        Ok(())
    }
    pub(super) async fn deletion_absence(&self, review: &Review) -> Result<(), String> {
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            self.deletion_free_vmid(review.target.vmid).await?;
            self.deletion_inventory(&review.target, &review.scope, true)
                .await?;
            self.deletion_free_vmid(review.target.vmid).await
        })
        .await
        .map_err(|_| "Deletion absence observation timed out.")?
    }
}
