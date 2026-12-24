use super::*;

#[tokio::test]
async fn guest_agent_preflight_schema_seven_keeps_historical_proof_without_invented_preparation() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (_, op, _) = retained_environment(&state, &f).await;
    let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
    drop(state);
    let file = path.join("journal.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    raw["schema"] = serde_json::json!(7);
    for operation in raw["operations"].as_array_mut().unwrap() {
        if let Some(attestation) = operation["creation"]["attestation"].as_object_mut() {
            attestation.remove("guestAgentPrepared");
        }
    }
    for row in raw["environments"].as_array_mut().unwrap() {
        row["source"]["creation"]["attestation"]
            .as_object_mut()
            .unwrap()
            .remove("guestAgentPrepared");
    }
    fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
    let state = DirectProxmox::with_journal(path);
    assert_eq!(
        serde_json::to_value(state.list_environments().unwrap()).unwrap(),
        before
    );
    let saved = state.journal.read(&op.endpoint, &op.id).unwrap();
    assert_eq!(saved.phase, Phase::Provisioned);
    assert_eq!(
        saved
            .creation
            .as_ref()
            .unwrap()
            .attestation
            .guest_agent_prepared,
        None
    );
    let migrated: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(migrated["schema"], 10);
    assert!(
        migrated["environments"][0]["source"]["creation"]["attestation"]["guestAgentPrepared"]
            .is_null()
    );
}

#[tokio::test]
async fn serial_console_full_creation_and_deletion_review_keep_socket_out_of_volume_scope() {
    let f = fixture(
        Reply::VirtualSerialSocket,
        MachineKind::Qemu,
        Action::Create,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, instance) = retained_environment(&state, &f).await;
    assert_eq!(op.phase, Phase::Provisioned);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    f.env_stopped.store(true, Ordering::SeqCst);
    deletion_case(&f, DeletionCase::Normal);
    let row =
        serde_json::to_value(state.prepare_deletion_review(id, &instance).await.unwrap()).unwrap();
    assert!(row["deletion"]["scope"]["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| !v["volume"].as_str().unwrap().contains("socket")));
    assert_eq!(row["deletion"]["executionEnabled"], false);
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn serial_console_deletion_review_rejects_host_extra_malformed_and_snapshot_ports() {
    let f = fixture(
        Reply::VirtualSerialSocket,
        MachineKind::Qemu,
        Action::Create,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, _, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    for case in [
        DeletionCase::SerialHost,
        DeletionCase::SerialExtra,
        DeletionCase::SerialMalformed,
        DeletionCase::SnapshotSerialHost,
    ] {
        deletion_case(&f, DeletionCase::Normal);
        state.prepare_deletion_review(id, &instance).await.unwrap();
        deletion_case(&f, case);
        let error = state
            .prepare_deletion_review(id, &instance)
            .await
            .err()
            .expect("unsupported serial cleanup scope accepted");
        assert!(!error.contains("/dev/") && !error.contains("fixture-secret"));
        assert!(
            serde_json::to_value(state.list_environments().unwrap()).unwrap()[0]["deletion"]
                .is_null()
        );
    }
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn recreation_lineage_binds_plan_source_and_survives_review_restart_without_old_consent() {
    for incomplete in [false, true] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, parent, instance) = retired_lineage_source(&state, &f, incomplete).await;
        let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
        state.clear_history(id, true).unwrap();
        assert!(state.journal.read(&parent.endpoint, &parent.id).is_err());
        let (definition, source) = state.retained_recreation_source(id, &instance).unwrap();
        let request = parent.creation.as_ref().unwrap().mapping();
        let ordinary = serde_json::to_value(
            state
                .creation_plan(id, request.clone(), definition.clone())
                .await
                .unwrap(),
        )
        .unwrap();
        let plan = serde_json::to_value(
            state
                .recreation_plan(id, &instance, request.clone())
                .await
                .unwrap(),
        )
        .unwrap();
        assert_ne!(ordinary["planHash"], plan["planHash"]);
        assert_eq!(
            plan["inputs"]["recreationSource"],
            serde_json::to_value(&source).unwrap()
        );
        assert!(ordinary["inputs"]["recreationSource"].is_null());
        assert!(state
            .recreation_review(
                id,
                &instance,
                request.clone(),
                ordinary["planHash"].as_str().unwrap(),
                lineage_attestation()
            )
            .await
            .is_err());
        assert!(state
            .creation_review(
                id,
                request.clone(),
                definition,
                plan["planHash"].as_str().unwrap(),
                lineage_attestation()
            )
            .await
            .is_err());
        let new = state
            .recreation_review(
                id,
                &instance,
                request,
                plan["planHash"].as_str().unwrap(),
                lineage_attestation(),
            )
            .await
            .unwrap();
        assert_eq!(
            new.creation.as_ref().unwrap().recreation_source(),
            Some(&source)
        );
        assert_ne!(new.creation.as_ref().unwrap().instance_id, instance);
        assert_ne!(new.id, parent.id);
        assert!(
            !new.creation_confirmed
                && new.workflow.is_none()
                && new.provisioned.is_none()
                && new.upid.is_none()
        );
        new.creation
            .as_ref()
            .unwrap()
            .revalidate_clone(&state, id)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(state.list_environments().unwrap()).unwrap(),
            before
        );
        drop(state);
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        let saved = state.journal.read(&parent.endpoint, &new.id).unwrap();
        assert_eq!(saved.phase, Phase::Cancelled);
        assert_eq!(
            saved.creation.as_ref().unwrap().recreation_source(),
            Some(&source)
        );
        assert!(!saved.creation_confirmed);
        assert!(state
            .confirm_review(id, &new.id, true, false, true)
            .await
            .is_ok());
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
        assert_eq!(
            serde_json::to_value(state.list_environments().unwrap()).unwrap(),
            before
        );
        assert!(!fs::read_to_string(path.join("journal.json"))
            .unwrap()
            .contains("fixture-secret"));
    }
}
