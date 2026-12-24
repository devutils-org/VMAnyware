use super::*;

#[tokio::test]
async fn confirmed_clone_posts_once_and_recovers_as_cloned_not_ready() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = prepare_clone(&state, id).await;
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    assert!(state.confirm_action(id, &op.id, true).await.is_err());
    assert!(state
        .confirm_review(id, &op.id, false, false, true)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_review(id, &op.id, true, false, true),
        state.confirm_review(id, &op.id, true, false, true)
    );
    a.unwrap();
    b.unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Running
    );
    let result = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(result.phase, Phase::Cloned);
    assert!(result.note.contains("readiness are not complete"));
    assert_eq!(
        state.read_action(id, &op.id).await.unwrap().phase,
        Phase::Cloned
    );
    state
        .confirm_review(id, &op.id, true, false, true)
        .await
        .unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn clone_ownership_stopped_state_and_unlock_are_required_after_task_ok() {
    for reply in [
        Reply::WrongCloneOwner,
        Reply::RunningClone,
        Reply::LockedClone,
        Reply::AutostartCloneTarget,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = prepare_clone(&state, id).await;
        state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Uncertain
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn clone_lost_reply_and_wrong_source_task_never_replay() {
    for reply in [Reply::Lost, Reply::WrongTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = prepare_clone(&state, id).await;
        assert_eq!(
            state
                .confirm_review(id, &op.id, true, false, true)
                .await
                .unwrap()
                .phase,
            Phase::Uncertain
        );
        state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        state
            .attach_task(id, op.id.clone(), f.upid.clone(), true)
            .await
            .unwrap();
        assert_eq!(
            state.read_action(id, &op.id).await.unwrap().phase,
            Phase::Cloned
        );
    }
}

#[tokio::test]
async fn changed_plan_and_unsafe_clone_topology_refuse_post() {
    for reply in [
        Reply::Accepted,
        Reply::UnsafeCloneTemplate,
        Reply::AutostartCloneTemplate,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let id = connect(&state, &f).await;
        let op = prepare_clone(&state, id).await;
        if matches!(reply, Reply::Accepted) {
            f.changed.store(true, Ordering::SeqCst);
        }
        assert!(state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .is_err());
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn cpu_memory_review_confirms_once_and_reads_exact_applied_values() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = cloned(&state, &f).await;
    let review = state.prepare_resources(id, &op.id).await.unwrap();
    let step = review.resources.as_ref().unwrap();
    assert_eq!(step.cpu, 4);
    assert_eq!(step.memory_mib, 8192);
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
    assert!(state
        .confirm_resources(id, &op.id, &step.id, false)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_resources(id, &op.id, &step.id, true),
        state.confirm_resources(id, &op.id, &step.id, true)
    );
    a.unwrap();
    b.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(saved.phase, Phase::ResourcesConfigured);
    assert_eq!(
        saved.resources.unwrap().phase,
        resources::ResourcePhase::Applied
    );
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}
