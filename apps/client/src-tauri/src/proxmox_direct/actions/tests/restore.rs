use super::*;

#[tokio::test]
async fn restore_inspection_refuses_missing_invalid_and_wrong_connection() {
    let f = fixture(Reply::MissingSnapshot, MachineKind::Qemu, Action::Snapshot).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    for name in ["before-work", "current", "../work", ""] {
        assert!(state
            .inspect_restore(id, target(MachineKind::Qemu), name)
            .await
            .is_err());
    }
    assert!(state
        .inspect_restore(id + 1, target(MachineKind::Qemu), "before-work")
        .await
        .is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn restore_inspection_rejects_saved_ram_incomplete_and_changed_metadata() {
    for reply in [
        Reply::RestoreConfigRam,
        Reply::RestoreConfigIncomplete,
        Reply::RestoreConfigMismatch,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Snapshot).await;
        let state = DirectProxmox::default();
        let id = connect(&state, &f).await;
        assert!(state
            .inspect_restore(id, target(MachineKind::Qemu), "before-work")
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn restore_requires_separate_loss_consent_sends_once_and_recovers() {
    for kind in [MachineKind::Qemu, MachineKind::Lxc] {
        let f = fixture(Reply::Accepted, kind.clone(), Action::Restore).await;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        let op = state
            .prepare_restore(id, target(kind.clone()), "before-work")
            .await
            .unwrap();
        assert_eq!(op.phase, Phase::Review);
        assert!(!op.data_loss_accepted);
        assert!(state.confirm_action(id, &op.id, true).await.is_err());
        assert!(state
            .confirm_action_with_consent(id, &op.id, false, true)
            .await
            .is_err());
        assert!(state
            .confirm_action_with_consent(id, &op.id, true, false)
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        let submitted = state
            .confirm_action_with_consent(id, &op.id, true, true)
            .await
            .unwrap();
        assert!(submitted.data_loss_accepted);
        assert_eq!(submitted.phase, Phase::Running);
        state
            .confirm_action_with_consent(id, &op.id, true, true)
            .await
            .unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        drop(state);
        let state = DirectProxmox::with_journal(path);
        let id = connect(&state, &f).await;
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Running
        );
        let result = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(result.phase, Phase::Succeeded);
        assert!(result.note.contains("not been independently verified"));
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert!(!String::from_utf8_lossy(
            &std::fs::read(directory.path().join("actions/journal.json")).unwrap()
        )
        .contains("fixture-secret"));
    }
}

#[tokio::test]
async fn restore_changed_machine_or_saved_snapshot_cannot_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Restore).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_restore(id, target(MachineKind::Qemu), "before-work")
        .await
        .unwrap();
    f.running.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_action_with_consent(id, &op.id, true, true)
        .await
        .is_err());
    f.running.store(false, Ordering::SeqCst);
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_action_with_consent(id, &op.id, true, true)
        .await
        .is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn restore_lost_reply_is_not_replayed_and_task_attachment_recovers() {
    let f = fixture(Reply::Lost, MachineKind::Lxc, Action::Restore).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_restore(id, target(MachineKind::Lxc), "before-work")
        .await
        .unwrap();
    assert_eq!(
        state
            .confirm_action_with_consent(id, &op.id, true, true)
            .await
            .unwrap()
            .phase,
        Phase::Uncertain
    );
    state
        .confirm_action_with_consent(id, &op.id, true, true)
        .await
        .unwrap();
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
async fn restore_task_ok_with_changed_snapshot_does_not_claim_success() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Restore).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_restore(id, target(MachineKind::Qemu), "before-work")
        .await
        .unwrap();
    state
        .confirm_action_with_consent(id, &op.id, true, true)
        .await
        .unwrap();
    f.changed.store(true, Ordering::SeqCst);
    state.read_action(id, &op.id).await.unwrap();
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Uncertain
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}
