use super::*;

#[tokio::test]
async fn snapshot_creation_is_reviewed_once_and_recovers_with_independent_observation() {
    for kind in [MachineKind::Qemu, MachineKind::Lxc] {
        let f = fixture(Reply::Accepted, kind.clone(), Action::Snapshot).await;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        let op = state
            .prepare_action_with_snapshot(
                id,
                target(kind),
                Action::Snapshot,
                Some(snapshot_request()),
            )
            .await
            .unwrap();
        assert_eq!(op.phase, Phase::Review);
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert!(state.confirm_action(id, &op.id, false).await.is_err());
        let submitted = state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(submitted.phase, Phase::Running);
        state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        drop(state);
        let restored = DirectProxmox::with_journal(path);
        let id = connect(&restored, &f).await;
        assert_eq!(
            restored.read_action(id, &op.id).await.unwrap().phase,
            Phase::Running
        );
        assert_eq!(
            restored.read_action(id, &op.id).await.unwrap().phase,
            Phase::Succeeded
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        let bytes = std::fs::read(directory.path().join("actions/journal.json")).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("fixture-secret"));
    }
}

#[tokio::test]
async fn snapshot_task_ok_needs_matching_complete_disk_metadata() {
    for reply in [
        Reply::MissingSnapshot,
        Reply::RamSnapshot,
        Reply::IncompleteSnapshot,
        Reply::WrongDescription,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Snapshot).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = state
            .prepare_action_with_snapshot(
                id,
                target(MachineKind::Qemu),
                Action::Snapshot,
                Some(snapshot_request()),
            )
            .await
            .unwrap();
        state.confirm_action(id, &op.id, true).await.unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Uncertain
        );
        state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn snapshot_preflight_and_changed_review_refuse_dispatch() {
    for reply in [Reply::ExistingSnapshot, Reply::UnsupportedSnapshot] {
        let f = fixture(reply, MachineKind::Qemu, Action::Snapshot).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        assert!(state
            .prepare_action_with_snapshot(
                id,
                target(MachineKind::Qemu),
                Action::Snapshot,
                Some(snapshot_request())
            )
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    }
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Snapshot).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    assert!(state
        .prepare_action(id, target(MachineKind::Qemu), Action::Snapshot)
        .await
        .is_err());
    let op = state
        .prepare_action_with_snapshot(
            id,
            target(MachineKind::Qemu),
            Action::Snapshot,
            Some(snapshot_request()),
        )
        .await
        .unwrap();
    f.running.store(true, Ordering::SeqCst);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    f.running.store(false, Ordering::SeqCst);
    f.changed.store(true, Ordering::SeqCst);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn lost_snapshot_reply_is_never_replayed_and_task_attachment_recovers() {
    let f = fixture(Reply::Lost, MachineKind::Qemu, Action::Snapshot).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action_with_snapshot(
            id,
            target(MachineKind::Qemu),
            Action::Snapshot,
            Some(snapshot_request()),
        )
        .await
        .unwrap();
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Uncertain
    );
    state.confirm_action(id, &op.id, true).await.unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    state
        .attach_task(id, op.id.clone(), f.upid.clone(), true)
        .await
        .unwrap();
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Succeeded
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn restore_inspection_is_read_only_scoped_and_hides_saved_configuration() {
    for kind in [MachineKind::Qemu, MachineKind::Lxc] {
        let f = fixture(Reply::ExistingSnapshot, kind.clone(), Action::Snapshot).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        let inspection = state
            .inspect_restore(id, target(kind.clone()), "before-work")
            .await
            .unwrap();
        let public = serde_json::to_value(inspection).unwrap();
        assert_eq!(public["snapshot"]["name"], "before-work");
        assert_eq!(public["target"]["vmid"], 201);
        assert_eq!(public["snapshotConfigHash"].as_str().unwrap().len(), 64);
        assert!(!public.to_string().contains("fixture-secret"));
        assert!(!public.to_string().contains("scsi0"));
        f.changed.store(true, Ordering::SeqCst);
        let changed = serde_json::to_value(
            state
                .inspect_restore(id, target(kind.clone()), "before-work")
                .await
                .unwrap(),
        )
        .unwrap();
        assert_ne!(public["snapshotConfigHash"], changed["snapshotConfigHash"]);
        f.running.store(true, Ordering::SeqCst);
        assert!(state
            .inspect_restore(id, target(kind), "before-work")
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert!(!directory.path().join("actions/journal.json").exists());
    }
}
