use super::*;

#[tokio::test]
async fn primary_network_options_changed_after_review_refuse_clone_without_provider_writes() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = prepare_clone(&state, id).await;
    for network in [
        "e1000=02:00:00:00:04:01,bridge=vmbr0,tag=42",
        "e1000e=02:00:00:00:04:01,bridge=vmbr0,rate=10",
        "vmxnet3=02:00:00:00:04:01,bridge=vmbr0",
    ] {
        *f.template_network.lock().unwrap() = Some(serde_json::json!(network));
        assert!(state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
        assert_eq!(
            state.journal.read(&op.endpoint, &op.id).unwrap().phase,
            Phase::Review
        );
    }
}

#[tokio::test]
async fn access_vlan_full_workflow_preserves_or_applies_tag_and_reopens_without_new_consent() {
    for inherited in [false, true] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        *f.bridge_network.lock().unwrap() = serde_json::json!({"iface":"vmbr0","type":"bridge","active":1,"bridge_vlan_aware":1,"bridge_vids":"42 100-200"});
        *f.expected_vlan.lock().unwrap() = Some(42);
        if inherited {
            *f.template_network.lock().unwrap() = Some(serde_json::json!(
                "e1000=02:00:00:00:04:01,bridge=vmbr0,firewall=1,tag=42"
            ));
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        let op = prepare_clone_packages_vlan(&state, id, false, false, Some(42)).await;
        let op = state.prepare_workflow(id, &op.id).unwrap();
        let flow = workflow_value(&op);
        assert_eq!(flow["effects"]["vlanTag"], 42);
        state
            .approve_workflow(
                id,
                &op.id,
                flow["id"].as_str().unwrap(),
                flow["effectsHash"].as_str().unwrap(),
                true,
                true,
            )
            .unwrap();
        let saved = workflow_to_stop(&state, id, &op, flow["id"].as_str().unwrap()).await;
        assert_eq!(saved.phase, Phase::Provisioned);
        let value = serde_json::to_value(&saved).unwrap();
        assert!(value["cloudInit"]["network"]
            .as_str()
            .unwrap()
            .ends_with(",tag=42"));
        let mut changed = value.clone();
        changed["cloudInit"]["network"] = serde_json::json!(value["cloudInit"]["network"]
            .as_str()
            .unwrap()
            .replace(",tag=42", ",tag=43"));
        assert!(!serde_json::from_value::<Operation>(changed)
            .unwrap()
            .validate());
        let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
        drop(state);
        let reopened = DirectProxmox::with_journal(path);
        assert_eq!(
            serde_json::to_value(reopened.list_environments().unwrap()).unwrap(),
            before
        );
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn access_vlan_bridge_changes_refuse_clone_and_network_update_before_dispatch() {
    for after_clone in [false, true] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let aware = serde_json::json!({"iface":"vmbr0","type":"bridge","active":1,"bridge_vlan_aware":1,"bridge_vids":"42"});
        *f.bridge_network.lock().unwrap() = aware;
        *f.expected_vlan.lock().unwrap() = Some(42);
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = prepare_clone_packages_vlan(&state, id, false, false, Some(42)).await;
        let mut network_step = None;
        if after_clone {
            let op = state.prepare_workflow(id, &op.id).unwrap();
            let flow = workflow_value(&op);
            let flow_id = flow["id"].as_str().unwrap();
            state
                .approve_workflow(
                    id,
                    &op.id,
                    flow_id,
                    flow["effectsHash"].as_str().unwrap(),
                    true,
                    true,
                )
                .unwrap();
            for _ in 0..40 {
                let saved = state.advance_workflow(id, &op.id, flow_id).await.unwrap();
                if let Some(step) = saved
                    .cloud_init
                    .filter(|step| step.phase == cloud_init::CloudInitPhase::Review)
                {
                    network_step = Some(step.id);
                    break;
                }
            }
            assert!(network_step.is_some());
        }
        for bridge in [
            serde_json::json!({"iface":"vmbr0","type":"bridge","active":1,"bridge_vlan_aware":0,"bridge_vids":"42"}),
            serde_json::json!({"iface":"vmbr0","type":"bridge","active":1,"bridge_vlan_aware":1,"bridge_vids":"43"}),
        ] {
            *f.bridge_network.lock().unwrap() = bridge;
            if let Some(step) = &network_step {
                assert!(state
                    .confirm_cloud_init(id, &op.id, step, true, true)
                    .await
                    .is_err());
            } else {
                assert!(state
                    .confirm_review(id, &op.id, true, false, true)
                    .await
                    .is_err());
            }
            assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 0);
            assert_eq!(f.posts.load(Ordering::SeqCst), usize::from(after_clone));
        }
    }
}

#[tokio::test]
async fn access_vlan_schema_eight_keeps_legacy_hashes_and_does_not_invent_tag_consent() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (_, op, _) = retained_environment(&state, &f).await;
    let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
    let plan_hash = op.creation.as_ref().unwrap().plan_hash.clone();
    assert!(
        serde_json::to_value(&op).unwrap()["creation"]["inputs"]["request"]
            .get("vlanTag")
            .is_none()
    );
    assert!(workflow_value(&op)["effects"].get("vlanTag").is_none());
    drop(state);
    let file = path.join("journal.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    raw["schema"] = serde_json::json!(8);
    fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
    let reopened = DirectProxmox::with_journal(path);
    assert_eq!(
        serde_json::to_value(reopened.list_environments().unwrap()).unwrap(),
        before
    );
    let saved = reopened.journal.read(&op.endpoint, &op.id).unwrap();
    assert_eq!(saved.creation.as_ref().unwrap().plan_hash, plan_hash);
    assert_eq!(saved.creation.as_ref().unwrap().vlan_tag(), None);
}

#[tokio::test]
async fn efi_full_workflow_keeps_auxiliary_volume_in_deletion_scope_and_retires_after_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    efi_fixture(&f);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, instance, consent) = deletion_execution_review(&state, &f).await;
    assert_eq!(op.phase, Phase::Provisioned);
    assert_eq!(
        op.creation.as_ref().unwrap().efi_volume.as_deref(),
        Some("local-lvm:vm-401-disk-2")
    );
    let mut missing_binding = serde_json::to_value(&op).unwrap();
    missing_binding["creation"]
        .as_object_mut()
        .unwrap()
        .remove("efiVolume");
    assert!(!serde_json::from_value::<Operation>(missing_binding)
        .unwrap()
        .validate());
    assert_eq!(workflow_value(&op)["effects"]["firmware"]["efiType"], "4m");
    assert_eq!(
        serde_json::to_value(&op).unwrap()["disk"]["device"],
        "scsi0"
    );
    let rows = serde_json::to_value(state.list_environments().unwrap()).unwrap();
    let scope = &rows[0]["deletion"]["scope"];
    let efi = scope["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|volume| volume["volume"] == "local-lvm:vm-401-disk-2")
        .unwrap();
    assert_eq!(efi["ownerVerified"], true);
    assert_eq!(
        efi["references"],
        serde_json::json!(["live:efidisk0", "snapshot/before-work:efidisk0"])
    );
    assert_eq!(scope["volumes"].as_array().unwrap().len(), 6);
    state
        .confirm_retained_deletion(id, &instance, consent)
        .await
        .unwrap();
    state.read_retained_deletion(id, &instance).await.unwrap();
    let retired =
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap();
    assert_eq!(retired["deletionAttempt"]["phase"], "deleted");
    assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    drop(state);
    let reopened = DirectProxmox::with_journal(path);
    assert_eq!(
        serde_json::to_value(reopened.list_environments().unwrap()).unwrap()[0],
        retired
    );
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn efi_changed_template_or_foreign_clone_variables_refuse_followup_writes() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    efi_fixture(&f);
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = prepare_clone(&state, id).await;
    *f.template_firmware.lock().unwrap() = Some(
        serde_json::json!({"bios":"ovmf","efidisk0":"local-lvm:base-201-disk-2,efitype=4m,pre-enrolled-keys=0,ms-cert=2023k,size=4M"}),
    );
    assert!(state
        .confirm_review(id, &op.id, true, false, true)
        .await
        .is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    efi_fixture(&f);
    state
        .confirm_review(id, &op.id, true, false, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    for value in [
        serde_json::json!({"bios":"ovmf","efidisk0":"local-lvm:vm-401-disk-3,efitype=4m,pre-enrolled-keys=1,ms-cert=2023k,size=4M"}),
        serde_json::json!({"bios":"ovmf","efidisk0":"local-lvm:vm-999-disk-2,efitype=4m,pre-enrolled-keys=1,ms-cert=2023k,size=4M"}),
        serde_json::json!({"bios":"ovmf","efidisk0":"local-lvm:vm-401-disk-2,efitype=4m,pre-enrolled-keys=0,ms-cert=2023k,size=4M"}),
        serde_json::json!({"bios":"ovmf","efidisk0":"/dev/private-efi"}),
    ] {
        *f.clone_firmware.lock().unwrap() = Some(value);
        assert!(state.prepare_resources(id, &op.id).await.is_err());
        assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
        assert_eq!(f.resize_puts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn efi_schema_nine_preserves_legacy_firmware_absence_and_hashes() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (_, op, _) = retained_environment(&state, &f).await;
    let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
    assert!(serde_json::to_value(&op).unwrap()["creation"]["inputs"]
        .get("firmware")
        .is_none());
    assert!(workflow_value(&op)["effects"].get("firmware").is_none());
    drop(state);
    let file = path.join("journal.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    raw["schema"] = serde_json::json!(9);
    fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
    let reopened = DirectProxmox::with_journal(path);
    assert_eq!(
        serde_json::to_value(reopened.list_environments().unwrap()).unwrap(),
        before
    );
}
