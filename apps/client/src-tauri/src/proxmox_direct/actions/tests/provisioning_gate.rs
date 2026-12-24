use super::*;

#[tokio::test]
async fn provisioned_refuses_missing_ambiguous_foreign_or_changed_network_evidence() {
    for reply in [
        Reply::GuestWrongMac,
        Reply::GuestDuplicateMac,
        Reply::GuestAmbiguousIpv4,
        Reply::GuestNetworkForbidden,
        Reply::ChangedDuringNetwork,
        Reply::Accepted,
    ] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = packages_verified(&state, &f).await;
        state.prepare_post_snapshot(id, &op.id).await.unwrap();
        *f.network_reply.lock().unwrap() = Some(reply);
        if matches!(reply, Reply::Accepted) {
            f.changed.store(true, Ordering::SeqCst);
        }
        let error = state.finish_provisioning(id, &op.id).await.unwrap_err();
        assert!(!error.contains("fixture-secret"));
        let saved = state.journal.read(&op.endpoint, &op.id).unwrap();
        assert_eq!(saved.phase, Phase::CloudInitConfigured);
        assert!(saved.provisioned.is_none());
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn provisioned_failed_requested_snapshot_cannot_be_bypassed() {
    let f = fixture(Reply::FailedPostSnapshot, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = packages_verified(&state, &f).await;
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .confirm_post_snapshot(id, &op.id, &stage, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let failed = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(post_snapshot_value(&failed)["phase"], "failed");
    let reads = f.network_reads.load(Ordering::SeqCst);
    assert!(state.finish_provisioning(id, &op.id).await.is_err());
    assert_eq!(f.network_reads.load(Ordering::SeqCst), reads);
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn post_snapshot_unrequested_definition_records_no_snapshot_or_task() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = packages_verified(&state, &f).await;
    let saved = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    assert_eq!(post_snapshot_value(&saved)["phase"], "not_requested");
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn post_snapshot_confirms_once_checks_parent_only_change_and_recovers_new_digest_after_restart(
) {
    let f = fixture(
        Reply::RequestedPostSnapshot,
        MachineKind::Qemu,
        Action::Create,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = packages_verified(&state, &f).await;
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(state
        .confirm_post_snapshot(id, &op.id, &stage, false)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_post_snapshot(id, &op.id, &stage, true),
        state.confirm_post_snapshot(id, &op.id, &stage, true)
    );
    assert!(a.is_ok() || b.is_ok());
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(post_snapshot_value(&saved)["phase"], "verified");
    assert_eq!(post_snapshot_value(&saved)["afterDigest"], "f".repeat(40));
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    let network = state.read_guest_network(id, &op.id).await.unwrap();
    assert_eq!(
        first_start_value(&network)["guestNetwork"]["ipv4"],
        "192.0.2.41"
    );
    assert!(state.prepare_post_snapshot(id, &op.id).await.is_err());
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn post_snapshot_lost_or_wrong_task_needs_target_time_consent_without_replay() {
    for reply in [Reply::LostPostSnapshot, Reply::WrongPostSnapshotTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = packages_verified(&state, &f).await;
        let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
        let stage = post_snapshot_value(&review)["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            post_snapshot_value(
                &state
                    .confirm_post_snapshot(id, &op.id, &stage, true)
                    .await
                    .unwrap()
            )["phase"],
            "uncertain"
        );
        assert!(state
            .attach_post_snapshot_task(
                id,
                &op.id,
                &stage,
                f.post_snapshot_upid.replace(":401:", ":201:"),
                true
            )
            .await
            .is_err());
        assert!(state
            .attach_post_snapshot_task(id, &op.id, &stage, f.post_snapshot_upid.clone(), false)
            .await
            .is_err());
        state
            .confirm_post_snapshot(id, &op.id, &stage, true)
            .await
            .unwrap();
        let mut fields = f
            .post_snapshot_upid
            .split(':')
            .map(str::to_string)
            .collect::<Vec<_>>();
        fields[4] = format!("{:08X}", now().saturating_sub(3600));
        assert!(state
            .attach_post_snapshot_task(id, &op.id, &stage, fields.join(":"), true)
            .await
            .is_err());
        state
            .attach_post_snapshot_task(id, &op.id, &stage, f.post_snapshot_upid.clone(), true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            post_snapshot_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
            "verified"
        );
        assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn post_snapshot_task_ok_rejects_missing_ram_incomplete_or_changed_configuration() {
    for reply in [
        Reply::MissingPostSnapshot,
        Reply::RamPostSnapshot,
        Reply::IncompletePostSnapshot,
        Reply::ChangedPostSnapshotConfig,
        Reply::FailedPostSnapshot,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = packages_verified(&state, &f).await;
        let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
        let stage = post_snapshot_value(&review)["id"]
            .as_str()
            .unwrap()
            .to_string();
        state
            .confirm_post_snapshot(id, &op.id, &stage, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            post_snapshot_value(&saved)["phase"],
            if matches!(reply, Reply::FailedPostSnapshot) {
                "failed"
            } else {
                "uncertain"
            }
        );
        assert!(post_snapshot_value(&saved)["afterDigest"].is_null());
        assert!(!saved.note.contains("fixture-secret"));
        assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn post_snapshot_reviews_cancel_and_interrupted_dispatch_never_replays() {
    let f = fixture(
        Reply::RequestedPostSnapshot,
        MachineKind::Qemu,
        Action::Create,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = packages_verified(&state, &f).await;
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state.cancel_post_snapshot(id, &op.id, &stage).unwrap();
    state
        .confirm_post_snapshot(id, &op.id, &stage, true)
        .await
        .unwrap();
    state.prepare_post_snapshot(id, &op.id).await.unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        post_snapshot_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.post_snapshot.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting");
            value["confirmed"] = serde_json::json!(true);
            saved.post_snapshot = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        post_snapshot_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain"
    );
    state
        .confirm_post_snapshot(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn post_snapshot_requires_finished_packages_and_refuses_changed_or_expired_review() {
    let f = fixture(
        Reply::RequestedPostSnapshot,
        MachineKind::Qemu,
        Action::Create,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, packages) = package_review(&state, &f).await;
    assert!(state.prepare_post_snapshot(id, &op.id).await.is_err());
    state
        .confirm_packages(id, &op.id, &packages, true, false)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    assert!(state.prepare_post_snapshot(id, &op.id).await.is_err());
    state
        .confirm_packages(id, &op.id, &packages, true, true)
        .await
        .unwrap();
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
    let stage = post_snapshot_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_post_snapshot(id, &op.id, &stage, true)
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.post_snapshot.as_ref().unwrap()).unwrap();
            value["expiresAt"] = serde_json::json!(now() - 1);
            saved.post_snapshot = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        post_snapshot_value(
            &state
                .confirm_post_snapshot(id, &op.id, &stage, true)
                .await
                .unwrap()
        )["phase"],
        "cancelled"
    );
    assert_eq!(f.post_snapshot_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn primary_network_models_survive_full_workflow_and_retained_restart_without_conversion() {
    for model in ["e1000", "e1000e"] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let network = format!("{model}=02:00:00:00:04:01,bridge=vmbr0,firewall=1");
        *f.template_network.lock().unwrap() = Some(serde_json::json!(network));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, flow, hash) = workflow_review(&state, &f).await;
        state
            .approve_workflow(id, &op.id, &flow, &hash, true, true)
            .unwrap();
        let saved = workflow_to_stop(&state, id, &op, &flow).await;
        assert_eq!(saved.phase, Phase::Provisioned);
        assert_eq!(
            serde_json::to_value(&saved).unwrap()["cloudInit"]["network"],
            network
        );
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
        let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
        assert_eq!(before.as_array().unwrap().len(), 1);
        let mut changed = serde_json::to_value(&saved).unwrap();
        changed["cloudInit"]["network"] = serde_json::json!(network.replace(model, "virtio"));
        let changed: Operation = serde_json::from_value(changed).unwrap();
        assert!(!changed.validate());
        drop(state);
        let reopened = DirectProxmox::with_journal(path);
        assert_eq!(
            serde_json::to_value(reopened.list_environments().unwrap()).unwrap(),
            before
        );
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    }
}
