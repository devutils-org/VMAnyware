use super::*;

// The settings the fake Proxmox reports for a provisioned kernel-lab clone.
fn matching(op: &Operation) -> serde_json::Value {
    serde_json::json!({
        "sockets": 1, "cores": 4, "memory": "8192",
        "scsi0": format!("local-lvm:vm-{}-disk-0,size=40G", op.target.vmid),
        "net0": op.cloud_init.as_ref().unwrap().network.clone(),
        "ide2": "local-lvm:vm-401-cloudinit,media=cdrom",
    })
}
fn found(config: &serde_json::Value, op: &Operation) -> Vec<(drift::Setting, String, String)> {
    drift::differences(config, op)
        .unwrap()
        .into_iter()
        .map(|d| (d.setting, d.expected, d.actual))
        .collect()
}

#[tokio::test]
async fn drift_reports_each_changed_setting_with_both_values_and_nothing_when_it_matches() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (_, op, _) = retained_environment(&state, &f).await;
    let base = matching(&op);
    assert_eq!(found(&base, &op), vec![]);
    let created = cloud_init::network_parts(&op.cloud_init.as_ref().unwrap().network).unwrap();

    let mut changed = base.clone();
    changed["cores"] = serde_json::json!(2);
    changed["sockets"] = serde_json::json!(2);
    changed["memory"] = serde_json::json!(16384);
    changed["scsi0"] =
        serde_json::json!(format!("local-lvm:vm-{}-disk-0,size=64G", op.target.vmid));
    changed["net0"] = serde_json::json!("e1000=02:00:00:00:00:02,bridge=vmbr9,tag=30");
    changed["net1"] = serde_json::json!("virtio=02:00:00:00:00:03,bridge=vmbr0");
    assert_eq!(
        found(&changed, &op),
        vec![
            (
                drift::Setting::Memory,
                "8192 MiB".into(),
                "16384 MiB".into()
            ),
            (drift::Setting::Disk, "40 GiB".into(), "64 GiB".into()),
            (
                drift::Setting::NetworkModel,
                created.model.into(),
                "e1000".into()
            ),
            (
                drift::Setting::Mac,
                created.mac.clone(),
                "02:00:00:00:00:02".into()
            ),
            (
                drift::Setting::Bridge,
                created.bridge.clone(),
                "vmbr9".into()
            ),
            (drift::Setting::Vlan, "none".into(), "30".into()),
            (drift::Setting::NetworkCards, "1".into(), "2".into()),
        ],
        "2 sockets x 2 cores is still 4 vCPUs"
    );

    let mut cpu = base.clone();
    cpu["cores"] = serde_json::json!(8);
    assert_eq!(
        found(&cpu, &op),
        vec![(drift::Setting::Cpu, "4".into(), "8".into())]
    );

    // Missing values fall back to Proxmox defaults or say what is missing.
    let mut bare = base.clone();
    for key in ["sockets", "cores", "memory", "scsi0", "net0"] {
        bare.as_object_mut().unwrap().remove(key);
    }
    assert_eq!(
        found(&bare, &op),
        vec![
            (drift::Setting::Cpu, "4".into(), "1".into()),
            (drift::Setting::Memory, "8192 MiB".into(), "512 MiB".into()),
            (drift::Setting::Disk, "40 GiB".into(), "missing".into()),
            (drift::Setting::Mac, created.mac.clone(), "missing".into()),
            (drift::Setting::NetworkCards, "1".into(), "0".into()),
        ]
    );
    let mut odd = base.clone();
    odd["memory"] = serde_json::json!("lots");
    odd["scsi0"] = serde_json::json!("local-lvm:vm-401-disk-0,size=4.5G");
    odd["net0"] = serde_json::json!("rtl8139=02:00:00:00:00:02,bridge=vmbr0");
    assert_eq!(
        found(&odd, &op),
        vec![
            (
                drift::Setting::Memory,
                "8192 MiB".into(),
                "unreadable".into()
            ),
            (drift::Setting::Disk, "40 GiB".into(), "unreadable".into()),
            (drift::Setting::Mac, created.mac, "unreadable".into()),
        ]
    );
    // MAC case alone is not a change.
    let mut lower = base;
    lower["net0"] = serde_json::json!(op.cloud_init.as_ref().unwrap().network.to_ascii_lowercase());
    assert!(found(&lower, &op)
        .iter()
        .all(|d| d.0 != drift::Setting::Mac));
}
