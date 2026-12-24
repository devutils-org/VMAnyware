use super::*;

#[tokio::test]
async fn workflow_pauses_on_restart_reconnect_and_expiry_then_resumes_without_cloning_again() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, flow, hash) = workflow_review(&state, &f).await;
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    state.advance_workflow(id, &op.id, &flow).await.unwrap();
    assert!(state.pause_workflow(id, &op.id, "wrong-workflow").is_err());
    state.pause_workflow(id, &op.id, &flow).unwrap();
    assert_eq!(
        workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
        "paused"
    );
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
    state.read_action(id, &op.id).await.unwrap();
    state.read_action(id, &op.id).await.unwrap();
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
        "paused"
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    let new_connection = connect(&state, &f).await;
    assert_eq!(
        workflow_value(
            &state
                .advance_workflow(new_connection, &op.id, &flow)
                .await
                .unwrap()
        )["phase"],
        "paused"
    );
    let id = new_connection;
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|o| o.id == op.id).unwrap();
            let mut value = workflow_value(saved);
            value["runDeadline"] = serde_json::json!(now() - 1);
            saved.workflow = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
        "paused"
    );
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    assert_eq!(
        workflow_to_stop(&state, id, &op, &flow).await.phase,
        Phase::Provisioned
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn workflow_uncertain_mutations_stop_without_replay_or_skipping_stages() {
    for reply in [
        Reply::Lost,
        Reply::LostRegeneration,
        Reply::LostFirstStart,
        Reply::LostPackageInstall,
        Reply::LostPackageVerify,
        Reply::LostPostSnapshot,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, flow, hash) = workflow_review(&state, &f).await;
        state
            .approve_workflow(id, &op.id, &flow, &hash, true, true)
            .unwrap();
        let stopped = workflow_to_stop(&state, id, &op, &flow).await;
        assert_eq!(workflow_value(&stopped)["phase"], "blocked");
        assert_ne!(stopped.phase, Phase::Provisioned);
        assert!(state.prepare_workflow(id, &op.id).is_err());
        state.advance_workflow(id, &op.id, &flow).await.unwrap();
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert!(f.regeneration_puts.load(Ordering::SeqCst) <= 1);
        assert!(f.first_start_posts.load(Ordering::SeqCst) <= 1);
        assert!(f.package_installs.load(Ordering::SeqCst) <= 1);
        assert!(f.package_verifications.load(Ordering::SeqCst) <= 1);
        assert!(f.post_snapshot_posts.load(Ordering::SeqCst) <= 1);
    }
}

#[tokio::test]
async fn workflow_cloud_init_rechecks_are_bounded_and_network_wait_sends_no_process() {
    for waiting_report in [true, false] {
        let f = fixture(
            if waiting_report {
                Reply::WaitingCloudProbe
            } else {
                Reply::Accepted
            },
            MachineKind::Qemu,
            Action::Create,
        )
        .await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, flow, hash) = workflow_review(&state, &f).await;
        state
            .approve_workflow(id, &op.id, &flow, &hash, true, true)
            .unwrap();
        if waiting_report {
            let stopped = workflow_to_stop(&state, id, &op, &flow).await;
            assert_eq!(workflow_value(&stopped)["phase"], "blocked");
            assert_eq!(f.probe_execs.load(Ordering::SeqCst), 30);
        } else {
            for _ in 0..50 {
                let saved = state.advance_workflow(id, &op.id, &flow).await.unwrap();
                if workflow_value(&saved)["step"] == "prepare_cloud_check" {
                    break;
                }
            }
            f.network_bad.store(true, Ordering::SeqCst);
            let saved = state.advance_workflow(id, &op.id, &flow).await.unwrap();
            assert_eq!(workflow_value(&saved)["phase"], "active");
            assert_eq!(workflow_value(&saved)["step"], "prepare_cloud_check");
            assert_eq!(f.probe_execs.load(Ordering::SeqCst), 0);
            state
                .journal
                .edit(|ops| {
                    let saved = ops.iter_mut().find(|o| o.id == op.id).unwrap();
                    let mut value = workflow_value(saved);
                    value["guestDeadline"] = serde_json::json!(now() - 1);
                    saved.workflow = Some(serde_json::from_value(value).unwrap());
                    Ok(())
                })
                .unwrap();
            assert_eq!(
                workflow_value(&state.advance_workflow(id, &op.id, &flow).await.unwrap())["phase"],
                "blocked"
            );
            assert_eq!(f.probe_execs.load(Ordering::SeqCst), 0);
        }
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.package_installs.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn workflow_interrupted_dispatch_claim_recovers_paused_and_never_resends_clone() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, flow, hash) = workflow_review(&state, &f).await;
    state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|o| o.id == op.id).unwrap();
            saved.phase = Phase::Submitting;
            saved.creation_confirmed = true;
            let mut value = workflow_value(saved);
            value["busy"] = serde_json::json!(uuid::Uuid::new_v4().to_string());
            saved.workflow = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    let saved = state.advance_workflow(id, &op.id, &flow).await.unwrap();
    assert_eq!(saved.phase, Phase::Uncertain);
    assert_eq!(workflow_value(&saved)["phase"], "paused");
    assert!(workflow_value(&saved)["busy"].is_null());
    assert!(state.prepare_workflow(id, &op.id).is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn workflow_expired_review_and_changed_connection_cannot_grant_execution() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, flow, hash) = workflow_review(&state, &f).await;
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|o| o.id == op.id).unwrap();
            let mut value = workflow_value(saved);
            value["reviewExpiresAt"] = serde_json::json!(now() - 1);
            saved.workflow = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    let saved = state
        .approve_workflow(id, &op.id, &flow, &hash, true, true)
        .unwrap();
    assert_eq!(workflow_value(&saved)["phase"], "paused");
    let review = state.prepare_workflow(id, &op.id).unwrap();
    let flow = workflow_value(&review)["id"].as_str().unwrap().to_string();
    let new_id = connect(&state, &f).await;
    let saved = state
        .approve_workflow(new_id, &op.id, &flow, &hash, true, true)
        .unwrap();
    assert_eq!(workflow_value(&saved)["phase"], "paused");
    state.advance_workflow(new_id, &op.id, &flow).await.unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 0);
    assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn provisioned_requires_final_gate_retains_identity_and_recovers_without_replay() {
    for reply in [
        Reply::Accepted,
        Reply::RequestedPostSnapshot,
        Reply::EmptyPackages,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op) = if f.empty_packages {
            let (id, op, stage) = package_review(&state, &f).await;
            (
                id,
                state
                    .confirm_packages(id, &op.id, &stage, true, false)
                    .await
                    .unwrap(),
            )
        } else {
            packages_verified(&state, &f).await
        };
        let previous_network_reads = f.network_reads.load(Ordering::SeqCst);
        assert!(state.finish_provisioning(id, &op.id).await.is_err());
        assert_eq!(
            f.network_reads.load(Ordering::SeqCst),
            previous_network_reads
        );
        let review = state.prepare_post_snapshot(id, &op.id).await.unwrap();
        if f.post_snapshot_requested {
            assert!(state.finish_provisioning(id, &op.id).await.is_err());
            let stage = post_snapshot_value(&review)["id"]
                .as_str()
                .unwrap()
                .to_string();
            state
                .confirm_post_snapshot(id, &op.id, &stage, true)
                .await
                .unwrap();
            assert!(state.finish_provisioning(id, &op.id).await.is_err());
            state.read_action(id, &op.id).await.unwrap();
            state.read_action(id, &op.id).await.unwrap();
        }
        let completed = state.finish_provisioning(id, &op.id).await.unwrap();
        assert_eq!(completed.phase, Phase::Provisioned);
        assert!(completed.phase.terminal());
        assert!(completed.validate());
        let value = serde_json::to_value(&completed).unwrap();
        assert_eq!(value["provisioned"]["network"]["ipv4"], "192.0.2.41");
        assert_eq!(
            value["creation"],
            serde_json::to_value(&op).unwrap()["creation"]
        );
        assert_eq!(
            f.network_reads.load(Ordering::SeqCst),
            previous_network_reads + 1
        );
        let mut invalid = completed.clone();
        invalid.provisioned = None;
        assert!(!invalid.validate());
        invalid = completed.clone();
        invalid.phase = Phase::CloudInitConfigured;
        assert!(!invalid.validate());
        invalid = completed.clone();
        invalid.upid = None;
        assert!(!invalid.validate());
        invalid = completed.clone();
        invalid.packages = None;
        assert!(!invalid.validate());
        let mut forged = value.clone();
        forged["provisioned"]["network"]["mac"] = serde_json::json!("02:00:00:00:99:99");
        assert!(!serde_json::from_value::<Operation>(forged)
            .unwrap()
            .validate());
        drop(state);
        let state = DirectProxmox::with_journal(path);
        let id = connect(&state, &f).await;
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(saved.phase, Phase::Provisioned);
        assert_eq!(
            serde_json::to_value(&saved).unwrap()["provisioned"],
            value["provisioned"]
        );
        state.finish_provisioning(id, &op.id).await.unwrap();
        assert_eq!(
            f.network_reads.load(Ordering::SeqCst),
            previous_network_reads + 1
        );
        // A later failed address refresh must not erase the historical completion.
        f.network_bad.store(true, Ordering::SeqCst);
        let saved = state.read_guest_network(id, &op.id).await.unwrap();
        assert_eq!(saved.phase, Phase::Provisioned);
        assert!(saved.validate());
        assert_eq!(
            serde_json::to_value(&saved).unwrap()["provisioned"],
            value["provisioned"]
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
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
    }
}
