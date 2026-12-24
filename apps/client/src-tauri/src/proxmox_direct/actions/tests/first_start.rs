use super::*;

#[tokio::test]
async fn first_start_lost_reply_requires_matching_target_task_and_never_replays() {
    for reply in [Reply::LostFirstStart, Reply::WrongFirstStartTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, stage) = first_start_review(&state, &f).await;
        let saved = state
            .confirm_first_start(id, &op.id, &stage, true)
            .await
            .unwrap();
        assert_eq!(first_start_value(&saved)["phase"], "uncertain");
        assert!(state
            .attach_first_start_task(
                id,
                &op.id,
                &stage,
                f.first_start_upid.replace(":401:", ":201:"),
                true
            )
            .await
            .is_err());
        assert!(state
            .attach_first_start_task(
                id,
                &op.id,
                &stage,
                f.first_start_upid.replace("qmstart", "resize"),
                true
            )
            .await
            .is_err());
        assert!(state
            .attach_first_start_task(id, &op.id, &stage, f.first_start_upid.clone(), false)
            .await
            .is_err());
        state
            .confirm_first_start(id, &op.id, &stage, true)
            .await
            .unwrap();
        let mut fields = f
            .first_start_upid
            .split(':')
            .map(str::to_string)
            .collect::<Vec<_>>();
        fields[4] = format!("{:08X}", now().saturating_sub(3600));
        assert!(state
            .attach_first_start_task(id, &op.id, &stage, fields.join(":"), true)
            .await
            .is_err());
        state
            .attach_first_start_task(id, &op.id, &stage, f.first_start_upid.clone(), true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(first_start_value(&saved)["phase"], "started");
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn first_start_task_ok_requires_owned_unchanged_running_clone_and_no_pending_changes() {
    for reply in [
        Reply::StoppedAfterStart,
        Reply::ChangedAfterStart,
        Reply::ForeignAfterStart,
        Reply::FailedFirstStart,
        Reply::Accepted,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, stage) = first_start_review(&state, &f).await;
        state
            .confirm_first_start(id, &op.id, &stage, true)
            .await
            .unwrap();
        if matches!(reply, Reply::Accepted) {
            f.pending_resources.store(true, Ordering::SeqCst);
        }
        state.read_action(id, &op.id).await.unwrap();
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            first_start_value(&saved)["phase"],
            if matches!(reply, Reply::FailedFirstStart) {
                "failed"
            } else {
                "uncertain"
            }
        );
        assert!(!saved.note.contains("fixture-secret"));
        state
            .confirm_first_start(id, &op.id, &stage, true)
            .await
            .unwrap();
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn first_start_cancel_changed_review_and_interrupted_marker_never_dispatch() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = first_start_review(&state, &f).await;
    state.cancel_first_start(id, &op.id, &stage).unwrap();
    state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 0);
    let review = state.prepare_first_start(id, &op.id).await.unwrap();
    let stage = first_start_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        first_start_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_first_start(id, &op.id).await.unwrap();
    let stage = first_start_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.first_start.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting");
            value["submittedAt"] = serde_json::json!(now());
            saved.first_start = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        first_start_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain"
    );
    state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .unwrap();
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn first_start_refuses_valid_but_changed_seed_preview_and_expired_review() {
    let f = fixture(Reply::ChangedSeedPreview, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, stage) = first_start_review(&state, &f).await;
    f.bad_seed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_first_start(id, &op.id, &stage, true)
        .await
        .is_err());
    f.bad_seed.store(false, Ordering::SeqCst);
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.first_start.as_ref().unwrap()).unwrap();
            value["expiresAt"] = serde_json::json!(now() - 1);
            saved.first_start = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        first_start_value(
            &state
                .confirm_first_start(id, &op.id, &stage, true)
                .await
                .unwrap()
        )["phase"],
        "cancelled"
    );
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn guest_network_is_mac_bound_read_only_and_ssh_preparation_reobserves_without_trust() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op) = started_creation(&state, &f).await;
    let saved = state.read_guest_network(id, &op.id).await.unwrap();
    let network = first_start_value(&saved)["guestNetwork"].clone();
    assert_eq!(network["ipv4"], "192.0.2.41");
    assert_eq!(network["interface"], "ens18");
    assert_eq!(network["mac"], "02:00:00:00:04:01");
    let prepared =
        serde_json::to_value(state.prepare_guest_ssh(id, &op.id).await.unwrap()).unwrap();
    assert_eq!(prepared["target"]["host"], "192.0.2.41");
    assert_eq!(prepared["target"]["port"], 22);
    assert_eq!(
        prepared["target"]["username"],
        op.creation.as_ref().unwrap().guest_user()
    );
    assert!(prepared["target"].get("fingerprint").is_none());
    assert_eq!(f.network_reads.load(Ordering::SeqCst), 2);
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.regeneration_puts.load(Ordering::SeqCst), 1);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        first_start_value(&state.read_action(id, &op.id).await.unwrap())["guestNetwork"]["ipv4"],
        "192.0.2.41"
    );
    assert_eq!(f.network_reads.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn guest_network_failure_invalidates_saved_address_and_refuses_ssh_handoff() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op) = started_creation(&state, &f).await;
    assert!(
        first_start_value(&state.read_guest_network(id, &op.id).await.unwrap())
            .get("guestNetwork")
            .is_some()
    );
    f.network_bad.store(true, Ordering::SeqCst);
    let saved = state.read_guest_network(id, &op.id).await.unwrap();
    assert!(first_start_value(&saved).get("guestNetwork").is_none());
    assert!(!saved.note.contains("fixture-secret"));
    assert!(state.prepare_guest_ssh(id, &op.id).await.is_err());
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn guest_network_refuses_wrong_mac_ambiguity_permission_config_change_and_paused_guest() {
    for reply in [
        Reply::GuestWrongMac,
        Reply::GuestDuplicateMac,
        Reply::GuestAmbiguousIpv4,
        Reply::GuestNetworkForbidden,
        Reply::ChangedDuringNetwork,
        Reply::GuestPaused,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op) = started_creation(&state, &f).await;
        let saved = state.read_guest_network(id, &op.id).await.unwrap();
        assert!(first_start_value(&saved).get("guestNetwork").is_none());
        assert!(!saved.note.contains("fixture-secret"));
        assert_eq!(saved.phase, Phase::CloudInitConfigured);
        assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn guest_network_requires_verified_start_and_current_connection() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, _) = first_start_review(&state, &f).await;
    assert!(state.read_guest_network(id, &op.id).await.is_err());
    assert!(state.prepare_guest_ssh(id, &op.id).await.is_err());
    assert!(state.read_guest_network(id + 1, &op.id).await.is_err());
    assert_eq!(f.network_reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cloud_probe_fixed_command_is_reviewed_once_and_pid_recovers_after_restart() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, probe) = cloud_probe_review(&state, &f).await;
    assert!(state
        .confirm_cloud_probe(id, &op.id, &probe, false)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_cloud_probe(id, &op.id, &probe, true),
        state.confirm_cloud_probe(id, &op.id, &probe, true)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        cloud_probe_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "pending"
    );
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(cloud_probe_value(&saved)["phase"], "clean");
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert!(saved.note.contains("readiness remain unverified"));
    assert!(!std::fs::read_to_string(path.join("journal.json"))
        .unwrap()
        .contains("out-data"));
    assert!(state.prepare_cloud_probe(id, &op.id).await.is_err());
    assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn cloud_probe_lost_or_invalid_pid_is_uncertain_without_replay() {
    for reply in [Reply::LostCloudProbe, Reply::InvalidProbePid] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, probe) = cloud_probe_review(&state, &f).await;
        let saved = state
            .confirm_cloud_probe(id, &op.id, &probe, true)
            .await
            .unwrap();
        assert_eq!(cloud_probe_value(&saved)["phase"], "uncertain");
        state
            .confirm_cloud_probe(id, &op.id, &probe, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert!(state.prepare_cloud_probe(id, &op.id).await.is_err());
        assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
        assert_eq!(f.probe_reads.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn cloud_probe_dirty_truncated_and_not_finished_results_never_claim_clean() {
    for reply in [
        Reply::DirtyCloudProbe,
        Reply::TruncatedCloudProbe,
        Reply::WaitingCloudProbe,
    ] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, probe) = cloud_probe_review(&state, &f).await;
        state
            .confirm_cloud_probe(id, &op.id, &probe, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        let saved = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            cloud_probe_value(&saved)["phase"],
            if matches!(reply, Reply::WaitingCloudProbe) {
                "waiting_cloud_init"
            } else {
                "failed"
            }
        );
        assert!(!saved.note.contains("fixture-secret"));
        assert!(!std::fs::read_to_string(path.join("journal.json"))
            .unwrap()
            .contains("fixture-secret"));
        if matches!(reply, Reply::WaitingCloudProbe) {
            let next = state.prepare_cloud_probe(id, &op.id).await.unwrap();
            assert_ne!(cloud_probe_value(&next)["id"], probe);
            assert_eq!(cloud_probe_value(&next)["phase"], "review");
        } else {
            assert!(state.prepare_cloud_probe(id, &op.id).await.is_err());
        }
        assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn cloud_probe_deadline_expires_without_extending_or_reexecuting() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, probe) = cloud_probe_review(&state, &f).await;
    state
        .confirm_cloud_probe(id, &op.id, &probe, true)
        .await
        .unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let stage = saved.first_start.as_mut().unwrap();
            let mut value = serde_json::to_value(stage.cloud_probe.as_ref().unwrap()).unwrap();
            value["deadline"] = serde_json::json!(now() - 1);
            stage.cloud_probe = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        cloud_probe_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "timed_out"
    );
    assert_eq!(f.probe_execs.load(Ordering::SeqCst), 1);
    assert_eq!(f.probe_reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cloud_probe_cancel_review_restart_and_interrupted_dispatch_do_not_execute() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, probe) = cloud_probe_review(&state, &f).await;
    state.cancel_cloud_probe(id, &op.id, &probe).unwrap();
    state
        .confirm_cloud_probe(id, &op.id, &probe, true)
        .await
        .unwrap();
    state.prepare_cloud_probe(id, &op.id).await.unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        cloud_probe_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_cloud_probe(id, &op.id).await.unwrap();
    let probe = cloud_probe_value(&review)["id"]
        .as_str()
        .unwrap()
        .to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let stage = saved.first_start.as_mut().unwrap();
            let mut value = serde_json::to_value(stage.cloud_probe.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting");
            value["deadline"] = serde_json::json!(now() + 300);
            stage.cloud_probe = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        cloud_probe_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain"
    );
    state
        .confirm_cloud_probe(id, &op.id, &probe, true)
        .await
        .unwrap();
    assert_eq!(f.probe_execs.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn packages_require_independent_verification_after_one_install_and_recover_both_pids() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = package_review(&state, &f).await;
    assert!(state
        .confirm_packages(id, &op.id, &stage, false, false)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_packages(id, &op.id, &stage, true, false),
        state.confirm_packages(id, &op.id, &stage, true, false)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(f.package_installs.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    state.read_action(id, &op.id).await.unwrap();
    let installed = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(packages_value(&installed)["phase"], "awaiting_verification");
    assert_eq!(f.package_verifications.load(Ordering::SeqCst), 0);
    assert!(state
        .confirm_packages(id, &op.id, &stage, false, true)
        .await
        .is_err());
    let (a, b) = tokio::join!(
        state.confirm_packages(id, &op.id, &stage, true, true),
        state.confirm_packages(id, &op.id, &stage, true, true)
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(f.package_verifications.load(Ordering::SeqCst), 1);
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state.read_action(id, &op.id).await.unwrap();
    let saved = state.read_action(id, &op.id).await.unwrap();
    assert_eq!(packages_value(&saved)["phase"], "verified");
    assert_eq!(saved.phase, Phase::CloudInitConfigured);
    assert!(saved.note.contains("readiness remain unverified"));
    assert!(state.prepare_packages(id, &op.id).await.is_err());
    state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    state
        .confirm_packages(id, &op.id, &stage, true, true)
        .await
        .unwrap();
    assert_eq!(f.package_installs.load(Ordering::SeqCst), 1);
    assert_eq!(f.package_verifications.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn packages_lost_install_or_verification_pid_never_replay() {
    for reply in [Reply::LostPackageInstall, Reply::LostPackageVerify] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, stage) = package_review(&state, &f).await;
        let mut saved = state
            .confirm_packages(id, &op.id, &stage, true, false)
            .await
            .unwrap();
        if matches!(reply, Reply::LostPackageVerify) {
            state.read_action(id, &op.id).await.unwrap();
            state.read_action(id, &op.id).await.unwrap();
            saved = state
                .confirm_packages(id, &op.id, &stage, true, true)
                .await
                .unwrap();
        }
        assert_eq!(
            packages_value(&saved)["phase"],
            if matches!(reply, Reply::LostPackageInstall) {
                "uncertain_install"
            } else {
                "uncertain_verify"
            }
        );
        state
            .confirm_packages(id, &op.id, &stage, true, false)
            .await
            .unwrap();
        state
            .confirm_packages(id, &op.id, &stage, true, true)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        assert!(state.prepare_packages(id, &op.id).await.is_err());
        assert_eq!(f.package_installs.load(Ordering::SeqCst), 1);
        assert_eq!(
            f.package_verifications.load(Ordering::SeqCst),
            usize::from(matches!(reply, Reply::LostPackageVerify))
        );
    }
}

#[tokio::test]
async fn packages_reject_install_failure_and_exit_zero_without_verification_proof() {
    for reply in [Reply::FailedPackageInstall, Reply::WrongPackageVerification] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, stage) = package_review(&state, &f).await;
        state
            .confirm_packages(id, &op.id, &stage, true, false)
            .await
            .unwrap();
        state.read_action(id, &op.id).await.unwrap();
        let mut saved = state.read_action(id, &op.id).await.unwrap();
        if matches!(reply, Reply::WrongPackageVerification) {
            state
                .confirm_packages(id, &op.id, &stage, true, true)
                .await
                .unwrap();
            state.read_action(id, &op.id).await.unwrap();
            saved = state.read_action(id, &op.id).await.unwrap();
        }
        assert_eq!(packages_value(&saved)["phase"], "failed");
        assert!(!saved.note.contains("fixture-secret"));
        assert!(!std::fs::read_to_string(path.join("journal.json"))
            .unwrap()
            .contains("fixture-secret"));
        assert_eq!(f.package_installs.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn packages_empty_set_is_explicit_noop_with_no_package_process() {
    let f = fixture(Reply::EmptyPackages, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, op, stage) = package_review(&state, &f).await;
    assert_eq!(packages_value(&op)["declarations"], serde_json::json!([]));
    let saved = state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    assert_eq!(packages_value(&saved)["phase"], "no_packages");
    assert!(saved.note.contains("no guest package process"));
    assert_eq!(f.package_installs.load(Ordering::SeqCst), 0);
    assert_eq!(f.package_verifications.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn packages_cancel_changed_config_restart_and_deadline_refuse_execution() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, stage) = package_review(&state, &f).await;
    state.cancel_packages(id, &op.id, &stage).unwrap();
    state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    let review = state.prepare_packages(id, &op.id).await.unwrap();
    let stage = packages_value(&review)["id"].as_str().unwrap().to_string();
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    assert_eq!(
        packages_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "cancelled"
    );
    let review = state.prepare_packages(id, &op.id).await.unwrap();
    let stage = packages_value(&review)["id"].as_str().unwrap().to_string();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.packages.as_ref().unwrap()).unwrap();
            value["phase"] = serde_json::json!("submitting_install");
            value["confirmed"] = serde_json::json!(true);
            value["deadline"] = serde_json::json!(now() + 1200);
            saved.packages = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    assert_eq!(
        packages_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "uncertain_install"
    );
    state
        .confirm_packages(id, &op.id, &stage, true, false)
        .await
        .unwrap();
    state
        .journal
        .edit(|ops| {
            let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
            let mut value = serde_json::to_value(saved.packages.as_ref().unwrap()).unwrap();
            value["deadline"] = serde_json::json!(now() - 1);
            saved.packages = Some(serde_json::from_value(value).unwrap());
            Ok(())
        })
        .unwrap();
    assert_eq!(
        packages_value(&state.read_action(id, &op.id).await.unwrap())["phase"],
        "timed_out"
    );
    assert_eq!(f.package_installs.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn guest_agent_preflight_disabled_after_review_refuses_clone_without_modifying_template() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = prepare_clone(&state, id).await;
    for value in [
        serde_json::json!(0),
        serde_json::json!(false),
        serde_json::json!("enabled=0,type=virtio"),
        serde_json::json!("1,path=/dev/private-agent"),
    ] {
        *f.template_agent.lock().unwrap() = value.clone();
        let error = state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .expect_err("disabled agent cloned");
        assert!(!error.contains("/dev/"));
        assert_eq!(*f.template_agent.lock().unwrap(), value);
        assert_eq!(f.posts.load(Ordering::SeqCst), 0);
        assert_eq!(f.resource_puts.load(Ordering::SeqCst), 0);
        assert_eq!(
            state.journal.read(&op.endpoint, &op.id).unwrap().phase,
            Phase::Review
        );
    }
}
