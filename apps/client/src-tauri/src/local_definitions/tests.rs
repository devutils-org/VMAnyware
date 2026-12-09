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
        assert!(store.remove("kernel-lab", "bad", true).is_err());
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

#[test]
fn removal_matches_reviewed_record_and_preserves_other_definitions_after_restart() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("definitions");
    let store = LocalDefinitions::new(path.clone());
    let removed = store.save(YAML).unwrap();
    let kept = store.save(&YAML.replace("kernel-lab", "keep-lab")).unwrap();
    store.remove(&removed.name, &removed.hash, true).unwrap();
    let reopened = LocalDefinitions::new(path);
    let records = reopened.list().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].name, kept.name);
    assert_eq!(records[0].yaml, kept.yaml);
    assert_eq!(records[0].hash, kept.hash);
    assert!(reopened.definition(&removed.name, &removed.hash).is_err());
    assert!(reopened.definition(&kept.name, &kept.hash).is_ok());
    reopened.remove(&kept.name, &kept.hash, true).unwrap();
    assert!(reopened.list().unwrap().is_empty());
    assert_eq!(reopened.save(YAML).unwrap().hash, removed.hash);
}

#[test]
fn removal_refuses_missing_consent_stale_hash_wrong_name_and_contention() {
    let temp = tempfile::tempdir().unwrap();
    let store = LocalDefinitions::new(temp.path().join("definitions"));
    let saved = store.save(YAML).unwrap();
    let path = store.directory.join("catalog.json");
    let bytes = fs::read(&path).unwrap();
    for (name, hash, confirmed) in [
        (saved.name.as_str(), saved.hash.as_str(), false),
        (saved.name.as_str(), "bad", true),
        ("../outside", saved.hash.as_str(), true),
    ] {
        assert!(store.remove(name, hash, confirmed).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(store.directory.join("catalog.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert!(store.remove(&saved.name, &saved.hash, true).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    drop(lock);
    store.remove(&saved.name, &saved.hash, true).unwrap();
    let empty = fs::read(&path).unwrap();
    assert!(store.remove(&saved.name, &saved.hash, true).is_err());
    assert_eq!(fs::read(&path).unwrap(), empty);
}
