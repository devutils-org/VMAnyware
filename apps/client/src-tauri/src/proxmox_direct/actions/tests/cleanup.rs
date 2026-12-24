use super::*;

#[tokio::test]
async fn deletion_reconciliation_refuses_unverified_task_volume_preservation_visibility_or_vmid_and_keeps_failure(
) {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, _, instance, attempt) = failed_deletion_reconciliation_source(&state, &f, false).await;
    for case in 0..9 {
        {
            let mut mode = f.deletion_fixture.lock().unwrap();
            *mode = DeletionFixture {
                active: true,
                deleted: true,
                failed_task: true,
                task_reads: 2,
                ..Default::default()
            };
            match case {
                0 => mode.task_running = true,
                1 => mode.task_unavailable = true,
                2 => mode.wrong_task_status = true,
                3 => mode.missing_task_exit = true,
                4 => mode.remaining_volume = true,
                5 => mode.missing_preserved = true,
                6 => mode.denied_visibility = true,
                7 => mode.refused_absence = true,
                _ => mode.task_outcome_changes = true,
            }
        }
        let error = state
            .reconcile_retained_deletion(id, &instance, &attempt, true)
            .await
            .err()
            .expect("unverified reconciliation retired source");
        assert!(!error.contains("fixture-secret"));
        let row = serde_json::to_value(state.list_environments().unwrap()).unwrap()[0].clone();
        assert_eq!(row["deletionAttempt"]["phase"], "failed");
        assert!(
            row["deletionAttempt"]["retiredAt"].is_null()
                && row["deletionAttempt"]["reconciliation"].is_null()
                && row["deletionAttempt"]["check"].is_null()
        );
        assert!(state.retained_recreation_source(id, &instance).is_err());
    }
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn deletion_reconciliation_concurrent_uncertain_success_keeps_one_dated_proof_and_never_resends(
) {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
    f.deletion_fixture.lock().unwrap().remaining_volume = true;
    let running = serde_json::to_value(
        state
            .confirm_retained_deletion(id, &instance, consent)
            .await
            .unwrap(),
    )
    .unwrap();
    let attempt = running["deletionAttempt"]["id"].as_str().unwrap();
    assert!(state
        .reconcile_retained_deletion(id, &instance, attempt, true)
        .await
        .is_err());
    state.read_retained_deletion(id, &instance).await.unwrap();
    let unknown =
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap();
    assert_eq!(unknown["deletionAttempt"]["phase"], "uncertain");
    f.deletion_fixture.lock().unwrap().remaining_volume = false;
    let (a, b) = tokio::join!(
        state.reconcile_retained_deletion(id, &instance, attempt, true),
        state.reconcile_retained_deletion(id, &instance, attempt, true)
    );
    assert!(a.is_ok() || b.is_ok());
    let row = serde_json::to_value(state.list_environments().unwrap()).unwrap()[0].clone();
    assert_eq!(
        row["deletionAttempt"]["reconciliation"]["priorPhase"],
        "uncertain"
    );
    assert_eq!(
        row["deletionAttempt"]["reconciliation"]["taskOutcome"],
        "succeeded"
    );
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    assert_eq!(
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap(),
        row
    );
}

#[tokio::test]
async fn deletion_reconciliation_requires_attached_task_and_rejects_corrupted_proof() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, instance) = incomplete_cleanup_source(&state, &f).await;
    let row = serde_json::to_value(
        state
            .prepare_creation_cleanup(id, &op.id, true)
            .await
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    {
        let mut mode = f.deletion_fixture.lock().unwrap();
        mode.failed_task = true;
        mode.lost_reply = true;
    }
    let unknown = serde_json::to_value(
        state
            .confirm_retained_deletion(id, &instance, incomplete_cleanup_consent(&row))
            .await
            .unwrap(),
    )
    .unwrap();
    let attempt = unknown["deletionAttempt"]["id"].as_str().unwrap();
    assert!(state
        .reconcile_retained_deletion(id, &instance, attempt, true)
        .await
        .is_err());
    assert_eq!(f.deletion_fixture.lock().unwrap().task_reads, 0);
    state
        .attach_retained_deletion(id, &instance, attempt, f.delete_upid.clone(), true)
        .await
        .unwrap();
    state.read_retained_deletion(id, &instance).await.unwrap();
    state
        .reconcile_retained_deletion(id, &instance, attempt, true)
        .await
        .unwrap();
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    drop(state);
    let file = path.join("journal.json");
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for case in 0..3 {
        let mut raw = original.clone();
        let proof = &mut raw["environments"][0]["deletionAttempt"]["reconciliation"];
        match case {
            0 => proof["confirmed"] = serde_json::json!(false),
            1 => proof["priorPhase"] = serde_json::json!("running"),
            _ => proof["observedAt"] = serde_json::json!(0),
        }
        fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
        assert!(DirectProxmox::with_journal(path.clone())
            .list_environments()
            .is_err());
    }
}

#[tokio::test]
async fn incomplete_cleanup_freezes_original_retires_without_readiness_and_recreates_after_restart()
{
    for reply in [Reply::Accepted, Reply::FailedTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, instance) = incomplete_cleanup_source(&state, &f).await;
        let before = serde_json::to_value(&op).unwrap();
        assert!(state
            .prepare_creation_cleanup(id, &op.id, false)
            .await
            .unwrap()
            .is_none());
        assert!(state.list_environments().unwrap().is_empty());
        let row = serde_json::to_value(
            state
                .prepare_creation_cleanup(id, &op.id, true)
                .await
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(row["origin"], "incomplete_cleanup");
        assert!(row["provisioned"].is_null() && row["recreation"].is_null());
        assert_eq!(
            row["canonicalYaml"],
            op.creation.as_ref().unwrap().canonical_yaml
        );
        assert_eq!(row["deletion"]["executionEnabled"], false);
        assert_eq!(
            serde_json::to_value(state.journal.read(&op.endpoint, &op.id).unwrap()).unwrap(),
            before
        );
        assert!(state
            .journal
            .edit(|ops| {
                ops.retain(|saved| saved.id != op.id);
                Ok(())
            })
            .is_err());
        assert!(state
            .journal
            .edit(|ops| {
                ops.iter_mut().find(|saved| saved.id == op.id).unwrap().note = "changed".into();
                Ok(())
            })
            .is_err());
        assert!(state.prepare_workflow(id, &op.id).is_err());
        assert!(state.prepare_resources(id, &op.id).await.is_err());
        assert!(state
            .observe_retained_environment(id, &instance)
            .await
            .is_err());
        assert!(state.prepare_environment_ssh(id, &instance).await.is_err());
        assert!(state.retained_recreation_source(id, &instance).is_err());
        state.clear_history(id, true).unwrap();
        let old_consent = incomplete_cleanup_consent(&row);
        drop(state);
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        assert!(state
            .confirm_retained_deletion(id, &instance, old_consent)
            .await
            .is_err());
        let row = serde_json::to_value(state.prepare_deletion_review(id, &instance).await.unwrap())
            .unwrap();
        let consent = incomplete_cleanup_consent(&row);
        let (a, b) = tokio::join!(
            state.confirm_retained_deletion(id, &instance, consent.clone()),
            state.confirm_retained_deletion(id, &instance, consent.clone())
        );
        assert!(a.is_ok() || b.is_ok());
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
        let running =
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(running["deletionAttempt"]["phase"], "running");
        let retired =
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(retired["deletionAttempt"]["phase"], "deleted");
        assert!(retired["provisioned"].is_null() && retired["recreation"].is_object());
        assert_eq!(retired["canonicalYaml"], row["canonicalYaml"]);
        assert!(state.prepare_workflow(id, &op.id).is_err());
        // A retired frozen nonterminal source no longer blocks a fresh review.
        let (definition, _) = state.retained_recreation_source(id, &instance).unwrap();
        let request = op.creation.as_ref().unwrap().mapping();
        let plan = serde_json::to_value(
            state
                .creation_plan(id, request.clone(), definition.clone())
                .await
                .unwrap(),
        )
        .unwrap();
        let new = state
            .creation_review(
                id,
                request,
                definition,
                plan["planHash"].as_str().unwrap(),
                super::super::super::provisioning::plan::TemplateAttestation {
                    image_verified: true,
                    default_user_password_locked: true,
                    default_user_no_authorized_keys: true,
                    guest_agent_prepared: Some(true),
                },
            )
            .await
            .unwrap();
        assert_ne!(new.creation.as_ref().unwrap().instance_id, instance);
        assert!(new.provisioned.is_none() && !new.creation_confirmed);
        state.clear_history(id, true).unwrap();
        assert!(state.journal.read(&op.endpoint, &op.id).is_err());
        assert_eq!(
            serde_json::to_value(
                state
                    .prepare_creation_cleanup(id, &op.id, false)
                    .await
                    .unwrap()
                    .unwrap()
            )
            .unwrap(),
            retired
        );
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
        let raw: serde_json::Value =
            serde_json::from_slice(&fs::read(path.join("journal.json")).unwrap()).unwrap();
        assert_eq!(raw["schema"], 10);
        assert!(raw["environments"][0]["source"]["provisioned"].is_null());
        assert!(!raw.to_string().contains("fixture-secret"));
        drop(state);
        let offline = DirectProxmox::with_journal(path);
        assert_eq!(
            serde_json::to_value(offline.list_environments().unwrap()).unwrap()[0],
            retired
        );
    }
}

#[tokio::test]
async fn incomplete_cleanup_rejects_blocked_or_changed_scope_and_preserves_lost_delete_intent() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, instance) = incomplete_cleanup_source(&state, &f).await;
    deletion_case(&f, DeletionCase::Protected);
    assert!(state
        .prepare_creation_cleanup(id, &op.id, true)
        .await
        .is_err());
    assert!(state.list_environments().unwrap().is_empty());
    deletion_case(&f, DeletionCase::Normal);
    let row = serde_json::to_value(
        state
            .prepare_creation_cleanup(id, &op.id, true)
            .await
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let consent = incomplete_cleanup_consent(&row);
    deletion_case(&f, DeletionCase::ForeignOwner);
    assert!(state
        .confirm_retained_deletion(id, &instance, consent.clone())
        .await
        .is_err());
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
    deletion_case(&f, DeletionCase::Normal);
    f.deletion_fixture.lock().unwrap().lost_reply = true;
    let unknown = serde_json::to_value(
        state
            .confirm_retained_deletion(id, &instance, consent.clone())
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(unknown["deletionAttempt"]["phase"], "uncertain");
    assert!(unknown["provisioned"].is_null());
    state.clear_history(id, true).unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    let id = connect(&state, &f).await;
    state
        .confirm_retained_deletion(id, &instance, consent)
        .await
        .unwrap();
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    assert!(state.prepare_workflow(id, &op.id).is_err());
    let attempt = unknown["deletionAttempt"]["id"].as_str().unwrap();
    state
        .attach_retained_deletion(id, &instance, attempt, f.delete_upid.clone(), true)
        .await
        .unwrap();
    let retired =
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap();
    assert_eq!(retired["deletionAttempt"]["phase"], "deleted");
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn incomplete_cleanup_does_not_freeze_inflight_guest_requests_before_pid_retention() {
    for package in [false, true] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, op, _) = if package {
            package_review(&state, &f).await
        } else {
            cloud_probe_review(&state, &f).await
        };
        state
            .journal
            .edit(|ops| {
                let saved = ops.iter_mut().find(|saved| saved.id == op.id).unwrap();
                if package {
                    let mut value = serde_json::to_value(saved.packages.as_ref().unwrap()).unwrap();
                    value["phase"] = serde_json::json!("submitting_install");
                    value["confirmed"] = serde_json::json!(true);
                    value["deadline"] = serde_json::json!(now() + 1200);
                    saved.packages = Some(serde_json::from_value(value).unwrap());
                } else {
                    let stage = saved.first_start.as_mut().unwrap();
                    let mut value =
                        serde_json::to_value(stage.cloud_probe.as_ref().unwrap()).unwrap();
                    value["phase"] = serde_json::json!("submitting");
                    value["deadline"] = serde_json::json!(now() + 300);
                    stage.cloud_probe = Some(serde_json::from_value(value).unwrap());
                }
                Ok(())
            })
            .unwrap();
        f.env_stopped.store(true, Ordering::SeqCst);
        deletion_case(&f, DeletionCase::Normal);
        let report =
            serde_json::to_value(state.inspect_creation_recovery(id, &op.id).await.unwrap())
                .unwrap();
        assert!(report["review"].is_null());
        assert!(report["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b.as_str().unwrap().contains("guest execution request")));
        assert!(state
            .prepare_creation_cleanup(id, &op.id, true)
            .await
            .is_err());
        assert!(state.list_environments().unwrap().is_empty());
        assert_eq!(f.package_installs.load(Ordering::SeqCst), 0);
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn incomplete_cleanup_never_freezes_missing_task_and_rejects_forged_provisioned_origin() {
    let f = fixture(Reply::WrongTask, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let op = prepare_clone(&state, id).await;
    state
        .confirm_review(id, &op.id, true, false, true)
        .await
        .unwrap();
    assert!(state
        .prepare_creation_cleanup(id, &op.id, true)
        .await
        .is_err());
    assert!(state.list_environments().unwrap().is_empty());
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
    drop(state);
    drop(f);
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, _) = incomplete_cleanup_source(&state, &f).await;
    state
        .prepare_creation_cleanup(id, &op.id, true)
        .await
        .unwrap();
    drop(state);
    let file = path.join("journal.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    raw["environments"][0]["origin"] = serde_json::json!("provisioned");
    fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
    assert!(DirectProxmox::with_journal(path)
        .list_environments()
        .is_err());
}

#[tokio::test]
async fn creation_recovery_reads_owned_scope_without_mutation_and_retains_failed_evidence() {
    for reply in [Reply::Accepted, Reply::FailedTask] {
        let f = fixture(reply, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        let op = prepare_clone(&state, id).await;
        assert!(state.inspect_creation_recovery(id, &op.id).await.is_err());
        state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .unwrap();
        let pending =
            serde_json::to_value(state.inspect_creation_recovery(id, &op.id).await.unwrap())
                .unwrap();
        assert!(pending["review"].is_null());
        assert!(pending["blockers"][0]
            .as_str()
            .unwrap()
            .contains("not verified stopped"));
        let op = state.read_action(id, &op.id).await.unwrap();
        assert_eq!(
            op.phase,
            if matches!(reply, Reply::FailedTask) {
                Phase::Failed
            } else {
                Phase::Cloned
            }
        );
        deletion_case(&f, DeletionCase::Normal);
        f.env_stopped.store(true, Ordering::SeqCst);
        let before = serde_json::to_value(&op).unwrap();
        let result =
            serde_json::to_value(state.inspect_creation_recovery(id, &op.id).await.unwrap())
                .unwrap();
        assert_eq!(result["operationId"], op.id);
        assert_eq!(
            result["instanceId"],
            op.creation.as_ref().unwrap().instance_id
        );
        assert_eq!(result["blockers"], serde_json::json!([]));
        assert_eq!(result["review"]["executionEnabled"], false);
        assert!(
            result["review"]["scope"]["volumes"]
                .as_array()
                .unwrap()
                .len()
                >= 4
        );
        assert!(!result.to_string().contains("fixture-secret"));
        assert_eq!(
            serde_json::to_value(state.journal.read(&op.endpoint, &op.id).unwrap()).unwrap(),
            before
        );
        state.clear_history(id, true).unwrap();
        drop(state);
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        let saved = state.journal.read(&op.endpoint, &op.id).unwrap();
        assert_eq!(
            saved.creation.as_ref().unwrap().canonical_yaml,
            op.creation.as_ref().unwrap().canonical_yaml
        );
        assert_eq!(saved.phase, op.phase);
        assert!(
            serde_json::to_value(state.inspect_creation_recovery(id, &op.id).await.unwrap())
                .unwrap()["review"]
                .is_object()
        );
        assert!(state
            .confirm_review(id, &op.id, true, false, true)
            .await
            .is_ok());
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
        assert!(state.list_environments().unwrap().is_empty());
        assert!(!fs::read_to_string(path.join("journal.json"))
            .unwrap()
            .contains("fixture-secret"));
    }
}

#[tokio::test]
async fn creation_recovery_missing_task_stays_blocked_after_acknowledgement_and_history_clear() {
    let f = fixture(Reply::WrongTask, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let id = connect(&state, &f).await;
    let op = prepare_clone(&state, id).await;
    state
        .confirm_review(id, &op.id, true, false, true)
        .await
        .unwrap();
    for acknowledged in [false, true] {
        if acknowledged {
            state.acknowledge_action(id, &op.id, true).await.unwrap();
        }
        state.clear_history(id, true).unwrap();
        let report =
            serde_json::to_value(state.inspect_creation_recovery(id, &op.id).await.unwrap())
                .unwrap();
        assert!(report["review"].is_null());
        assert!(report["blockers"][0]
            .as_str()
            .unwrap()
            .contains("task ID is missing"));
    }
    assert!(state
        .inspect_creation_recovery(id + 1, &op.id)
        .await
        .is_err());
    assert!(state
        .inspect_creation_recovery(id, "unknown")
        .await
        .is_err());
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn creation_recovery_refuses_foreign_running_unsafe_scope_and_uncertain_stage() {
    for reply in [Reply::Accepted, Reply::LostResources, Reply::RunningClone] {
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
        state.read_action(id, &op.id).await.unwrap();
        if matches!(reply, Reply::LostResources) {
            let step = state.prepare_resources(id, &op.id).await.unwrap();
            let step = step.resources.as_ref().unwrap().id.clone();
            state
                .confirm_resources(id, &op.id, &step, true)
                .await
                .unwrap();
            let report =
                serde_json::to_value(state.inspect_creation_recovery(id, &op.id).await.unwrap())
                    .unwrap();
            assert!(report["review"].is_null());
            assert!(report["blockers"][0]
                .as_str()
                .unwrap()
                .contains("CPU/memory"));
            assert_eq!(f.resource_puts.load(Ordering::SeqCst), 1);
        } else if matches!(reply, Reply::RunningClone) {
            deletion_case(&f, DeletionCase::Normal);
            assert!(state.inspect_creation_recovery(id, &op.id).await.is_err());
        } else {
            for case in [
                DeletionCase::Protected,
                DeletionCase::ForeignOwner,
                DeletionCase::MissingAudit,
                DeletionCase::ConfigChanged,
                DeletionCase::Ha,
                DeletionCase::SnapshotForeign,
            ] {
                deletion_case(&f, case);
                assert!(state.inspect_creation_recovery(id, &op.id).await.is_err());
            }
            deletion_case(&f, DeletionCase::Normal);
            f.env_foreign.store(true, Ordering::SeqCst);
            assert!(state.inspect_creation_recovery(id, &op.id).await.is_err());
            f.env_foreign.store(false, Ordering::SeqCst);
            f.pending_resources.store(true, Ordering::SeqCst);
            assert!(state.inspect_creation_recovery(id, &op.id).await.is_err());
            f.pending_resources.store(false, Ordering::SeqCst);
            let guided = state.prepare_workflow(id, &op.id).unwrap();
            let flow = workflow_value(&guided);
            state
                .approve_workflow(
                    id,
                    &op.id,
                    flow["id"].as_str().unwrap(),
                    flow["effectsHash"].as_str().unwrap(),
                    true,
                    true,
                )
                .unwrap();
            let report =
                serde_json::to_value(state.inspect_creation_recovery(id, &op.id).await.unwrap())
                    .unwrap();
            assert!(report["review"].is_null());
            assert!(report["blockers"][0]
                .as_str()
                .unwrap()
                .contains("Pause guided"));
        }
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn retained_deletion_executes_once_restarts_and_retires_only_after_independent_absence() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, op, instance, consent) = deletion_execution_review(&state, &f).await;
    let before = serde_json::to_value(state.list_environments().unwrap()).unwrap()[0].clone();
    let (a, b) = tokio::join!(
        state.confirm_retained_deletion(id, &instance, consent.clone()),
        state.confirm_retained_deletion(id, &instance, consent.clone())
    );
    assert!(a.is_ok() || b.is_ok());
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    assert!(state.save_review(local_start_intent(&op)).is_err());
    assert!(state.prepare_environment_ssh(id, &instance).await.is_err());
    assert!(state.prepare_deletion_review(id, &instance).await.is_err());
    let running =
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap();
    assert_eq!(running["deletionAttempt"]["phase"], "running");
    state.clear_history(id, true).unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path.clone());
    let id = connect(&state, &f).await;
    let completed =
        serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap()).unwrap();
    assert_eq!(completed["deletionAttempt"]["phase"], "deleted");
    assert!(completed["deletionAttempt"]["retiredAt"].as_u64().unwrap() > 0);
    assert_eq!(completed["canonicalYaml"], before["canonicalYaml"]);
    assert_eq!(completed["provisioned"], before["provisioned"]);
    assert_eq!(
        serde_json::to_value(
            state
                .confirm_retained_deletion(id, &instance, consent)
                .await
                .unwrap()
        )
        .unwrap()["deletionAttempt"]["phase"],
        "deleted"
    );
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    assert!(state.save_review(local_start_intent(&op)).is_ok());
    drop(state);
    let offline = DirectProxmox::with_journal(path);
    assert_eq!(
        serde_json::to_value(offline.list_environments().unwrap()).unwrap()[0]["deletionAttempt"]
            ["phase"],
        "deleted"
    );
}
