use super::super::tests::{install, routes};
use super::*;
use crate::proxmox_direct::tests::fixture_with_routes;
use serde_json::json;
use std::{sync::atomic::Ordering, time::Duration};

fn definition() -> vmanyware_definition::Definition {
    vmanyware_definition::Definition::parse(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../examples/kernel-lab.yaml"
    )))
    .unwrap()
}
fn request() -> Request {
    Request {
        definition_name: "kernel-lab".into(),
        definition_hash: definition().hash().unwrap(),
        node: "pve".into(),
        template_vmid: 101,
        target_vmid: 201,
        storage: "local-lvm".into(),
        bridge: "vmbr0".into(),
        disk_device: "scsi0".into(),
        guest_user: "debian".into(),
    }
}
fn config() -> Value {
    json!({"template":1,"digest":"a".repeat(40),"scsi0":"local-lvm:base-101-disk-0,size=4G","ide2":"local-lvm:vm-101-cloudinit,media=cdrom","privateField":"fixture-secret"})
}

fn attestation() -> TemplateAttestation {
    TemplateAttestation {
        image_verified: true,
        default_user_password_locked: true,
        default_user_no_authorized_keys: true,
    }
}

#[tokio::test]
async fn retains_exact_creation_identity_without_dispatch_and_expires_after_restart() {
    let f = fixture_with_routes(
        "200 OK",
        responses(config(), json!(201), 100 * 1024_u64.pow(3)),
        Duration::ZERO,
    )
    .await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    install(&state, &f.endpoint, &f.ca);
    let plan = state
        .creation_plan(7, request(), definition())
        .await
        .unwrap();
    let op = state
        .creation_review(7, request(), definition(), &plan.plan_hash, attestation())
        .await
        .unwrap();
    let value = serde_json::to_value(&op).unwrap();
    assert_eq!(value["action"], "create");
    assert_eq!(value["phase"], "review");
    assert!(value["upid"].is_null());
    assert_eq!(
        value["creation"]["canonicalYaml"],
        definition().canonical_yaml().unwrap()
    );
    assert_eq!(
        value["creation"]["inputs"]["request"]["definitionHash"],
        definition().hash().unwrap()
    );
    assert_eq!(value["creation"]["instanceId"].as_str().unwrap().len(), 32);
    assert!(state
        .confirm_action(7, value["id"].as_str().unwrap(), true)
        .await
        .is_err());
    assert!(state
        .creation_review(7, request(), definition(), &plan.plan_hash, attestation())
        .await
        .is_err());
    assert!(!std::fs::read_to_string(path.join("journal.json"))
        .unwrap()
        .contains("fixture-secret"));
    drop(state);
    let restarted = DirectProxmox::with_journal(path.clone());
    install(&restarted, &f.endpoint, &f.ca);
    restarted
        .creation_review(7, request(), definition(), &plan.plan_hash, attestation())
        .await
        .unwrap();
    let journal: Value =
        serde_json::from_slice(&std::fs::read(path.join("journal.json")).unwrap()).unwrap();
    assert_eq!(journal["operations"][0]["phase"], "cancelled");
    assert_eq!(journal["operations"][1]["phase"], "review");
    assert_ne!(
        journal["operations"][0]["creation"]["instanceId"],
        journal["operations"][1]["creation"]["instanceId"]
    );
}

#[tokio::test]
async fn creation_review_requires_attestation_and_unchanged_plan_before_storage() {
    let f = fixture_with_routes(
        "200 OK",
        responses(config(), json!(201), 100 * 1024_u64.pow(3)),
        Duration::ZERO,
    )
    .await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("actions");
    let state = DirectProxmox::with_journal(path.clone());
    install(&state, &f.endpoint, &f.ca);
    let mut unverified = attestation();
    unverified.image_verified = false;
    assert!(state
        .creation_review(7, request(), definition(), "bad", unverified)
        .await
        .is_err());
    assert_eq!(f.calls.load(Ordering::SeqCst), 0);
    assert!(state
        .creation_review(7, request(), definition(), "bad", attestation())
        .await
        .is_err());
    assert!(!path.join("journal.json").exists());
}

#[tokio::test]
async fn retained_creation_excludes_same_cluster_vmid_on_another_node() {
    let f = fixture_with_routes(
        "200 OK",
        responses(config(), json!(201), 100 * 1024_u64.pow(3)),
        Duration::ZERO,
    )
    .await;
    let directory = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(directory.path().join("actions"));
    install(&state, &f.endpoint, &f.ca);
    let plan = state
        .creation_plan(7, request(), definition())
        .await
        .unwrap();
    let op = state
        .creation_review(7, request(), definition(), &plan.plan_hash, attestation())
        .await
        .unwrap();
    let mut other: CreationReview =
        serde_json::from_value(serde_json::to_value(op).unwrap()["creation"].clone()).unwrap();
    // Isolate the local conflict guard with another otherwise well-formed retained scope.
    other.inputs.request.node = "other".into();
    other.plan_hash = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&other.inputs).unwrap())
    );
    assert!(other.valid());
    assert!(state.retain_creation_review(7, other).is_err());
}
fn responses(config: Value, id: Value, avail: u64) -> std::collections::HashMap<String, String> {
    let mut routes = routes(
        json!([{"storage":"local-lvm","active":1,"enabled":1,"content":"images","avail":avail}]),
        json!([{"iface":"vmbr0","type":"bridge","active":1}]),
    );
    routes.insert(
        "/api2/json/nodes/pve/qemu/101/config?current=1".into(),
        json!({"data":config}).to_string(),
    );
    routes.insert(
        "/api2/json/cluster/nextid?vmid=201".into(),
        json!({"data":id}).to_string(),
    );
    routes
}

#[tokio::test]
async fn plans_exact_mapping_without_writes_or_private_template_fields() {
    for id in [json!(201), json!("201")] {
        let f = fixture_with_routes(
            "200 OK",
            responses(config(), id, 100 * 1024_u64.pow(3)),
            Duration::ZERO,
        )
        .await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        let plan = state
            .creation_plan(7, request(), definition())
            .await
            .unwrap();
        assert_eq!(plan.inputs.source_disk_bytes, 4 * 1024_u64.pow(3));
        assert_eq!(plan.inputs.cloud_init_drive, "ide2");
        assert_eq!(plan.inputs.request.target_vmid, 201);
        assert_eq!(plan.plan_hash.len(), 64);
        assert!(!plan.unverified.is_empty());
        assert!(!serde_json::to_string(&plan)
            .unwrap()
            .contains("fixture-secret"));
        assert_eq!(f.calls.load(Ordering::SeqCst), 7);
        assert_eq!(
            state
                .creation_plan(7, request(), definition())
                .await
                .unwrap()
                .plan_hash,
            plan.plan_hash
        );
    }
}

#[tokio::test]
async fn refuses_unsafe_template_disk_overrides_and_occupied_vmid() {
    for failure in [
        "lock",
        "not-template",
        "ram-override",
        "missing-cloudinit",
        "shrink",
        "duplicate-size",
        "host-disk",
        "vmid",
        "capacity",
    ] {
        let mut config = config();
        let mut id = json!(201);
        let mut avail = 100 * 1024_u64.pow(3);
        match failure {
            "lock" => config["lock"] = json!("backup"),
            "not-template" => config["template"] = json!(0),
            "ram-override" => config["cicustom"] = json!("user=local:snippets/custom.yaml"),
            "missing-cloudinit" => {
                config.as_object_mut().unwrap().remove("ide2");
            }
            "shrink" => config["scsi0"] = json!("local-lvm:base-101-disk-0,size=100G"),
            "duplicate-size" => {
                config["scsi0"] = json!("local-lvm:base-101-disk-0,size=4G,size=8G")
            }
            "host-disk" => config["scsi0"] = json!("/dev/sda,size=4G"),
            "vmid" => id = json!(202),
            "capacity" => avail = 1,
            _ => unreachable!(),
        }
        let f = fixture_with_routes("200 OK", responses(config, id, avail), Duration::ZERO).await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        assert!(
            state
                .creation_plan(7, request(), definition())
                .await
                .is_err(),
            "{failure}"
        );
    }
}

#[tokio::test]
async fn rejects_changed_definition_and_invalid_target_before_provider_reads() {
    let f = fixture_with_routes(
        "200 OK",
        responses(config(), json!(201), 100 * 1024_u64.pow(3)),
        Duration::ZERO,
    )
    .await;
    let state = DirectProxmox::default();
    install(&state, &f.endpoint, &f.ca);
    let mut changed = request();
    changed.definition_hash = "b".repeat(64);
    assert!(state.creation_plan(7, changed, definition()).await.is_err());
    let mut invalid = request();
    invalid.target_vmid = invalid.template_vmid;
    assert!(state.creation_plan(7, invalid, definition()).await.is_err());
    assert_eq!(f.calls.load(Ordering::SeqCst), 0);
}
