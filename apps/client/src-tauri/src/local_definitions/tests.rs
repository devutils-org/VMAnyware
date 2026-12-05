use super::*;

const YAML: &str = include_str!("../../../../../examples/kernel-lab.yaml");

#[test]
fn saves_canonical_definitions_across_restart_without_a_provider() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("definitions");
    let store = LocalDefinitions::new(path.clone());
    assert!(store.list().unwrap().is_empty());
    let saved = store.save(YAML).unwrap();
    assert_eq!(saved.name, "kernel-lab");
    assert_eq!(saved.hash, Definition::parse(YAML).unwrap().hash().unwrap());
    assert_eq!(saved.revision, 1);
    assert!(saved.created_at > 0);
    assert_eq!(
        store
            .definition(&saved.name, &saved.hash)
            .unwrap()
            .hash()
            .unwrap(),
        saved.hash
    );
    assert!(store.definition(&saved.name, &"b".repeat(64)).is_err());
    assert!(store.definition("../outside", &saved.hash).is_err());
    let restored = LocalDefinitions::new(path).list().unwrap();
    assert_eq!(restored[0].yaml, saved.yaml);
    assert_eq!(restored[0].hash, saved.hash);
}

#[test]
fn validation_and_duplicate_failures_preserve_saved_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let store = LocalDefinitions::new(temp.path().join("definitions"));
    store.save(YAML).unwrap();
    let path = store.directory.join("catalog.json");
    let bytes = fs::read(&path).unwrap();
    for bad in [
        YAML.to_string(),
        YAML.replace("cpu: 4", "cpu: 0"),
        "PRIVATE KEY fixture".into(),
        "unsupported: fixture-secret".into(),
    ] {
        assert!(store.save(&bad).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    let error = validate("unsupported: fixture-secret").unwrap_err();
    assert!(!error.contains("fixture-secret"));
}

#[test]
fn corrupted_hash_and_catalog_schema_fail_closed() {
    for corruption in ["hash", "schema"] {
        let temp = tempfile::tempdir().unwrap();
        let store = LocalDefinitions::new(temp.path().join("definitions"));
        store.save(YAML).unwrap();
        let path = store.directory.join("catalog.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        if corruption == "hash" {
            value["definitions"][0]["hash"] = serde_json::json!("bad");
        } else {
            value["schema"] = serde_json::json!(2);
        }
        let bytes = serde_json::to_vec(&value).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(store.list().is_err());
        assert!(store
            .save(&YAML.replace("kernel-lab", "another-lab"))
            .is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}

#[test]
fn lock_contention_refuses_save_and_unix_files_are_private() {
    let temp = tempfile::tempdir().unwrap();
    let store = LocalDefinitions::new(temp.path().join("definitions"));
    store.save(YAML).unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(store.directory.join("catalog.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert!(store
        .save(&YAML.replace("kernel-lab", "another-lab"))
        .is_err());
    drop(lock);
    assert_eq!(store.list().unwrap().len(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&store.directory).unwrap().permissions().mode() & 0o077,
            0
        );
        assert_eq!(
            fs::metadata(store.directory.join("catalog.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }
}
