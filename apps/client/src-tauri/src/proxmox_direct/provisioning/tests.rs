use super::super::{tests::fixture_with_routes, Provider};
use super::*;
use serde_json::json;
use std::{collections::HashMap, sync::atomic::Ordering, time::Duration};

pub(super) fn routes(
    storage: serde_json::Value,
    network: serde_json::Value,
) -> HashMap<String, String> {
    [
        ("/api2/json/version",json!({"version":"9.2.2"})),
        ("/api2/json/nodes",json!([{"node":"pve","status":"online"}])),
        ("/api2/json/cluster/resources?type=vm",json!([
            {"node":"pve","vmid":101,"type":"qemu","template":1,"status":"stopped","name":"Debian template"},
            {"node":"pve","vmid":102,"type":"lxc","template":1,"status":"stopped"},
            {"node":"other","vmid":103,"type":"qemu","template":1,"status":"stopped"}
        ])),
        ("/api2/json/nodes/pve/storage",storage),
        ("/api2/json/nodes/pve/network",network),
    ].into_iter().map(|(path,data)| (path.into(), json!({"data":data}).to_string())).collect()
}
pub(super) fn install(client: &DirectProxmox, endpoint: &str, ca: &str) {
    let mut session = client.session.lock().unwrap();
    session.generation = 7;
    session.provider =
        Some(Provider::new(endpoint, "reader@pve!mobile", "fixture-secret", ca).unwrap());
}

#[tokio::test]
async fn closed_connection_discards_late_creation_resources() {
    let f = fixture_with_routes(
        "200 OK",
        routes(json!([]), json!([])),
        Duration::from_millis(25),
    )
    .await;
    let state = std::sync::Arc::new(DirectProxmox::default());
    install(&state, &f.endpoint, &f.ca);
    let pending = state.clone();
    let read = tokio::spawn(async move { pending.creation_resources(7, "pve").await });
    tokio::time::timeout(Duration::from_secs(2), async {
        while f.calls.load(Ordering::SeqCst) < 4 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    state.begin().unwrap();
    assert!(read.await.unwrap().is_err());
}

#[tokio::test]
async fn lists_node_scoped_qemu_templates_active_image_stores_and_bridges() {
    let f=fixture_with_routes("200 OK",routes(json!([
        {"storage":"local-lvm","active":1,"enabled":true,"content":"images,rootdir","avail":10737418240_u64,"privateExtra":"fixture-secret"},
        {"storage":"iso","active":1,"enabled":1,"content":"iso"},
        {"storage":"offline","active":0,"enabled":1,"content":"images"},
        {"storage":"unknown","content":"images"}
    ]),json!([
        {"iface":"vmbr0","type":"bridge","active":1,"address":"private-extra"},
        {"iface":"eth0","type":"eth","active":1},
        {"iface":"vmbr1","type":"OVSBridge","active":false},
        {"iface":"labnet","type":"vnet","active":true}
    ])),Duration::ZERO).await;
    let state = DirectProxmox::default();
    install(&state, &f.endpoint, &f.ca);
    let result = state.creation_resources(7, "pve").await.unwrap();
    assert_eq!(result.templates.len(), 1);
    assert_eq!(result.templates[0].vmid, 101);
    assert_eq!(result.storages.len(), 1);
    assert_eq!(result.storages[0].storage, "local-lvm");
    assert_eq!(
        result
            .networks
            .iter()
            .map(|n| n.iface.as_str())
            .collect::<Vec<_>>(),
        ["labnet", "vmbr0"]
    );
    assert_eq!(
        result
            .excluded_networks
            .iter()
            .map(|n| (n.iface.as_str(), n.kind.as_str(), n.active))
            .collect::<Vec<_>>(),
        [("eth0", "eth", true), ("vmbr1", "OVSBridge", false)]
    );
    let serialized = serde_json::to_string(&result).unwrap();
    assert!(!serialized.contains("private-extra"));
    assert!(!serialized.contains("fixture-secret"));
    assert_eq!(
        *f.paths.lock().unwrap(),
        [
            "/api2/json/version",
            "/api2/json/nodes",
            "/api2/json/cluster/resources?type=vm",
            "/api2/json/nodes/pve/storage",
            "/api2/json/nodes/pve/network"
        ]
    );
}

#[tokio::test]
async fn rejects_duplicate_unsafe_and_malformed_provider_metadata() {
    for (storage, network) in [
        (
            json!([{"storage":"../escape","content":"images"}]),
            json!([]),
        ),
        (
            json!([{"storage":"duplicate","content":"images"},{"storage":"duplicate","content":"iso"}]),
            json!([]),
        ),
        (
            json!([]),
            json!([{"iface":"vmbr0","type":"bridge","active":2}]),
        ),
        (
            json!([]),
            json!([{"iface":"vmbr0","type":"bridge"},{"iface":"vmbr0","type":"bridge"}]),
        ),
    ] {
        let f = fixture_with_routes("200 OK", routes(storage, network), Duration::ZERO).await;
        let state = DirectProxmox::default();
        install(&state, &f.endpoint, &f.ca);
        assert!(state.creation_resources(7, "pve").await.is_err());
    }
}

#[tokio::test]
async fn missing_node_stale_connection_and_permissions_never_become_empty_success() {
    let f = fixture_with_routes("200 OK", routes(json!([]), json!([])), Duration::ZERO).await;
    let state = DirectProxmox::default();
    install(&state, &f.endpoint, &f.ca);
    assert!(state.creation_resources(6, "pve").await.is_err());
    assert!(state.creation_resources(7, "../escape").await.is_err());
    assert_eq!(f.calls.load(Ordering::SeqCst), 0);
    assert!(state.creation_resources(7, "missing").await.is_err());
    assert_eq!(f.calls.load(Ordering::SeqCst), 3);
    let empty = state.creation_resources(7, "pve").await.unwrap();
    assert!(empty.storages.is_empty());
    assert!(empty.networks.is_empty() && empty.excluded_networks.is_empty());
    let denied = fixture_with_routes(
        "403 Forbidden",
        routes(json!([]), json!([])),
        Duration::ZERO,
    )
    .await;
    install(&state, &denied.endpoint, &denied.ca);
    assert!(state.creation_resources(7, "pve").await.is_err());
}

#[test]
fn access_vlan_requires_supported_aware_bridge_and_bounded_allowed_membership() {
    for (kind, aware, vids, tag, accepted) in [
        ("bridge", true, None, 42, true),
        ("bridge", true, None, 1, false),
        ("bridge", true, Some("1 42 100-200"), 1, true),
        ("bridge", true, Some("1 42 100-200"), 150, true),
        ("bridge", true, Some("1 42 100-200"), 43, false),
        ("bridge", false, Some("42"), 42, false),
        ("OVSBridge", true, Some("42"), 42, false),
        ("vnet", true, Some("42"), 42, false),
        ("bridge", true, Some("42 private-field"), 42, false),
        ("bridge", true, Some("42 200-100"), 42, false),
        ("bridge", true, Some("42 0-4094"), 42, false),
        ("bridge", true, Some("042"), 42, false),
        ("bridge", true, Some("1-4094"), 4094, true),
        ("bridge", true, Some("1-4094"), 0, false),
        ("bridge", true, Some("1-4094"), 4095, false),
    ] {
        let network: Network = serde_json::from_value(serde_json::json!({"iface":"vmbr0","type":kind,"active":1,"bridge_vlan_aware":aware,"bridge_vids":vids})).unwrap();
        assert_eq!(network.supports_access_vlan(Some(tag)), accepted);
        assert!(network.supports_access_vlan(None));
    }
    for vids in ["1 ".repeat(257), "1".repeat(4097)] {
        let network: Network = serde_json::from_value(serde_json::json!({"iface":"vmbr0","type":"bridge","active":1,"bridge_vlan_aware":1,"bridge_vids":vids})).unwrap();
        assert!(!network.supports_access_vlan(Some(1)));
    }
}
