use super::*;

#[tokio::test]
async fn lost_cpu_memory_reply_is_reconciled_after_restart_without_put_replay() {
    let f = fixture(Reply::LostResources, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = cloned(&state, &f).await;
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let step = review.resources.as_ref().unwrap();
    let result = state
        .confirm_resources(id, &op.id, &step.id, true)
        .await
        .unwrap();
    assert_eq!(
        result.resources.unwrap().phase,
        resources::ResourcePhase::Uncertain
    );
    state
        .confirm_resources(id, &op.id, &step.id, true)
        .await
        .unwrap();
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
    drop(state);
    let restarted = DirectProxmox::with_journal(path);
    let id = connect(&restarted, &f).await;
    assert_eq!(
        restarted.read_action(id, &op.id).await.unwrap().phase,
        Phase::ResourcesConfigured
    );
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn cpu_memory_does_not_claim_success_for_unapplied_settings_or_resend() {
    let f = fixture(Reply::UnchangedResources, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = cloned(&state, &f).await;
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let step = review.resources.as_ref().unwrap();
    let result = state
        .confirm_resources(id, &op.id, &step.id, true)
        .await
        .unwrap();
    assert_eq!(result.phase, Phase::Cloned);
    assert_eq!(
        result.resources.unwrap().phase,
        resources::ResourcePhase::Uncertain
    );
    state
        .confirm_resources(id, &op.id, &step.id, true)
        .await
        .unwrap();
    assert!(state.prepare_resources(id, &op.id).await.is_err());
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn cpu_memory_refuses_pending_changes_and_changed_review_digest() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = cloned(&state, &f).await;
    f.pending_resources.store(true, Ordering::SeqCst);
    assert!(state.prepare_resources(id, &op.id).await.is_err());
    f.pending_resources.store(false, Ordering::SeqCst);
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_resources(id, &op.id, &review.resources.unwrap().id, true)
        .await
        .is_err());
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cpu_memory_reviews_expire_and_interrupted_markers_never_replay() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = cloned(&state, &f).await;
    state.prepare_resources(id, &op.id).await.unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let expired = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(
        expired.resources.unwrap().phase,
        resources::ResourcePhase::Cancelled
    );
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let step_id = review.resources.unwrap().id;
    // Simulate process death after committing the dispatch marker, before the PUT.
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut step = serde_json::to_value(saved.resources.as_ref().unwrap()).unwrap();
            step["phase"] = serde_json::json!("submitting");
            step["confirmed"] = serde_json::json!(true);
            saved.resources = Some(serde_json::from_value(step).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    let unknown = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(
        unknown.resources.unwrap().phase,
        resources::ResourcePhase::Uncertain
    );
    state
        .confirm_resources(id, &op.id, &step_id, true)
        .await
        .unwrap();
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn primary_disk_resize_is_single_submission_and_recovers_known_task_after_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = resource_configured(&state, &f).await;
    let review = state.prepare_disk(id, &op.id).await.unwrap();
    let value = serde_json::to_value(review).unwrap();
    let step = value["disk"]["id"].as_str().unwrap();
    assert_eq!(value["disk"]["sourceBytes"], 4 * 1024_u64.pow(3));
    assert_eq!(value["disk"]["targetBytes"], 40 * 1024_u64.pow(3));
    assert!(state.confirm_disk(id, &op.id, step, false).await.is_err());
    let (a, b) = tokio::join!(
        state.confirm_disk(id, &op.id, step, true),
        state.confirm_disk(id, &op.id, step, true)
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    let first = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(
        serde_json::to_value(first).unwrap()["disk"]["phase"],
        "running"
    );
    let result = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(result.phase, Phase::DiskConfigured);
    assert!(result.note.contains("filesystem"));
    assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn primary_disk_lost_reply_needs_matching_target_task_and_never_resizes_twice() {
    for reply in [Reply::LostDiskResponse, Reply::WrongDiskTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = resource_configured(&state, &f).await;
        let review = serde_json::to_value(state.prepare_disk(id, &op.id).await.unwrap()).unwrap();
        let step = review["disk"]["id"].as_str().unwrap().to_string();
        let submitted = state.confirm_disk(id, &op.id, &step, true).await.unwrap();
        assert_eq!(
            serde_json::to_value(submitted).unwrap()["disk"]["phase"],
            "uncertain"
        );
        state.confirm_disk(id, &op.id, &step, true).await.unwrap();
        assert_ne!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::DiskConfigured
        );
        assert!(state
            .attach_disk_task(id, op.id.clone(), step.clone(), f.upid.clone(), true)
            .await
            .is_err());
        assert!(state
            .attach_disk_task(
                id,
                op.id.clone(),
                step.clone(),
                f.resize_upid.clone(),
                false
            )
            .await
            .is_err());
        state
            .attach_disk_task(id, op.id.clone(), step, f.resize_upid.clone(), true)
            .await
            .unwrap();
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::DiskConfigured
        );
        assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn primary_disk_refuses_foreign_volume_shrink_and_changed_size() {
    for reply in [
        Reply::ForeignDiskVolume,
        Reply::OversizedDisk,
        Reply::Accepted,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = resource_configured(&state, &f).await;
        let result = state.prepare_disk(id, &op.id).await;
        if matches!(reply, Reply::Accepted) {
            let value = serde_json::to_value(result.unwrap()).unwrap();
            f.disk_size.store(8, Ordering::SeqCst);
            assert!(state
                .confirm_disk(id, &op.id, value["disk"]["id"].as_str().unwrap(), true)
                .await
                .is_err());
        } else {
            assert!(result.is_err());
        }
        assert_eq!(f.resize_puts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn primary_disk_already_sized_is_noop_and_task_ok_without_size_match_is_uncertain() {
    for reply in [Reply::AlreadySizedDisk, Reply::UnchangedDisk] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = resource_configured(&state, &f).await;
        let value = serde_json::to_value(state.prepare_disk(id, &op.id).await.unwrap()).unwrap();
        let step = value["disk"]["id"].as_str().unwrap();
        let result = state.confirm_disk(id, &op.id, step, true).await.unwrap();
        if matches!(reply, Reply::AlreadySizedDisk) {
            assert_eq!(result.phase, Phase::DiskConfigured);
            assert_eq!(f.resize_puts.load(Ordering::SeqCst), 0);
        } else {
            state.read_action(id, &op.id).await.unwrap();
            let result =
                serde_json::to_value(state.read_action(id, &op.id).await.unwrap()).unwrap();
            assert_eq!(result["disk"]["phase"], "uncertain");
            assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
        }
    }
}

#[tokio::test]
async fn cloud_init_requires_both_consents_and_is_single_submission() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = disk_configured(&state, &f).await;
    let review = state.prepare_cloud_init(id, &op.id).await.unwrap();
    let step = review.cloud_init.unwrap();
    for (confirmed, default_user) in [(false, false), (true, false), (false, true)] {
        assert!(state
            .confirm_cloud_init(id, &op.id, &step.id, confirmed, default_user)
            .await
            .is_err());
    }
    let (a, b) = tokio::join!(
        state.confirm_cloud_init(id, &op.id, &step.id, true, true),
        state.confirm_cloud_init(id, &op.id, &step.id, true, true)
    );
    assert!(a.is_ok() && b.is_ok());
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert_eq!(
        saved.cloud_init.unwrap().phase,
        cloud_init::CloudInitPhase::Applied
    );
    assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
    assert!(state.prepare_cloud_init(id, &op.id).await.is_err());
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::CloudInitConfigured
    );
}
