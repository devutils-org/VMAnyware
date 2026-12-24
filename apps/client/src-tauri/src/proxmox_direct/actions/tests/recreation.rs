use super::*;

#[tokio::test]
async fn recreation_lineage_rejects_rehashed_foreign_source_in_transactions_and_persisted_history()
{
    use sha2::{Digest, Sha256};
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    let (id, parent, instance) = retired_lineage_source(&state, &f, false).await;
    let request = parent.creation.as_ref().unwrap().mapping();
    let plan = serde_json::to_value(
        state
            .recreation_plan(id, &instance, request.clone())
            .await
            .unwrap(),
    )
    .unwrap();
    let child = state
        .recreation_review(
            id,
            &instance,
            request,
            plan["planHash"].as_str().unwrap(),
            lineage_attestation(),
        )
        .await
        .unwrap();
    let file = path.join("journal.json");
    let original = fs::read(&file).unwrap();
    for case in 0..6 {
        fs::write(&file, &original).unwrap();
        let mut value = serde_json::to_value(child.creation.as_ref().unwrap()).unwrap();
        let source = &mut value["inputs"]["recreationSource"];
        match case {
            0 => source["operationId"] = serde_json::json!(uuid::Uuid::new_v4().to_string()),
            1 => source["target"]["vmid"] = serde_json::json!(999),
            2 => source["origin"] = serde_json::json!("incomplete_cleanup"),
            3 => source["retiredAt"] = serde_json::json!(source["retiredAt"].as_u64().unwrap() + 1),
            4 => {
                source["instanceId"] = serde_json::json!(uuid::Uuid::new_v4().simple().to_string())
            }
            _ => source["deletionAttemptId"] = serde_json::json!(uuid::Uuid::new_v4().to_string()),
        }
        let mut forged: super::super::super::provisioning::plan::CreationReview =
            serde_json::from_value(value).unwrap();
        forged.plan_hash = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&forged.inputs).unwrap())
        );
        assert!(forged.valid());
        let mut changed = child.clone();
        changed.creation = Some(forged.clone());
        assert!(changed.validate());
        assert!(state
            .journal
            .edit(|ops| {
                *ops.iter_mut().find(|op| op.id == child.id).unwrap() = changed;
                Ok(())
            })
            .is_err());
        assert_eq!(fs::read(&file).unwrap(), original);
        let mut raw: serde_json::Value = serde_json::from_slice(&original).unwrap();
        let op = raw["operations"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|op| op["id"] == child.id)
            .unwrap();
        op["creation"] = serde_json::to_value(forged).unwrap();
        fs::write(&file, serde_json::to_vec(&raw).unwrap()).unwrap();
        assert!(DirectProxmox::with_journal(path.clone())
            .list_environments()
            .is_err());
    }
    fs::write(&file, &original).unwrap();
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn recreation_lineage_changed_retirement_invalidates_observed_plan_before_review() {
    let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    let (id, parent, instance) = retired_lineage_source(&state, &f, true).await;
    let request = parent.creation.as_ref().unwrap().mapping();
    let before = serde_json::to_value(
        state
            .recreation_plan(id, &instance, request.clone())
            .await
            .unwrap(),
    )
    .unwrap();
    state
        .journal
        .access(|saved| {
            let record = saved
                .environments
                .iter_mut()
                .find(|r| r.instance_id() == instance)
                .unwrap();
            let mut value = serde_json::to_value(&*record).unwrap();
            let at = value["deletionAttempt"]["retiredAt"].as_u64().unwrap() + 1;
            value["deletionAttempt"]["retiredAt"] = serde_json::json!(at);
            value["deletionAttempt"]["reconciliation"]["observedAt"] = serde_json::json!(at);
            *record = serde_json::from_value(value).unwrap();
            Ok(())
        })
        .unwrap();
    assert!(state
        .recreation_review(
            id,
            &instance,
            request.clone(),
            before["planHash"].as_str().unwrap(),
            lineage_attestation()
        )
        .await
        .is_err());
    let after = serde_json::to_value(
        state
            .recreation_plan(id, &instance, request.clone())
            .await
            .unwrap(),
    )
    .unwrap();
    assert_ne!(after["planHash"], before["planHash"]);
    let child = state
        .recreation_review(
            id,
            &instance,
            request,
            after["planHash"].as_str().unwrap(),
            lineage_attestation(),
        )
        .await
        .unwrap();
    assert!(!child.creation_confirmed);
    assert_eq!(f.posts.load(Ordering::SeqCst), 1);
    assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn deletion_reconciliation_preserves_failed_task_and_retires_completed_or_incomplete_sources_after_restart(
) {
    for incomplete in [false, true] {
        let f = fixture(Reply::Accepted, MachineKind::Qemu, Action::Create).await;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("actions");
        let state = DirectProxmox::with_journal(path.clone());
        let (id, op, instance, attempt) =
            failed_deletion_reconciliation_source(&state, &f, incomplete).await;
        let before = serde_json::to_value(state.list_environments().unwrap()).unwrap()[0].clone();
        f.deletion_fixture.lock().unwrap().remaining_volume = true;
        assert!(state
            .reconcile_retained_deletion(id, &instance, &attempt, false)
            .await
            .is_err());
        assert!(state
            .reconcile_retained_deletion(id, &instance, "wrong", true)
            .await
            .is_err());
        assert!(state
            .reconcile_retained_deletion(id + 1, &instance, &attempt, true)
            .await
            .is_err());
        assert!(state
            .reconcile_retained_deletion(id, &instance, &attempt, true)
            .await
            .is_err());
        state.clear_history(id, true).unwrap();
        drop(state);
        let file = path.join("journal.json");
        let mut legacy: serde_json::Value =
            serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        legacy["schema"] = serde_json::json!(5);
        fs::write(&file, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let state = DirectProxmox::with_journal(path.clone());
        let id = connect(&state, &f).await;
        f.deletion_fixture.lock().unwrap().remaining_volume = false;
        let retired = serde_json::to_value(
            state
                .reconcile_retained_deletion(id, &instance, &attempt, true)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(retired["deletionAttempt"]["phase"], "deleted");
        let proof = &retired["deletionAttempt"]["reconciliation"];
        assert_eq!(proof["priorPhase"], "failed");
        assert_eq!(proof["taskOutcome"], "failed");
        assert_eq!(proof["confirmed"], true);
        assert_eq!(proof["observedAt"], retired["deletionAttempt"]["retiredAt"]);
        assert_eq!(retired["canonicalYaml"], before["canonicalYaml"]);
        assert_eq!(retired["provisioned"], before["provisioned"]);
        assert_eq!(retired["deletion"], before["deletion"]);
        let reads = f.deletion_fixture.lock().unwrap().task_reads;
        assert_eq!(
            serde_json::to_value(
                state
                    .reconcile_retained_deletion(id, &instance, &attempt, true)
                    .await
                    .unwrap()
            )
            .unwrap(),
            retired
        );
        assert_eq!(f.deletion_fixture.lock().unwrap().task_reads, reads);
        assert!(state.retained_recreation_source(id, &instance).is_ok());
        state.clear_history(id, true).unwrap();
        if incomplete {
            assert!(state.journal.read(&op.endpoint, &op.id).is_err());
        }
        assert_eq!(f.delete_requests.load(Ordering::SeqCst), 1);
        assert_eq!(f.posts.load(Ordering::SeqCst), 1);
        assert!(!fs::read_to_string(&file)
            .unwrap()
            .contains("fixture-secret"));
        drop(state);
        assert_eq!(
            serde_json::to_value(
                DirectProxmox::with_journal(path)
                    .list_environments()
                    .unwrap()
            )
            .unwrap()[0],
            retired
        );
    }
}
