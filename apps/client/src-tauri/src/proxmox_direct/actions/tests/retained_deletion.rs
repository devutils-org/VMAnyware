use super::*;

#[tokio::test]
async fn retained_recreation_uses_original_definition_and_fresh_plan_identity_and_consent() {
    use super::super::super::provisioning::plan::TemplateAttestation;
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, original, instance, consent) = deletion_execution_review(&state, &f).await;
    let original_posts = f.posts.load(Ordering::SeqCst);
    assert!(state.retained_recreation_source(id, &instance).is_err());
    assert!(
        serde_json::to_value(state.list_environments().unwrap()).unwrap()[0]["recreation"]
            .is_null()
    );
    state
        .confirm_retained_deletion(id, &instance, consent)
        .await
        .unwrap();
    state.read_retained_deletion(id, &instance).await.unwrap();
    assert!(state.retained_recreation_source(id, &instance).is_err());
    state.read_retained_deletion(id, &instance).await.unwrap();
    state.clear_history(id, true).unwrap();
    drop(state);
    let state = DirectProxmox::with_journal(path);
    assert!(state.retained_recreation_source(id, &instance).is_err());
    let id = connect(&state, &f).await;
    assert!(state
        .retained_recreation_source(id, &"0".repeat(32))
        .is_err());
    let before = serde_json::to_value(state.list_environments().unwrap()).unwrap();
    let request = original.creation.as_ref().unwrap().mapping();
    assert_eq!(
        before[0]["recreation"],
        serde_json::to_value(&request).unwrap()
    );
    let (definition, _) = state.retained_recreation_source(id, &instance).unwrap();
    assert_eq!(
        definition.canonical_yaml().unwrap(),
        original.creation.as_ref().unwrap().canonical_yaml
    );
    let mut wrong = request.clone();
    wrong.definition_hash = "0".repeat(64);
    assert!(state
        .creation_plan(id, wrong, definition.clone())
        .await
        .is_err());
    f.deletion_fixture.lock().unwrap().refused_absence = true;
    assert!(state
        .creation_plan(id, request.clone(), definition.clone())
        .await
        .is_err());
    f.deletion_fixture.lock().unwrap().refused_absence = false;
    let plan = serde_json::to_value(
        state
            .creation_plan(id, request.clone(), definition.clone())
            .await
            .unwrap(),
    )
    .unwrap();
    let hash = plan["planHash"].as_str().unwrap();
    assert!(state
        .creation_review(
            id,
            request.clone(),
            definition.clone(),
            hash,
            TemplateAttestation {
                image_verified: false,
                default_user_password_locked: true,
                default_user_no_authorized_keys: true,
                guest_agent_prepared: Some(true),
            }
        )
        .await
        .is_err());
    assert!(state
        .creation_review(
            id,
            request.clone(),
            definition.clone(),
            &"0".repeat(64),
            TemplateAttestation {
                image_verified: true,
                default_user_password_locked: true,
                default_user_no_authorized_keys: true,
                guest_agent_prepared: Some(true),
            }
        )
        .await
        .is_err());
    let new = state
        .creation_review(
            id,
            request,
            definition,
            hash,
            TemplateAttestation {
                image_verified: true,
                default_user_password_locked: true,
                default_user_no_authorized_keys: true,
                guest_agent_prepared: Some(true),
            },
        )
        .await
        .unwrap();
    assert_ne!(new.id, original.id);
    assert_ne!(new.creation.as_ref().unwrap().instance_id, instance);
    assert_eq!(new.phase, Phase::Review);
    assert!(
        !new.creation_confirmed
            && new.upid.is_none()
            && new.workflow.is_none()
            && new.first_start.is_none()
            && new.provisioned.is_none()
    );
    assert_eq!(
        serde_json::to_value(state.list_environments().unwrap()).unwrap(),
        before
    );
    assert_eq!(f.posts.load(Ordering::SeqCst), original_posts);
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn retained_deletion_lost_or_wrong_task_requires_scoped_attachment_without_replay() {
    for wrong in [false, true] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
        {
            let mut mode = f.deletion_fixture.lock().unwrap();
            mode.lost_reply = !wrong;
            mode.wrong_task = wrong;
        }
        let unknown = serde_json::to_value(
            state
                .confirm_retained_deletion(id, &instance, consent.clone())
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(unknown["deletionAttempt"]["phase"], "uncertain");
        assert!(unknown["deletionAttempt"]["upid"].is_null());
        let attempt = unknown["deletionAttempt"]["id"].as_str().unwrap();
        state
            .confirm_retained_deletion(id, &instance, consent)
            .await
            .unwrap();
        assert!(state
            .attach_retained_deletion(id, &instance, attempt, f.delete_upid.clone(), false)
            .await
            .is_err());
        assert!(state
            .attach_retained_deletion(
                id,
                &instance,
                attempt,
                f.delete_upid.replace(":401:", ":777:"),
                true
            )
            .await
            .is_err());
        let mut fields: Vec<_> = f.delete_upid.split(':').map(str::to_string).collect();
        fields[4] = format!("{:08X}", now() + 1000);
        assert!(state
            .attach_retained_deletion(id, &instance, attempt, fields.join(":"), true)
            .await
            .is_err());
        state
            .attach_retained_deletion(id, &instance, attempt, f.delete_upid.clone(), true)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap()["deletionAttempt"]["phase"],
            "deleted"
        );
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn retained_deletion_task_ok_does_not_hide_volumes_ownership_changes_or_absence_failures() {
    for case in 0..4 {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let state = DirectProxmox::with_journal(dir.path().join("actions"));
        let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
        state
            .confirm_retained_deletion(id, &instance, consent)
            .await
            .unwrap();
        {
            let mut mode = f.deletion_fixture.lock().unwrap();
            match case {
                0 => mode.remaining_volume = true,
                1 => mode.missing_preserved = true,
                2 => mode.denied_visibility = true,
                _ => mode.refused_absence = true,
            }
        }
        state.read_retained_deletion(id, &instance).await.unwrap();
        let unknown =
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(unknown["deletionAttempt"]["phase"], "uncertain");
        assert!(unknown["deletionAttempt"]["retiredAt"].is_null());
        {
            let mut mode = f.deletion_fixture.lock().unwrap();
            mode.remaining_volume = false;
            mode.missing_preserved = false;
            mode.denied_visibility = false;
            mode.refused_absence = false;
        }
        let deleted =
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(deleted["deletionAttempt"]["phase"], "deleted");
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn retained_deletion_refuses_missing_consent_permissions_expired_or_changed_scope_before_dispatch(
) {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
    for kind in 0..4 {
        let mut invalid = consent.clone();
        match kind {
            0 => invalid.confirmed = false,
            1 => invalid.data_loss_accepted = false,
            2 => invalid.external_race_accepted = false,
            _ => invalid.typed_vmid = 999,
        }
        assert!(state
            .confirm_retained_deletion(id, &instance, invalid)
            .await
            .is_err());
    }
    f.deletion_fixture.lock().unwrap().denied_mutation = true;
    assert!(state
        .confirm_retained_deletion(id, &instance, consent.clone())
        .await
        .is_err());
    {
        let mut mode = f.deletion_fixture.lock().unwrap();
        mode.denied_mutation = false;
        mode.denied_visibility = true;
    }
    assert!(state
        .confirm_retained_deletion(id, &instance, consent.clone())
        .await
        .is_err());
    f.deletion_fixture.lock().unwrap().denied_visibility = false;
    f.changed.store(true, Ordering::SeqCst);
    assert!(state
        .confirm_retained_deletion(id, &instance, consent.clone())
        .await
        .is_err());
    f.changed.store(false, Ordering::SeqCst);
    state
        .journal
        .access(|saved| {
            let record = &mut saved.environments[0];
            let mut review = serde_json::to_value(record.deletion.as_ref().unwrap()).unwrap();
            review["observedAt"] = serde_json::json!(now() - 121);
            review["expiresAt"] = serde_json::json!(now() - 1);
            record.deletion = Some(serde_json::from_value(review).unwrap());
            Ok(())
        })
        .unwrap();
    assert!(state
        .confirm_retained_deletion(id, &instance, consent)
        .await
        .is_err());
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 0);
    assert!(
        serde_json::to_value(state.list_environments().unwrap()).unwrap()[0]["deletionAttempt"]
            .is_null()
    );
}

#[tokio::test]
async fn retained_deletion_interrupted_marker_and_failed_task_never_retry_or_erase_definition() {
    for interrupted in [true, false] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, _, instance, consent) = deletion_execution_review(&state, &f).await;
        if interrupted {
            state.journal.access(|saved|{let record=&mut saved.environments[0];record.deletion_attempt=Some(serde_json::from_value(serde_json::json!({"id":uuid::Uuid::new_v4().to_string(),"review":record.deletion,"consent":consent,"phase":"submitting","submittedAt":now(),"upid":null,"retiredAt":null,"check":null,"note":"Interrupted before request"})).unwrap());Ok(())}).unwrap();
        } else {
            f.deletion_fixture.lock().unwrap().failed_task = true;
            state
                .confirm_retained_deletion(id, &instance, consent.clone())
                .await
                .unwrap();
        }
        drop(state);
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        state
            .confirm_retained_deletion(id, &instance, consent)
            .await
            .unwrap();
        state.read_retained_deletion(id, &instance).await.unwrap();
        let saved =
            serde_json::to_value(state.read_retained_deletion(id, &instance).await.unwrap())
                .unwrap();
        assert_eq!(
            saved["deletionAttempt"]["phase"],
            if interrupted { "uncertain" } else { "failed" }
        );
        assert!(saved["canonicalYaml"]
            .as_str()
            .unwrap()
            .contains("kernel-lab"));
        assert!(!fs::read_to_string(path.join("journal.json"))
            .unwrap()
            .contains("fixture-secret"));
        assert_eq!(
            f.delete_requests.load(Ordering::SeqCst),
            usize::from(!interrupted)
        );
    }
}

#[tokio::test]
async fn deletion_review_is_get_only_complete_scope_and_survives_history_clear_schema_two_and_restart(
) {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, _, instance) = retained_environment(&state, &f).await;
    f.env_stopped.store(true, Ordering::SeqCst);
    deletion_case(&f, DeletionCase::Normal);
    let before = serde_json::to_value(state.list_environments().unwrap()).unwrap()[0].clone();
    let reviewed =
        serde_json::to_value(state.prepare_deletion_review(id, &instance).await.unwrap()).unwrap();
    let review = &reviewed["deletion"];
    let scope = &review["scope"];
    assert_eq!(review["executionEnabled"], false);
    assert_eq!(scope["volumes"].as_array().unwrap().len(), 5);
    assert_eq!(scope["snapshots"], serde_json::json!(["before-work"]));
    assert_eq!(
        scope["preservedMedia"],
        serde_json::json!(["local:iso/debian.iso"])
    );
    assert!(scope["preservedOwnedVolumes"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!("local-lvm:vm-401-disk-orphan")));
    assert!(scope["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["ownerVerified"] == true));
    assert!(scope["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["effect"] == "fleecing_cleanup"));
    assert_eq!(scope["effects"]["purgeJobs"], false);
    assert_eq!(scope["effects"]["destroyUnreferencedDisks"], false);
    assert_eq!(scope["fingerprint"].as_str().unwrap().len(), 64);
    assert_eq!(reviewed["canonicalYaml"], before["canonicalYaml"]);
    assert_eq!(reviewed["provisioned"], before["provisioned"]);
    assert!(!serde_json::to_string(&reviewed)
        .unwrap()
        .contains("fixture-secret"));
    let second =
        serde_json::to_value(state.prepare_deletion_review(id, &instance).await.unwrap()).unwrap();
    assert_eq!(second["deletion"]["scope"], *scope);
    state.clear_history(id, true).unwrap();
    drop(state);
    let offline = DirectProxmox::with_journal(path.clone());
    assert_eq!(
        serde_json::to_value(offline.list_environments().unwrap()).unwrap()[0]["deletion"]["scope"],
        *scope
    );
    // Legacy completed records without origin/review fields migrate without loss.
    let file = path.join("journal.json");
    let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let record = old["environments"][0].as_object_mut().unwrap();
    record.remove("deletion");
    record.remove("origin");
    for schema in [2, 4, 5, 6, 7, 8] {
        old["schema"] = serde_json::json!(schema);
        fs::write(&file, serde_json::to_vec(&old).unwrap()).unwrap();
        let rows = serde_json::to_value(offline.list_environments().unwrap()).unwrap();
        assert_eq!(rows[0]["origin"], "provisioned");
        assert_eq!(rows[0]["provisioned"], before["provisioned"]);
        assert!(rows[0]["deletion"].is_null());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&file).unwrap()).unwrap()
                ["schema"],
            10
        );
    }
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.first_start_posts.load(Ordering::SeqCst), 1);
}
