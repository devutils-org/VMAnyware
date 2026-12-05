use super::super::tests::fixture;
use super::*;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn closed_connection_discards_late_snapshot_response() {
    let f = super::super::tests::fixture_with_delay(
        "200 OK",
        Some("{\"data\":[]}".into()),
        std::time::Duration::from_millis(100),
    )
    .await;
    let client = std::sync::Arc::new(DirectProxmox::default());
    {
        let mut s = client.session.lock().unwrap();
        s.generation = 7;
        s.provider =
            Some(Provider::new(&f.endpoint, "reader@pve!mobile", "fixture-secret", &f.ca).unwrap());
    }
    let pending = client.clone();
    let read = tokio::spawn(async move { pending.snapshots(7, &target("qemu", 201)).await });
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while f.calls.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    client.begin().unwrap();
    assert!(read.await.unwrap().is_err());
    assert_eq!(f.calls.load(Ordering::SeqCst), 1);
}

fn target(kind: &str, vmid: u32) -> Target {
    serde_json::from_value(serde_json::json!({"node":"pve","vmid":vmid,"type":kind})).unwrap()
}

#[test]
fn creation_request_rejects_reserved_unsafe_and_oversized_inputs() {
    let request = |name: &str, description: String| SnapshotRequest {
        name: name.into(),
        description,
    };
    for name in [
        "", "a", "current", "vzdump", "../work", "1work", "a b", "a/b",
    ] {
        assert!(!request(name, String::new()).valid());
    }
    assert!(!request(&"a".repeat(41), String::new()).valid());
    assert!(!request("valid-work", "x".repeat(4097)).valid());
    assert!(!request("valid-work", "nul\0".into()).valid());
    assert!(request("valid_work-2", "Description\nwith\ttabs".into()).valid());
}

#[tokio::test]
async fn lists_exact_qemu_and_lxc_routes_without_live_pseudo_snapshot() {
    let f = fixture("200 OK", Some(serde_json::json!({"data":[
        {"name":"current"},
        {"name":"work","description":"Before work","snaptime":1700000000,"vmstate":0,"parent":"base","snapstate":"prepare"},
        {"name":"base","vmstate":true}
    ]}).to_string())).await;
    let provider =
        Provider::new(&f.endpoint, "reader@pve!mobile", "fixture-secret", &f.ca).unwrap();
    let client = DirectProxmox::default();
    {
        let mut s = client.session.lock().unwrap();
        s.generation = 7;
        s.provider = Some(provider);
    }
    for (kind, vmid) in [("qemu", 201), ("lxc", 301)] {
        let rows = client.snapshots(7, &target(kind, vmid)).await.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "base");
        assert_eq!(rows[0].includes_ram, Some(true));
        assert_eq!(rows[1].provider_state.as_deref(), Some("prepare"));
        assert_eq!(rows[1].includes_ram, Some(false));
    }
    assert_eq!(
        *f.paths.lock().unwrap(),
        [
            "/api2/json/nodes/pve/qemu/201/snapshot",
            "/api2/json/nodes/pve/lxc/301/snapshot"
        ]
    );
    assert!(client.snapshots(6, &target("qemu", 201)).await.is_err());
    assert!(client.snapshots(7, &target("qemu", 1)).await.is_err());
    assert_eq!(f.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn rejects_duplicate_names_invalid_flags_and_untrusted_metadata() {
    for data in [
        serde_json::json!([{"name":"duplicate"},{"name":"duplicate"}]),
        serde_json::json!([{"name":"../unsafe"}]),
        serde_json::json!([{"name":"base","vmstate":2}]),
        serde_json::json!([{"name":"base","parent":"current"}]),
        serde_json::json!([{"name":"base","snapstate":"\n"}]),
        serde_json::json!([{"name":"base","description":"x".repeat(65537)}]),
    ] {
        let f = fixture("200 OK", Some(serde_json::json!({"data":data}).to_string())).await;
        let p = Provider::new(&f.endpoint, "reader@pve!mobile", "fixture-secret", &f.ca).unwrap();
        let error = p.snapshots(&target("qemu", 201)).await.err().unwrap();
        assert!(!error.contains("fixture-secret"));
    }
}

#[tokio::test]
async fn empty_list_is_not_an_error_and_permission_errors_do_not_become_empty() {
    for (status, success) in [("200 OK", true), ("403 Forbidden", false)] {
        let f = fixture(status, Some("{\"data\":[]}".into())).await;
        let p = Provider::new(&f.endpoint, "reader@pve!mobile", "fixture-secret", &f.ca).unwrap();
        let result = p.snapshots(&target("lxc", 301)).await;
        if success {
            assert!(result.unwrap().is_empty());
        } else {
            assert!(result.is_err());
        }
    }
}
