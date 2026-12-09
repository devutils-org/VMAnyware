//! Owned stopped-VM deletion, preservation and read-only absence recovery model.
use super::{Machine, Tasks};
use serde_json::{json, Value};
impl Machine {
    pub(super) fn deletion_route(
        &mut self,
        method: &str,
        path: &str,
        bytes: &[u8],
        tasks: &Tasks,
    ) -> Option<Value> {
        if !self.deletion {
            return None;
        }
        match (method, path) {
            ("POST", "/qemu/401/status/shutdown")
                if self.running
                    && !self.mutations.iter().any(|m| m == "shutdown")
                    && bytes == b"timeout=60&forceStop=0" =>
            {
                self.mutations.push("shutdown".into());
                Some(json!(tasks.shutdown))
            }
            ("GET", "/api2/json/access/permissions?path=%2Fvms%2F401") => {
                Some(json!({"/vms/401":{"VM.Audit":1,"VM.Allocate":1}}))
            }
            ("GET", "/api2/json/access/permissions?path=%2Fstorage%2Flocal-lvm") => {
                Some(json!({"/storage/local-lvm":{"Datastore.Allocate":1}}))
            }
            ("GET", "/api2/json/cluster/ha/resources" | "/api2/json/cluster/replication") => {
                Some(json!([]))
            }
            ("GET", "/storage/local-lvm/content?content=images&vmid=401") if !self.deleted => Some(
                json!([{"volid":"local-lvm:vm-401-disk-0","vmid":401,"format":"raw"},{"volid":"local-lvm:vm-401-cloudinit","vmid":401,"format":"raw"},{"volid":"local-lvm:vm-401-disk-orphan","vmid":401,"format":"raw"}]),
            ),
            ("GET", "/storage/local-lvm/content?content=images%2Ciso") => {
                if self.deleted {
                    self.post_delete_inventory_reads += 1;
                }
                let mut rows = vec![
                    json!({"volid":"local-lvm:vm-401-disk-orphan","vmid":401,"format":"raw"}),
                    json!({"volid":"local-lvm:vm-777-disk-0","vmid":777,"format":"raw"}),
                ];
                // First task-OK observation leaves a reviewed volume visible under
                // another owner. A filtered VMID inventory must not hide it.
                if !self.deleted || self.post_delete_inventory_reads == 1 {
                    rows.push(json!({"volid":"local-lvm:vm-401-disk-0","vmid":if self.deleted{777}else{401},"format":"raw"}));
                }
                if !self.deleted {
                    rows.push(
                        json!({"volid":"local-lvm:vm-401-cloudinit","vmid":401,"format":"raw"}),
                    );
                }
                Some(json!(rows))
            }
            ("GET", path)
                if !self.deleted
                    && path.starts_with("/qemu/401/snapshot/")
                    && path.ends_with("/config") =>
            {
                let (name, _) = self.snapshot.as_ref()?;
                if path != format!("/qemu/401/snapshot/{name}/config") {
                    return None;
                }
                Some(self.configuration())
            }
            ("DELETE", "/qemu/401?purge=0&destroy-unreferenced-disks=0")
                if !self.running
                    && !self.deleted
                    && self.shutdown_reads >= 2
                    && bytes.is_empty()
                    && !self.mutations.iter().any(|m| m == "delete") =>
            {
                self.mutations.push("delete".into());
                Some(json!(tasks.delete))
            }
            _ => None,
        }
    }
}
