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
        vlan_tag: None,
        disk_device: "scsi0".into(),
        guest_user: "debian".into(),
    }
}
fn config() -> Value {
    json!({"template":1,"agent":"enabled=1","digest":"a".repeat(40),"scsi0":"local-lvm:base-101-disk-0,size=4G","ide2":"local-lvm:vm-101-cloudinit,media=cdrom","privateField":"fixture-secret"})
}

fn attestation() -> TemplateAttestation {
    TemplateAttestation {
        image_verified: true,
        default_user_password_locked: true,
        default_user_no_authorized_keys: true,
        guest_agent_prepared: Some(true),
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

#[tokio::test]
async fn serial_console_plan_accepts_only_the_documented_virtual_socket_and_scrubs_host_paths() {
    for (key, value, accepted) in [
        ("serial0", json!("socket"), true),
        ("serial0", json!("/dev/ttyS0"), false),
        ("serial0", json!("socket,path=/dev/private-serial"), false),
        ("serial1", json!("socket"), false),
        ("serial00", json!("socket"), false),
        ("serial", json!("socket"), false),
        ("serial0", json!("socket "), false),
        ("serial0", json!(1), false),
        ("serial0", json!({"path":"/dev/private-serial"}), false),
    ] {
        let mut config = config();
        config[key] = value;
        config["vga"] = json!("serial0");
        let f = fixture_with_routes(
            "200 OK",
            responses(config, json!(201), 100 * 1024_u64.pow(3)),
            Duration::ZERO,
        )
        .await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        let result = state.creation_plan(7, request(), definition()).await;
        assert_eq!(result.is_ok(), accepted, "{key}");
        if let Err(error) = result {
            assert!(!error.contains("/dev/") && !error.contains("fixture-secret"));
        }
    }
}

#[tokio::test]
async fn guest_agent_preflight_accepts_documented_enabled_forms_and_refuses_disabled_or_ambiguous_values(
) {
    let mut cases = vec![
        (Some(json!(true)), true),
        (Some(json!(1)), true),
        (Some(json!("1")), true),
        (Some(json!("enabled=1")), true),
        (
            Some(json!(
                "1,freeze-fs=0,fstrim_cloned_disks=1,sync-time-on-resume=0,type=virtio"
            )),
            true,
        ),
        (
            Some(json!("type=isa,enabled=1,freeze-fs-on-backup=0")),
            true,
        ),
        (None, false),
        (Some(json!(null)), false),
        (Some(json!(false)), false),
        (Some(json!(0)), false),
        (Some(json!("0")), false),
        (Some(json!("enabled=0,type=virtio")), false),
        (Some(json!("type=virtio")), false),
        (Some(json!("1,enabled=0")), false),
        (Some(json!("1,freeze-fs=1,freeze-fs-on-backup=0")), false),
        (Some(json!("enabled=true")), false),
        (Some(json!("1,")), false),
        (Some(json!("1,freeze-fs=2")), false),
        (Some(json!("1,type=unknown")), false),
        (Some(json!("1,path=/dev/private-agent")), false),
        (Some(json!({"enabled":1})), false),
        (Some(json!(1.0)), false),
        (Some(json!(" enabled=1")), false),
    ];
    cases.push((Some(json!("1".repeat(257))), false));
    for (agent, accepted) in cases {
        let mut config = config();
        if let Some(value) = agent {
            config["agent"] = value;
        } else {
            config.as_object_mut().unwrap().remove("agent");
        }
        let f = fixture_with_routes(
            "200 OK",
            responses(config, json!(201), 100 * 1024_u64.pow(3)),
            Duration::ZERO,
        )
        .await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        let result = state.creation_plan(7, request(), definition()).await;
        assert_eq!(result.is_ok(), accepted);
        if let Err(error) = result {
            assert!(
                error.contains("QEMU Guest Agent")
                    && !error.contains("/dev/")
                    && !error.contains("fixture-secret")
            );
        }
    }
}
#[tokio::test]
async fn guest_agent_preflight_requires_fresh_image_confirmation_but_keeps_legacy_review_shape_valid(
) {
    let f = fixture_with_routes(
        "200 OK",
        responses(config(), json!(201), 100 * 1024_u64.pow(3)),
        Duration::ZERO,
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let state = DirectProxmox::with_journal(dir.path().join("actions"));
    install(&state, &f.endpoint, &f.ca);
    let plan = state
        .creation_plan(7, request(), definition())
        .await
        .unwrap();
    for prepared in [None, Some(false)] {
        let mut verification = attestation();
        verification.guest_agent_prepared = prepared;
        assert!(state
            .creation_review(7, request(), definition(), &plan.plan_hash, verification)
            .await
            .is_err());
    }
    let op = state
        .creation_review(7, request(), definition(), &plan.plan_hash, attestation())
        .await
        .unwrap();
    let mut legacy: CreationReview =
        serde_json::from_value(serde_json::to_value(&op).unwrap()["creation"].clone()).unwrap();
    legacy.attestation.guest_agent_prepared = None;
    assert!(legacy.valid());
    let calls = f.calls.load(Ordering::SeqCst);
    assert!(legacy.revalidate_clone(&state, 7).await.is_err());
    assert_eq!(f.calls.load(Ordering::SeqCst), calls);
    assert!(serde_json::to_value(&legacy).unwrap()["attestation"]["guestAgentPrepared"].is_null());
}

#[tokio::test]
async fn primary_network_preflight_accepts_supported_models_and_refuses_ambiguous_topology() {
    let mut cases = vec![(None, true)];
    for model in ["virtio", "e1000", "e1000e"] {
        cases.push((
            Some(json!(format!(
                "{model}=02:00:00:00:00:01,bridge=vmbr0,firewall=1"
            ))),
            true,
        ));
    }
    for raw in [
        "vmxnet3=02:00:00:00:00:01,bridge=vmbr0",
        "e1000=02:00:00:00:00:01,bridge=vmbr0,tag=42",
        "e1000e=02:00:00:00:00:01,bridge=vmbr0,mtu=1500",
        "virtio=02:00:00:00:00:01,bridge=vmbr0,trunks=1;2",
        "e1000=01:00:00:00:00:01,bridge=vmbr0",
        "e1000=02:00:00:00:00:01,bridge=vmbr0,bridge=vmbr1",
        "e1000=02:00:00:00:00:01,bridge=vmbr0,firewall=2",
        "e1000=02:00:00:00:00:01,bridge=vmbr0,path=/dev/private-network",
    ] {
        cases.push((Some(json!(raw)), false));
    }
    cases.push((Some(json!(null)), false));
    cases.push((Some(json!({"private":"fixture-secret"})), false));
    for (network, accepted) in cases {
        let mut config = config();
        if let Some(network) = network {
            config["net0"] = network;
        }
        let f = fixture_with_routes(
            "200 OK",
            responses(config, json!(201), 100 * 1024_u64.pow(3)),
            Duration::ZERO,
        )
        .await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        let result = state.creation_plan(7, request(), definition()).await;
        assert_eq!(result.is_ok(), accepted);
        if let Err(error) = result {
            assert!(!error.contains("/dev/") && !error.contains("fixture-secret"));
        }
    }
    for key in ["net1", "net00", "net", "ipconfig1", "ipconfig00"] {
        let mut config = config();
        config[key] = json!("private-network-metadata");
        let f = fixture_with_routes(
            "200 OK",
            responses(config, json!(201), 100 * 1024_u64.pow(3)),
            Duration::ZERO,
        )
        .await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        assert!(state
            .creation_plan(7, request(), definition())
            .await
            .is_err());
    }
}

#[tokio::test]
async fn access_vlan_plan_binds_tag_and_refuses_inherited_mismatch_or_bridge_membership() {
    for (source_tag, selected, aware, vids, accepted) in [
        (None, None, false, "2-4094", true),
        (None, Some(42), true, "2-4094", true),
        (Some(42), Some(42), true, "42", true),
        (Some(42), None, true, "42", false),
        (Some(42), Some(43), true, "42-43", false),
        (None, Some(42), false, "42", false),
        (None, Some(42), true, "43", false),
        (None, Some(0), true, "2-4094", false),
        (None, Some(4095), true, "2-4094", false),
    ] {
        let mut config = config();
        config["net0"] = json!(format!(
            "virtio=02:00:00:00:00:01,bridge=vmbr0{}",
            source_tag
                .map(|tag| format!(",tag={tag}"))
                .unwrap_or_default()
        ));
        let mut replies = responses(config, json!(201), 100 * 1024_u64.pow(3));
        replies.insert("/api2/json/nodes/pve/network".into(), json!({"data":[{"iface":"vmbr0","type":"bridge","active":1,"bridge_vlan_aware":aware,"bridge_vids":vids}]}).to_string());
        let f = fixture_with_routes("200 OK", replies, Duration::ZERO).await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        let mut request = request();
        request.vlan_tag = selected;
        let result = state.creation_plan(7, request, definition()).await;
        assert_eq!(result.is_ok(), accepted);
        if let Ok(plan) = result {
            assert_eq!(plan.inputs.request.vlan_tag, selected);
        }
    }
}

#[tokio::test]
async fn efi_plan_separates_auxiliary_variables_from_primary_disk_and_binds_firmware() {
    for (bios, raw, available, accepted) in [
        (
            "ovmf",
            "local-lvm:base-101-disk-2,efitype=4m,pre-enrolled-keys=1,size=4M",
            100 * 1024_u64.pow(3),
            true,
        ),
        (
            "ovmf",
            "local-lvm:base-101-disk-2,efitype=4m,pre-enrolled-keys=1,size=4M",
            40 * 1024_u64.pow(3),
            false,
        ),
        (
            "ovmf",
            "local-lvm:base-999-disk-2,efitype=4m",
            100 * 1024_u64.pow(3),
            false,
        ),
        (
            "seabios",
            "local-lvm:base-101-disk-2",
            100 * 1024_u64.pow(3),
            false,
        ),
        ("ovmf", "/dev/private-efi", 100 * 1024_u64.pow(3), false),
    ] {
        let mut config = config();
        config["bios"] = json!(bios);
        config["efidisk0"] = json!(raw);
        let f = fixture_with_routes(
            "200 OK",
            responses(config, json!(201), available),
            Duration::ZERO,
        )
        .await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        let result = state.creation_plan(7, request(), definition()).await;
        assert_eq!(result.is_ok(), accepted);
        if let Ok(plan) = result {
            let value = serde_json::to_value(plan).unwrap();
            assert_eq!(value["inputs"]["firmware"]["efiType"], "4m");
            assert_eq!(value["inputs"]["request"]["diskDevice"], "scsi0");
            assert_eq!(value["inputs"]["cloudInitDrive"], "ide2");
            assert!(!value.to_string().contains(raw));
        }
    }
}
