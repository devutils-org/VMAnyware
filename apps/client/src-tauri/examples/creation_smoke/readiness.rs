//! Fixed owned guest-agent and snapshot responses; no actual guest command runs.
use super::{form, Machine, Tasks};
use serde_json::{json, Value};
// Independent fixture contract: accept only these exact fixed command bodies.
const INSTALL_SCRIPT:&str="exec >/dev/null 2>&1; /usr/bin/apt-get -o DPkg::Lock::Timeout=60 update && exec /usr/bin/apt-get -o DPkg::Lock::Timeout=60 -o Dpkg::Options::=--force-confold --assume-yes --no-remove --no-install-recommends install -- \"$@\"";
const VERIFY_SCRIPT:&str="exec 3>&1; exec >/dev/null 2>&1; for declaration do name=${declaration%%=*}; status=$(/usr/bin/dpkg-query --show --showformat='${db:Status-Status}' -- \"$name\") || exit 1; [ \"$status\" = installed ] || exit 1; case $declaration in *=*) version=$(/usr/bin/dpkg-query --show --showformat='${Version}' -- \"$name\") || exit 1; [ \"$version\" = \"${declaration#*=}\" ] || exit 1;; esac; done; printf 'VMANYWARE_PACKAGES_VERIFIED\\n' >&3";

pub(super) fn task_status(upid: &str, reads: usize) -> Value {
    json!({"node":"owned-node","upid":upid,"status":if reads>=2{"stopped"}else{"running"},"exitstatus":if reads>=2{Some("OK")}else{None}})
}
fn clean_cloud_report() -> Value {
    let stage = json!({"errors":[],"recoverable_errors":{},"start":1.0,"finished":2.0});
    json!({"status":"done","extended_status":"done","errors":[],"recoverable_errors":{},"init-local":stage,"init":stage,"modules-config":stage,"modules-final":stage})
}
impl Machine {
    pub(super) fn readiness_route(
        &mut self,
        method: &str,
        path: &str,
        bytes: &[u8],
        tasks: &Tasks,
        public_key: &str,
    ) -> Option<Value> {
        if !self.readiness || self.cloud.is_none() {
            return None;
        }
        match (method,path) {
            ("GET","/qemu/401/cloudinit/dump?type=user")=>{
                let data=json!({"hostname":"owned-creation","manage_etc_hosts":true,"fqdn":"owned-creation.example.test","users":["default"],"ssh_authorized_keys":[public_key],"chpasswd":{"expire":false},"package_upgrade":false});
                Some(json!(format!("#cloud-config\n{}",serde_norway::to_string(&data).ok()?)))
            },
            ("GET","/qemu/401/cloudinit/dump?type=network")=>Some(json!("version: 1\nconfig:\n  - type: physical\n    name: eth0\n    mac_address: '02:00:00:00:04:01'\n    subnets:\n      - type: dhcp4\n")),
            ("PUT","/qemu/401/cloudinit") if bytes.is_empty() && !self.regenerated && !self.running=>{
                self.regenerated=true;self.mutations.push("regenerate".into());Some(Value::Null)
            },
            ("POST","/qemu/401/status/start") if bytes.is_empty() && self.regenerated && !self.mutations.iter().any(|m|m=="start")=>{
                self.mutations.push("start".into());Some(json!(tasks.start))
            },
            ("GET","/qemu/401/agent/network-get-interfaces") if self.running=>{
                self.network_reads+=1;
                Some(json!({"result":[{"name":"lo","hardware-address":"00:00:00:00:00:00","ip-addresses":[{"ip-address":"127.0.0.1","ip-address-type":"ipv4","prefix":8}]},{"name":"ens18","hardware-address":"02:00:00:00:04:01","ip-addresses":[{"ip-address":"192.0.2.41","ip-address-type":"ipv4","prefix":24}]}]}))
            },
            ("POST","/qemu/401/agent/exec") if self.running=>{
                let body:Value=serde_json::from_slice(bytes).ok()?;
                if body==json!({"command":["/usr/bin/cloud-init","status","--format","json"]}) && !self.processes[0] {
                    self.processes[0]=true;self.mutations.push("cloud-probe".into());return Some(json!({"pid":42}));
                }
                if body==json!({"command":["/usr/bin/timeout","--kill-after=30","900","/usr/bin/env","DEBIAN_FRONTEND=noninteractive","APT_LISTCHANGES_FRONTEND=none","/bin/sh","-c",INSTALL_SCRIPT,"vmanyware-packages","git"]}) && self.process_reads[0]>=2 && !self.processes[1] {
                    self.processes[1]=true;self.mutations.push("packages-install".into());return Some(json!({"pid":43}));
                }
                if body==json!({"command":["/usr/bin/timeout","--kill-after=5","60","/bin/sh","-c",VERIFY_SCRIPT,"vmanyware-package-verification","git"]}) && self.process_reads[1]>=2 && !self.processes[2] {
                    self.processes[2]=true;self.mutations.push("packages-verify".into());return Some(json!({"pid":44}));
                }
                None
            },
            ("GET",path) if path.starts_with("/qemu/401/agent/exec-status?pid=") && self.running=>{
                let pid=path.strip_prefix("/qemu/401/agent/exec-status?pid=")?.parse::<usize>().ok()?;
                if !(42..=44).contains(&pid) || !self.processes[pid-42] {return None;}
                self.process_reads[pid-42]+=1;
                if self.process_reads[pid-42]<2 {return Some(json!({"exited":false}));}
                let output=match pid {42=>clean_cloud_report().to_string(),43=>String::new(),44=>"VMANYWARE_PACKAGES_VERIFIED\n".into(),_=>return None};
                Some(json!({"exited":true,"exitcode":0,"out-data":output,"err-data":"","out-truncated":0,"err-truncated":0}))
            },
            ("GET","/qemu/401/feature?feature=snapshot") if self.running=>Some(json!({"hasFeature":1})),
            ("GET","/qemu/401/snapshot") if self.running || (self.deletion && !self.deleted)=>{
                let mut rows=vec![json!({"name":"current"})];
                if let Some((name,description))=&self.snapshot {rows.push(json!({"name":name,"description":description,"snaptime":self.snapshot_at,"vmstate":0}));}
                Some(json!(rows))
            },
            ("POST","/qemu/401/snapshot") if self.running && self.process_reads[2]>=2 && self.snapshot.is_none()=>{
                let fields=form(bytes)?;let marker=self.marker.as_ref()?;
                let instance=marker.lines().next()?.strip_prefix("VMAnyware instance ")?;
                if fields.len()!=3 || fields.get("vmstate")?!="0" || fields.get("snapname")?!=&format!("vma-{instance}") || fields.get("description")?!=&format!("{marker}\nPost-provisioning disk snapshot") {return None;}
                self.snapshot_at=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
                self.snapshot=Some((fields["snapname"].clone(),fields["description"].clone()));self.mutations.push("snapshot".into());Some(json!(tasks.snapshot))
            },
            _=>self.deletion_route(method,path,bytes,tasks),
        }
    }
}
