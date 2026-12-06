//! API-visible volume references; adapted from the existing server deletion scope.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn volume_id(value: &str) -> Option<&str> {
    let (storage, name) = value.split_once(':')?;
    (!storage.is_empty()
        && storage.len() <= 64
        && storage.as_bytes()[0].is_ascii_alphabetic()
        && storage
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        && value.len() <= 256
        && !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
        && name
            .split('/')
            .all(|part| !part.is_empty() && !matches!(part, "." | "..")))
    .then_some(storage)
}
fn drive_key(key: &str) -> bool {
    [
        "ide", "scsi", "sata", "virtio", "unused", "efidisk", "tpmstate",
    ]
    .iter()
    .any(|prefix| {
        key.strip_prefix(prefix)
            .is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
    }) || key == "vmstate"
}
fn supported_drive_key(key: &str) -> bool {
    if key == "vmstate" {
        return true;
    }
    [
        ("ide", 4),
        ("scsi", 31),
        ("sata", 6),
        ("virtio", 16),
        ("unused", 256),
        ("efidisk", 1),
        ("tpmstate", 1),
    ]
    .iter()
    .any(|(prefix, limit)| {
        key.strip_prefix(prefix).is_some_and(|index| {
            index
                .parse::<usize>()
                .is_ok_and(|number| number < *limit && number.to_string() == index)
        })
    })
}

pub(super) fn references(
    value: &Value,
    source: &str,
    volumes: &mut BTreeMap<String, BTreeSet<String>>,
    media: &mut BTreeSet<String>,
) -> bool {
    let Some(config) = value.as_object() else {
        return false;
    };
    let mut complete = true;
    for (key, value) in config.iter().filter(|(key, _)| drive_key(key)) {
        if !supported_drive_key(key) {
            complete = false;
            continue;
        }
        let Some(raw) = value
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 8192 && !s.chars().any(char::is_control))
        else {
            complete = false;
            continue;
        };
        let mut fields = raw.split(',');
        let first = fields.next().unwrap_or("");
        let volume = first.strip_prefix("file=").unwrap_or(first);
        let mut options = BTreeMap::new();
        let valid = fields.all(|field| {
            field.split_once('=').is_some_and(|(key, value)| {
                !key.is_empty()
                    && !value.is_empty()
                    && key != "file"
                    && options.insert(key, value).is_none()
            })
        });
        if !valid {
            complete = false;
            continue;
        }
        if options.get("media") == Some(&"cdrom") && matches!(volume, "none" | "cdrom") {
            continue;
        }
        if volume_id(volume).is_none() {
            complete = false;
            continue;
        }
        let filename = volume.rsplit([':', '/']).next().unwrap_or("");
        let stem = filename
            .strip_suffix(".raw")
            .or_else(|| filename.strip_suffix(".qcow2"))
            .or_else(|| filename.strip_suffix(".vmdk"))
            .unwrap_or(filename);
        let cloudinit = stem == "cloudinit"
            || stem
                .strip_prefix("vm-")
                .and_then(|name| name.strip_suffix("-cloudinit"))
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()));
        if options.get("media") == Some(&"cdrom") && !cloudinit {
            media.insert(volume.into());
        } else {
            volumes
                .entry(volume.into())
                .or_default()
                .insert(format!("{source}:{key}"));
        }
    }
    complete
}
pub(super) fn fleecing_references(
    value: &Value,
    volumes: &mut BTreeMap<String, BTreeSet<String>>,
) -> bool {
    let Some(sections) = value.get("special-sections") else {
        return true;
    };
    let Some(sections) = sections.as_object() else {
        return false;
    };
    if sections.iter().any(|(name, value)| {
        !matches!(name.as_str(), "cloudinit" | "fleecing") || !value.is_object()
    }) {
        return false;
    }
    let Some(fleecing) = sections.get("fleecing") else {
        return true;
    };
    let fleecing = fleecing.as_object().unwrap();
    if fleecing.keys().any(|key| key != "fleecing-images") {
        return false;
    }
    let Some(images) = fleecing.get("fleecing-images") else {
        return true;
    };
    let Some(images) = images
        .as_str()
        .filter(|value| value.len() <= 65536 && !value.chars().any(char::is_control))
    else {
        return false;
    };
    if images.is_empty() {
        return true;
    }
    for image in images.split(',').map(str::trim) {
        if volume_id(image).is_none() {
            return false;
        }
        volumes
            .entry(image.into())
            .or_default()
            .insert("live:special/fleecing".into());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deletion_volume_parser_separates_cloudinit_media_and_rejects_host_paths_or_ambiguous_options(
    ) {
        let value = serde_json::json!({"scsi0":"store:vm-401-disk-0,size=40G","unused0":"store:vm-401-disk-1","ide2":"store:vm-401-cloudinit,media=cdrom","ide0":"local:iso/debian.iso,media=cdrom"});
        let mut volumes = BTreeMap::new();
        let mut media = BTreeSet::new();
        assert!(references(&value, "live", &mut volumes, &mut media));
        assert_eq!(volumes.len(), 3);
        assert!(media.contains("local:iso/debian.iso"));
        for value in [
            serde_json::json!({"scsi0":"/dev/private-path"}),
            serde_json::json!({"scsi0":"store:../private"}),
            serde_json::json!({"scsi0":"store:disk,size=4G,size=8G"}),
            serde_json::json!({"scsi31":"store:disk"}),
            serde_json::json!({"unused01":"store:disk"}),
        ] {
            assert!(!references(
                &value,
                "live",
                &mut BTreeMap::new(),
                &mut BTreeSet::new()
            ));
        }
    }
    #[test]
    fn deletion_fleecing_parser_keeps_explicit_scope_and_rejects_unknown_or_unsafe_special_sections(
    ) {
        let value = serde_json::json!({"special-sections":{"cloudinit":{"private":"not returned"},"fleecing":{"fleecing-images":"store:vm-401-fleece"}}});
        let mut volumes = BTreeMap::new();
        assert!(fleecing_references(&value, &mut volumes));
        assert!(volumes["store:vm-401-fleece"].contains("live:special/fleecing"));
        for value in [
            serde_json::json!({"special-sections":{"unknown":{}}}),
            serde_json::json!({"special-sections":{"fleecing":{"fleecing-images":"/private/path"}}}),
            serde_json::json!({"special-sections":{"fleecing":{"other":"store:disk"}}}),
        ] {
            assert!(!fleecing_references(&value, &mut BTreeMap::new()));
        }
    }
}
