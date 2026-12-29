use super::*;

#[tokio::test]
async fn environment_registry_migrates_schema_one_before_clearing_operations_and_refuses_corruption(
) {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let file = path.join("journal.json");
    let state = DirectProxmox::with_journal(path.clone());
    let (_, op, _) = retained_environment(&state, &f).await;
    drop(state);
    let mut legacy: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    legacy["schema"] = serde_json::json!(1);
    legacy.as_object_mut().unwrap().remove("environments");
    fs::write(&file, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state.clear_history(id, true).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["schema"], 10);
    assert_eq!(saved["operations"], serde_json::json!([]));
    assert_eq!(saved["environments"].as_array().unwrap().len(), 1);
    assert_eq!(saved["environments"][0]["source"]["id"], op.id);
    assert!(saved["environments"][0]["source"].get("workflow").is_none());
    let mut damaged = saved.clone();
    damaged["environments"][0]["source"]["creation"]["canonicalYaml"] = serde_json::json!("broken");
    let bytes = serde_json::to_vec(&damaged).unwrap();
    fs::write(&file, &bytes).unwrap();
    assert!(state.list_environments().is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    damaged = saved;
    damaged["schema"] = serde_json::json!(99);
    let bytes = serde_json::to_vec(&damaged).unwrap();
    fs::write(&file, &bytes).unwrap();
    assert!(state.list_environments().is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
}

#[tokio::test]
async fn environment_registry_observes_identity_not_vmid_and_keeps_failures_separate_from_proof() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, _, instance) = retained_environment(&state, &f).await;
    state.clear_history(id, true).unwrap();
    let original =
        serde_json::to_value(state.list_environments().unwrap()).unwrap()[0]["provisioned"].clone();
    let observed = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(observed["observation"]["kind"], "owned");
    assert_eq!(observed["observation"]["power"], "running");
    assert_eq!(observed["observation"]["configurationChanged"], false);
    assert_eq!(
        observed["observation"]["differences"],
        serde_json::json!([])
    );
    assert_eq!(observed["observation"]["packages"], "checked");
    assert_eq!(f.drift_execs.load(Ordering::SeqCst), 1);
    f.env_git_missing.store(true, Ordering::SeqCst);
    let drifted = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        drifted["observation"]["differences"],
        serde_json::json!([{"setting":"package","expected":"git","actual":"missing"}])
    );
    f.env_git_missing.store(false, Ordering::SeqCst);
    f.changed.store(true, Ordering::SeqCst);
    let changed = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(changed["observation"]["configurationChanged"], true);
    // A snapshot, rollback or edit after provisioning changes the digest; the
    // same running machine still gets its MAC-bound address for SSH.
    let target =
        serde_json::to_value(state.prepare_environment_ssh(id, &instance).await.unwrap()).unwrap();
    assert_eq!(target["target"]["host"], "192.0.2.41");
    f.changed.store(false, Ordering::SeqCst);
    f.env_stopped.store(true, Ordering::SeqCst);
    let stopped = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(stopped["observation"]["power"], "stopped");
    // A stopped guest is not asked anything; its packages are reported as not checked.
    let execs = f.drift_execs.load(Ordering::SeqCst);
    assert_eq!(stopped["observation"]["packages"], "not_checked");
    assert_eq!(f.drift_execs.load(Ordering::SeqCst), execs);
    assert!(state.prepare_environment_ssh(id, &instance).await.is_err());
    f.env_stopped.store(false, Ordering::SeqCst);
    f.env_foreign.store(true, Ordering::SeqCst);
    let foreign = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(foreign["observation"]["kind"], "identity_mismatch");
    assert!(foreign["observation"].get("differences").is_none());
    assert!(foreign["observation"]["power"].is_null());
    assert!(state.prepare_environment_ssh(id, &instance).await.is_err());
    f.env_foreign.store(false, Ordering::SeqCst);
    f.env_visible.store(false, Ordering::SeqCst);
    let missing = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(missing["observation"]["kind"], "not_visible");
    f.env_visible.store(true, Ordering::SeqCst);
    f.env_forbidden.store(true, Ordering::SeqCst);
    let failed = serde_json::to_value(
        state
            .observe_retained_environment(id, &instance)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(failed["observation"]["kind"], "unavailable");
    assert!(failed["observation"]["power"].is_null());
    assert_eq!(failed["provisioned"], original);
    assert!(!fs::read_to_string(path.join("journal.json"))
        .unwrap()
        .contains("fixture-secret"));
    assert!(state
        .observe_retained_environment(id, &uuid::Uuid::new_v4().simple().to_string())
        .await
        .is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn environment_registry_conflicts_and_wrong_server_do_not_replace_retained_identity() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (_, op, instance) = retained_environment(&state, &f).await;
    let bytes = fs::read(path.join("journal.json")).unwrap();
    let mut conflicting = op.clone();
    conflicting.id = uuid::Uuid::new_v4().to_string();
    assert!(conflicting.validate());
    assert!(state
        .journal
        .edit(|ops| {
            ops.push(conflicting);
            Ok(())
        })
        .is_err());
    assert_eq!(fs::read(path.join("journal.json")).unwrap(), bytes);
    let other = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let other_id = connect(&state, &other).await;
    assert!(state
        .observe_retained_environment(other_id, &instance)
        .await
        .is_err());
    assert!(state
        .prepare_environment_ssh(other_id, &instance)
        .await
        .is_err());
    assert_eq!(state.list_environments().unwrap().len(), 1);
    assert_eq!(other.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn workflow_full_approval_drives_all_stages_once_with_optional_snapshot_and_packages() {
    for reply in [
        Reply::Accepted,
        Reply::RequestedPostSnapshot,
        Reply::EmptyPackages,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, flow, hash) = workflow_review(&state, &f).await;
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert_eq!(workflow_value(&op)["effects"]["target"]["vmid"], 401);
        assert_eq!(workflow_value(&op)["effects"]["cpu"], 4);
        assert_eq!(workflow_value(&op)["effects"]["memoryMiB"], 8192);
        assert_eq!(workflow_value(&op)["effects"]["diskGiB"], 40);
        assert_eq!(workflow_value(&op)["effects"]["maxCloudInitChecks"], 30);
        let mut forged = serde_json::to_value(&op).unwrap();
        forged["workflow"]["effects"]["cpu"] = serde_json::json!(99);
        assert!(!serde_json::from_value::<Operation>(forged)
            .unwrap()
            .validate());
        assert!(state
            .approve_workflow(id, &op.id, &flow, &hash, false, true)
            .is_err());
        assert!(state
            .approve_workflow(id, &op.id, &flow, &hash, true, false)
            .is_err());
        assert!(state
            .approve_workflow(id, &op.id, &flow, "wrong", true, true)
            .is_err());
        assert_eq!(
            workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
            "review"
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        state
            .approve_workflow(id, &op.id, &flow, &hash, true, true)
            .unwrap();
        let (a, b) = tokio::join!(
            state.advance_workflow(id, &op.id, &flow),
            state.advance_workflow(id, &op.id, &flow)
        );
        assert!(a.is_ok() || b.is_ok());
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        let completed = workflow_to_stop(&state, id, &op, &flow).await;
        assert_eq!(
            completed.phase,
            Phase::Provisioned,
            "{}",
            workflow_value(&completed)
        );
        assert_eq!(workflow_value(&completed)["phase"], "complete");
        assert!(completed.validate());
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.resize_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.cloud_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
        assert_eq!(
            f.package_installs.load(Ordering::SeqCst),
            usize::from(!f.empty_packages)
        );
        assert_eq!(
            f.package_verifications.load(Ordering::SeqCst),
            usize::from(!f.empty_packages)
        );
        assert_eq!(
            f.post_snapshot_posts.load(Ordering::SeqCst),
            usize::from(f.post_snapshot_requested)
        );
        state.advance_workflow(id, &op.id, &flow).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    }
}
