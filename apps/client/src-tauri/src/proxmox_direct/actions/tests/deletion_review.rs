use super::*;

#[tokio::test]
async fn deletion_review_refuses_unsafe_or_unstable_scopes_and_invalidates_old_review() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, _, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    for case in [
        DeletionCase::Protected,
        DeletionCase::MissingOwner,
        DeletionCase::ForeignOwner,
        DeletionCase::DuplicateInventory,
        DeletionCase::OversizedInventory,
        DeletionCase::Ha,
        DeletionCase::Replication,
        DeletionCase::MissingAudit,
        DeletionCase::RevokedAudit,
        DeletionCase::ManagementChanged,
        DeletionCase::ConfigChanged,
        DeletionCase::SnapshotOnlyDisk,
        DeletionCase::SnapshotForeign,
        DeletionCase::SnapshotIncomplete,
        DeletionCase::HostPath,
        DeletionCase::UnknownSpecial,
        DeletionCase::OversizedScope,
    ] {
        deletion_case(&f, DeletionCase::Normal);
        state.prepare_deletion_review(id, &instance).await.unwrap();
        deletion_case(&f, case);
        let error = state
            .prepare_deletion_review(id, &instance)
            .await
            .err()
            .expect("unsafe review succeeded");
        assert!(!error.contains("fixture-secret") && !error.contains("/dev/private-path"));
        let rows = serde_json::to_value(state.list_environments().unwrap()).unwrap();
        assert!(rows[0]["deletion"].is_null());
    }
    deletion_case(&f, DeletionCase::Normal);
    f.env_stopped.store(false, Ordering::SeqCst);
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    f.env_stopped.store(true, Ordering::SeqCst);
    f.env_foreign.store(true, Ordering::SeqCst);
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    f.env_foreign.store(false, Ordering::SeqCst);
    f.pending_resources.store(true, Ordering::SeqCst);
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    f.pending_resources.store(false, Ordering::SeqCst);
    f.env_forbidden.store(true, Ordering::SeqCst);
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn deletion_review_rejects_conflicting_local_actions_and_cross_server_or_instance_selectors()
{
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    deletion_case(&f, DeletionCase::Normal);
    let mut pending = op.clone();
    pending.id = uuid::Uuid::new_v4().to_string();
    pending.action = Action::Start;
    pending.phase = Phase::Review;
    pending.upid = None;
    pending.creation = None;
    pending.creation_confirmed = false;
    pending.resources = None;
    pending.disk = None;
    pending.cloud_init = None;
    pending.first_start = None;
    pending.packages = None;
    pending.post_snapshot = None;
    pending.provisioned = None;
    pending.workflow = None;
    pending.created_at = now();
    pending.expires_at = now() + 120;
    state.save_review(pending).unwrap();
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    assert_eq!(f.deletion_fixture.lock().unwrap().config_reads, 0);
    let other = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let other_id = connect(&state, &other).await;
    assert!(state
        .prepare_deletion_review(other_id, &instance)
        .await
        .is_err());
    assert!(state
        .prepare_deletion_review(other_id, &uuid::Uuid::new_v4().simple().to_string())
        .await
        .is_err());
    assert_eq!(other.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn deletion_review_persisted_execution_flag_and_scope_cannot_be_widened() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, _, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    deletion_case(&f, DeletionCase::Normal);
    state.prepare_deletion_review(id, &instance).await.unwrap();
    let original = fs::read(path.join("journal.json")).unwrap();
    for field in ["executionEnabled", "purgeJobs", "destroyUnreferencedDisks"] {
        let result = state.journal.access(|saved| {
            let record = &mut saved.environments[0];
            let mut review = serde_json::to_value(record.deletion.as_ref().unwrap()).unwrap();
            if field == "executionEnabled" {
                review[field] = serde_json::json!(true);
            } else {
                review["scope"]["effects"][field] = serde_json::json!(true);
            }
            record.deletion = Some(serde_json::from_value(review).unwrap());
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(path.join("journal.json")).unwrap(), original);
    }
}

#[tokio::test]
async fn environment_registry_survives_history_clear_restart_and_later_address_failure() {
    for reply in [Reply::Accepted, Reply::RequestedPostSnapshot] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, instance) = retained_environment(&state, &f).await;
        // A later mutable address read must not conflict with immutable capture.
        state.read_guest_network(id, &op.id).await.unwrap();
        f.network_bad.store(true, Ordering::SeqCst);
        state.read_guest_network(id, &op.id).await.unwrap();
        f.network_bad.store(false, Ordering::SeqCst);
        let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
        assert_eq!(before[0]["instanceId"], instance);
        assert_eq!(before[0]["provisioned"]["network"]["ipv4"], "192.0.2.41");
        assert!(before[0]["canonicalYaml"]
            .as_str()
            .unwrap()
            .contains("kernel-lab"));
        assert!(before[0].get("source").is_none());
        assert!(state.clear_history(id, false).is_err());
        state.clear_history(id, true).unwrap();
        assert!(state.journal.read(&op.endpoint, &op.id).is_err());
        assert_eq!(
            serde_json::to_value(state.list_environments().unwrap()).unwrap(),
            before
        );
        let target =
            serde_json::to_value(state.prepare_environment_ssh(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(target["target"]["host"], "192.0.2.41");
        assert_eq!(target["target"]["username"], "debian");
        assert!(target["target"].get("fingerprint").is_none());
        drop(state);
        let offline = DirectProxmox::with_journal(path);
        assert_eq!(
            serde_json::to_value(offline.list_environments().unwrap()).unwrap(),
            before
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}
