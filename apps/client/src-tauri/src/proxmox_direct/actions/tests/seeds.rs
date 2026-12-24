use super::*;

#[tokio::test]
async fn cloud_init_lost_reply_and_mismatch_reconcile_without_replay() {
    for reply in [Reply::LostCloudInit, Reply::UnchangedCloudInit] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op) = disk_configured(&state, &f).await;
        let review = state.prepare_cloud_init(id, &op.id).await.unwrap();
        let step = review.cloud_init.unwrap();
        let result = state
            .confirm_cloud_init(id, &op.id, &step.id, true, true)
            .await
            .unwrap();
        assert_eq!(
            result.cloud_init.unwrap().phase,
            cloud_init::CloudInitPhase::Uncertain
        );
        drop(state);
        let state = DirectProxmox::with_journal(path);
        let id = connect(&state, &f).await;
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            saved.phase,
            if matches!(reply, Reply::LostCloudInit) {
                Phase::CloudInitConfigured
            } else {
                Phase::DiskConfigured
            }
        );
        state
            .confirm_cloud_init(id, &op.id, &step.id, true, true)
            .await
            .unwrap();
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn cloud_init_rejects_foreign_drive_extra_interface_and_changed_review() {
    for reply in [
        Reply::ForeignCloudInit,
        Reply::ExtraNetwork,
        Reply::Accepted,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = disk_configured(&state, &f).await;
        let review = state.prepare_cloud_init(id, &op.id).await;
        if matches!(reply, Reply::Accepted) {
            let step = review.unwrap().cloud_init.unwrap();
            f.changed.store(true, Ordering::SeqCst);
            assert!(state
                .confirm_cloud_init(id, &op.id, &step.id, true, true)
                .await
                .is_err());
        } else {
            assert!(review.is_err());
        }
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn cloud_init_reviews_cancel_on_restart_and_interrupted_dispatch_never_replays() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = disk_configured(&state, &f).await;
    state.prepare_cloud_init(id, &op.id).await.unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        state
            .read_action(id, &op.id)
            .await
            .unwrap()
            .cloud_init
            .unwrap()
            .phase,
        cloud_init::CloudInitPhase::Cancelled
    );
    let review = state.prepare_cloud_init(id, &op.id).await.unwrap();
    let step = review.cloud_init.unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.cloud_init.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting");
            value["confirmed"] = serde_json::json!(true);
            value["defaultUserConfirmed"] = serde_json::json!(true);
            saved.cloud_init = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        state
            .read_action(id, &op.id)
            .await
            .unwrap()
            .cloud_init
            .unwrap()
            .phase,
        cloud_init::CloudInitPhase::Uncertain
    );
    state
        .confirm_cloud_init(id, &op.id, &step.id, true, true)
        .await
        .unwrap();
    assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn generated_seed_inspection_retains_only_fingerprints_and_survives_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = cloud_configured(&state, &f).await;
    let saved = state.inspect_cloud_init_seed(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    let value = serde_json::to_value(saved.cloud_init.unwrap().seed.unwrap()).unwrap();
    assert_eq!(value["configDigest"], "d".repeat(40));
    for key in ["userDataHash", "networkDataHash"] {
        assert_eq!(value[key].as_str().unwrap().len(), 64);
    }
    assert_eq!(
        value["networkDataHash"],
        "1a1249d1d2bae977ce8f90aa5e3063b571ae54a229932499e0a250864f006479"
    );
    assert!(value.get("userData").is_none());
    assert!(value.get("networkData").is_none());
    assert_eq!(f.seed_reads.load(Ordering::SeqCst), 2);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    let journal = std::fs::read_to_string(path.join("journal.json")).unwrap();
    assert!(!journal.contains("#cloud-config"));
    assert!(!journal.contains("preview comment"));
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        serde_json::to_value(
            state
                .read_action(id, &op.id)
                .await
                .unwrap()
                .cloud_init
                .unwrap()
                .seed
                .unwrap()
        )
        .unwrap(),
        value
    );
    assert_eq!(f.seed_reads.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn generated_seed_failure_clears_previous_result_without_leaking_content_or_writing_provider()
{
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = cloud_configured(&state, &f).await;
    assert!(state
        .inspect_cloud_init_seed(id, &op.id)
        .await
        .unwrap()
        .cloud_init
        .unwrap()
        .seed
        .is_some());
    f.bad_seed.store(true, Ordering::SeqCst);
    let saved = state.inspect_cloud_init_seed(id, &op.id).await.unwrap();
    assert!(saved.cloud_init.unwrap().seed.is_none());
    assert!(!saved.note.contains("fixture-secret"));
    assert!(!std::fs::read_to_string(path.join("journal.json"))
        .unwrap()
        .contains("fixture-secret"));
    assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn generated_seed_refuses_wrong_mac_changed_config_and_permission_failure() {
    for reply in [
        Reply::WrongSeedNetwork,
        Reply::ChangedDuringSeed,
        Reply::SeedForbidden,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = cloud_configured(&state, &f).await;
        let saved = state.inspect_cloud_init_seed(id, &op.id).await.unwrap();
        assert_eq!(saved.phase, Phase::CloudInitConfigured);
        assert!(saved.cloud_init.unwrap().seed.is_none());
        assert!(!saved.note.contains("fixture-secret"));
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn generated_seed_requires_configured_creation_and_current_connection() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = disk_configured(&state, &f).await;
    assert!(state.inspect_cloud_init_seed(id, &op.id).await.is_err());
    assert!(state.inspect_cloud_init_seed(id + 1, &op.id).await.is_err());
    assert_eq!(f.seed_reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn seed_regeneration_requires_consent_and_dispatches_once_with_verified_acknowledgement() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = regeneration_review(&state, &f).await;
    assert!(state
        .confirm_seed_regeneration(id, &op.id, &stage, false)
        .await
        .is_err());
    assert!(state.inspect_cloud_init_seed(id, &op.id).await.is_err());
    let (a, b) = tokio::join!(
        state.confirm_seed_regeneration(id, &op.id, &stage, true),
        state.confirm_seed_regeneration(id, &op.id, &stage, true)
    );
    assert!(a.is_ok() && b.is_ok());
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert_eq!(regeneration_value(&saved)["phase"], "verified");
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
    assert!(state.prepare_seed_regeneration(id, &op.id).await.is_err());
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "verified"
    );
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn seed_regeneration_lost_or_unrecognized_reply_cannot_reconcile_from_previews_or_replay() {
    for reply in [Reply::LostRegeneration, Reply::UnexpectedRegeneration] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, stage) = regeneration_review(&state, &f).await;
        let saved = state
            .confirm_seed_regeneration(id, &op.id, &stage, true)
            .await
            .unwrap();
        assert_eq!(regeneration_value(&saved)["phase"], "uncertain");
        let reads = f.seed_reads.load(Ordering::SeqCst);
        assert_eq!(
            regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
            "uncertain"
        );
        assert!(state.inspect_cloud_init_seed(id, &op.id).await.is_err());
        drop(state);
        let state = DirectProxmox::with_journal(path);
        let id = connect(&state, &f).await;
        state
            .confirm_seed_regeneration(id, &op.id, &stage, true)
            .await
            .unwrap();
        assert_eq!(
            regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
            "uncertain"
        );
        assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.seed_reads.load(Ordering::SeqCst), reads);
    }
}

#[tokio::test]
async fn seed_regeneration_acknowledgement_survives_restart_and_allows_only_get_postcheck() {
    let f = fixture(Reply::BadRegeneratedSeed, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = regeneration_review(&state, &f).await;
    let saved = state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(regeneration_value(&saved)["phase"], "acknowledged");
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "acknowledged"
    );
    f.bad_seed.store(false, Ordering::SeqCst);
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "verified"
    );
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn seed_regeneration_cancel_changed_review_and_restart_markers_refuse_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = regeneration_review(&state, &f).await;
    state.cancel_seed_regeneration(id, &op.id, &stage).unwrap();
    assert_eq!(
        regeneration_value(
            &state
                .confirm_seed_regeneration(id, &op.id, &stage, true)
                .await
                .unwrap()
        )["phase"],
        "cancelled"
    );
    let review = state.prepare_seed_regeneration(id, &op.id).await.unwrap();
    let stage = regeneration_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_seed_regeneration(id, &op.id).await.unwrap();
    let stage = regeneration_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.cloud_init.as_ref().unwrap()).unwrap();
            value["regeneration"]["phase"] = serde_json::json!("submitting");
            value["regeneration"]["confirmed"] = serde_json::json!(true);
            saved.cloud_init = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        regeneration_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain"
    );
    state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn seed_regeneration_refuses_changed_preview_hash_and_expired_review_without_put() {
    let f = fixture(Reply::ChangedSeedPreview, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, stage) = regeneration_review(&state, &f).await;
    f.bad_seed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .is_err());
    f.bad_seed.store(false, Ordering::SeqCst);
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.cloud_init.as_ref().unwrap()).unwrap();
            value["regeneration"]["expiresAt"] = serde_json::json!(now() - 1);
            saved.cloud_init = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    let saved = state
        .confirm_seed_regeneration(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(regeneration_value(&saved)["phase"], "cancelled");
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn first_start_requires_consent_posts_once_and_recovers_known_task_after_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = first_start_review(&state, &f).await;
    assert!(state
        .confirm_first_start(id, &op.id, &stage, false)
        .await
        .is_err());
    assert!(state.inspect_cloud_init_seed(id, &op.id).await.is_err());
    let (a, b) = tokio::join!(
        state.confirm_first_start(id, &op.id, &stage, true),
        state.confirm_first_start(id, &op.id, &stage, true)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert_eq!(first_start_value(&saved)["phase"], "started");
    assert!(saved.note.contains("readiness remain unverified"));
    assert!(state.prepare_first_start(id, &op.id).await.is_err());
    state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}
