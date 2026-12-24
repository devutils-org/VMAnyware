use super::*;

#[tokio::test]
async fn lost_response_is_not_replayed_and_explicit_task_attachment_recovers_it() {
    let f = fixture(Reply::Lost, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Uncertain
    );
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Uncertain
    );
    assert!(state
        .prepare_action(id, target(MachineKind::Qemu), Action::Shutdown)
        .await
        .is_err());
    drop(state);
    let reopened = DirectProxmox::with_journal(path);
    let id = connect(&reopened, &f).await;
    assert_eq!(
        reopened.read_action(id, &op.id).await.unwrap().phase,
        Phase::Uncertain
    );
    assert!(reopened
        .attach_task(id, op.id.clone(), f.upid.clone(), false)
        .await
        .is_err());
    assert!(reopened
        .attach_task(id, op.id.clone(), f.upid.replace(":201:", ":202:"), true)
        .await
        .is_err());
    assert!(reopened
        .attach_task(
            id,
            op.id.clone(),
            f.upid.replace("qmstart", "qmshutdown"),
            true
        )
        .await
        .is_err());
    assert_eq!(
        reopened
            .attach_task(id, op.id.clone(), f.upid.clone(), true)
            .await
            .unwrap()
            .phase,
        Phase::Running
    );
    assert_eq!(
        reopened.read_action(id, &op.id).await.unwrap().phase,
        Phase::Succeeded
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn changed_config_or_power_and_expired_review_cannot_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    f.changed.store(false, Ordering::SeqCst);
    f.running.store(true, Ordering::SeqCst);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    f.running.store(false, Ordering::SeqCst);
    state
        .journal
        .edit(|ops| {
            ops[0].expires_at = 0;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Cancelled
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn authorization_failure_is_terminal_but_unmatched_task_is_uncertain() {
    for (reply, phase) in [
        (Reply::Forbidden, Phase::Failed),
        (Reply::WrongTask, Phase::Uncertain),
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Start).await;
        let directory = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(directory.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = state
            .prepare_action(id, target(MachineKind::Qemu), Action::Start)
            .await
            .unwrap();
        let result = state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(result.phase, phase);
        assert!(!result.note.contains("fixture-secret"));
        state.confirm_action(id, &op.id, true).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn provider_task_failure_does_not_expose_raw_details() {
    let f = fixture(Reply::FailedTask, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    state.confirm_action(id, &op.id, true).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let result = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(result.phase, Phase::Failed);
    assert!(!serde_json::to_string(&result)
        .unwrap()
        .contains("fixture-secret"));
}

#[tokio::test]
async fn corrupt_history_and_other_server_refuse_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let other = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    let id = connect(&state, &other).await;
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    fs::write(path.join("journal.json"), b"broken").unwrap();
    assert!(state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .is_err());
    assert_eq!(
        f.posts.load(Ordering::SeqCst) + other.posts.load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn concurrent_confirmation_claims_the_dispatch_marker_once() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    let (a, b) = tokio::join!(
        state.confirm_action(id, &op.id, true),
        state.confirm_action(id, &op.id, true)
    );
    assert!(a.is_ok() || b.is_ok());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn restart_cancels_unsubmitted_reviews_and_never_resends_submission_marker() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Cancelled
    );
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    state
        .journal
        .edit(|ops| {
            ops.iter_mut().find(|v| v.id == op.id).unwrap().phase = Phase::Submitting;
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Uncertain
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn uncertain_outcome_requires_manual_acknowledgement_and_is_never_replayed() {
    let f = fixture(Reply::Lost, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    state.confirm_action(id, &op.id, true).await.unwrap();
    assert!(state.acknowledge_action(id, &op.id, false).await.is_err());
    let result = state.acknowledge_action(id, &op.id, true).await.unwrap();
    assert_eq!(result.phase, Phase::Acknowledged);
    assert!(result.note.contains("outcome remains unknown"));
    assert_eq!(
        state.confirm_action(id, &op.id, true).await.unwrap().phase,
        Phase::Acknowledged
    );
    assert!(state
        .prepare_action(id, target(MachineKind::Qemu), Action::Shutdown)
        .await
        .is_ok());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn known_running_task_cannot_be_acknowledged_and_changed_power_is_not_success() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    state.confirm_action(id, &op.id, true).await.unwrap();
    state
        .journal
        .edit(|ops| {
            ops.iter_mut()
                .find(|saved| saved.id == op.id)
                .unwrap()
                .phase = Phase::Uncertain;
            Ok(())
        })
        .unwrap();
    assert!(state.acknowledge_action(id, &op.id, true).await.is_err());
    f.running.store(false, Ordering::SeqCst);
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Uncertain
    );
    assert_eq!(
        state
            .acknowledge_action(id, &op.id, true)
            .await
            .unwrap()
            .phase,
        Phase::Acknowledged
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn journal_lock_refuses_dispatch_and_files_are_private() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Start).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = state
        .prepare_action(id, target(MachineKind::Qemu), Action::Start)
        .await
        .unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path.join("journal.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    drop(lock);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(
            fs::metadata(path.join("journal.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }
    state.confirm_action(id, &op.id, true).await.unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}
