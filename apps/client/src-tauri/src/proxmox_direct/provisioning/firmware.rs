//! Stored OVMF variable-disk compatibility; never firmware or Secure Boot mutation.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const INVALID: &str = "Unsupported firmware configuration. Use standard x86_64 OVMF with one stored EFI variable disk, or SeaBIOS without an EFI disk. Custom firmware, TPM and host paths require separate support.";
const MAX_BYTES: u64 = 16 * 1024 * 1024;
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Firmware {
    efi_type: String,
    pre_enrolled_keys: bool,
    microsoft_certificate_marker: String,
}
impl Firmware {
    pub(super) fn valid(&self) -> bool {
        matches!(self.efi_type.as_str(), "2m" | "4m")
            && (!self.pre_enrolled_keys || self.efi_type == "4m")
            && matches!(
                self.microsoft_certificate_marker.as_str(),
                "2011" | "2023" | "2023k" | "2023w"
            )
    }
}
pub(super) fn volume(value: &str, vmid: u32, storage: Option<&str>, template: bool) -> bool {
    let Some((store, path)) = value.split_once(':') else {
        return false;
    };
    if value.len() > 256
        || !super::valid_id(store)
        || storage.is_some_and(|expected| store != expected)
        || path
            .split('/')
            .any(|part| part.is_empty() || matches!(part, "." | ".."))
        || !path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-/".contains(&byte))
    {
        return false;
    }
    let file = path.rsplit('/').next().unwrap_or("");
    let stem = [".raw", ".qcow2", ".vmdk"]
        .iter()
        .find_map(|suffix| file.strip_suffix(suffix))
        .unwrap_or(file);
    [format!("vm-{vmid}-disk-"), format!("base-{vmid}-disk-")]
        .iter()
        .enumerate()
        .any(|(index, prefix)| {
            (index == 0 || template)
                && stem.strip_prefix(prefix).is_some_and(|tail| {
                    tail.parse::<u32>()
                        .is_ok_and(|number| number.to_string() == tail)
                })
        })
}
pub(super) fn backing(config: &Map<String, Value>) -> Option<&str> {
    let first = config.get("efidisk0")?.as_str()?.split(',').next()?;
    Some(first.strip_prefix("file=").unwrap_or(first))
}
/// Validate identity-bearing configuration, not the contents of the variable store.
pub(super) fn inspect(
    config: &Map<String, Value>,
    vmid: u32,
    storage: Option<&str>,
    template: bool,
) -> Result<Option<Firmware>, &'static str> {
    if config
        .keys()
        .any(|key| (key.starts_with("efidisk") && key != "efidisk0") || key.starts_with("tpmstate"))
    {
        return Err(INVALID);
    }
    let bios = config
        .get("bios")
        .map(|value| value.as_str().ok_or(INVALID))
        .transpose()?
        .unwrap_or("seabios");
    match (bios, config.get("efidisk0")) {
        ("seabios", None) => return Ok(None),
        ("ovmf", Some(_)) => {}
        _ => return Err(INVALID),
    }
    if config
        .get("arch")
        .is_some_and(|value| value.as_str() != Some("x86_64"))
    {
        return Err(INVALID);
    }
    let raw = config["efidisk0"]
        .as_str()
        .filter(|value| !value.is_empty() && value.len() <= 1024)
        .ok_or(INVALID)?;
    let mut fields = raw.split(',');
    let first = fields.next().ok_or(INVALID)?;
    let backing = first.strip_prefix("file=").unwrap_or(first);
    if !volume(backing, vmid, storage, template) {
        return Err(INVALID);
    }
    // EFI must never alias the primary disk or Cloud-Init seed.
    if config.iter().any(|(key, value)| {
        key != "efidisk0"
            && ["scsi", "sata", "virtio", "ide"].iter().any(|prefix| {
                key.strip_prefix(prefix).is_some_and(|tail| {
                    !tail.is_empty() && tail.bytes().all(|byte| byte.is_ascii_digit())
                })
            })
            && value
                .as_str()
                .and_then(|value| value.split(',').next())
                .is_some_and(|volume| volume.strip_prefix("file=").unwrap_or(volume) == backing)
    }) {
        return Err(INVALID);
    }
    let mut result = Firmware {
        efi_type: "2m".into(),
        pre_enrolled_keys: false,
        microsoft_certificate_marker: "2011".into(),
    };
    let mut keys = std::collections::BTreeSet::new();
    for field in fields {
        let (key, value) = field.split_once('=').ok_or(INVALID)?;
        if !keys.insert(key) {
            return Err(INVALID);
        }
        match key {
            "efitype" if matches!(value, "2m" | "4m") => result.efi_type = value.into(),
            "pre-enrolled-keys" if matches!(value, "0" | "1") => {
                result.pre_enrolled_keys = value == "1"
            }
            "ms-cert" if matches!(value, "2011" | "2023" | "2023k" | "2023w") => {
                result.microsoft_certificate_marker = value.into()
            }
            "format" if matches!(value, "cloop" | "qcow" | "qcow2" | "qed" | "raw" | "vmdk") => {}
            "size"
                if super::plan::disk_bytes(value)
                    .is_some_and(|size| size > 0 && size <= MAX_BYTES) => {}
            _ => return Err(INVALID),
        }
    }
    result.valid().then_some(Some(result)).ok_or(INVALID)
}
/// Bounded allowance for the auxiliary variable volume; backend overhead is separate.
pub(super) fn capacity_allowance(firmware: &Option<Firmware>) -> u64 {
    if firmware.is_some() {
        MAX_BYTES
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config(raw: Value) -> Map<String, Value> {
        serde_json::json!({"bios":"ovmf","efidisk0":raw,"scsi0":"local-lvm:base-201-disk-0,size=4G"}).as_object().unwrap().clone()
    }
    #[test]
    fn efi_stored_variables_normalize_documented_defaults_and_preserve_key_metadata() {
        let legacy = inspect(
            &config(Value::String("local-lvm:base-201-disk-2".into())),
            201,
            None,
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(legacy.efi_type, "2m");
        assert!(!legacy.pre_enrolled_keys);
        assert_eq!(legacy.microsoft_certificate_marker, "2011");
        for marker in ["2011", "2023", "2023k", "2023w"] {
            let source = inspect(&config(Value::String(format!("local-lvm:201/base-201-disk-2.qcow2,efitype=4m,pre-enrolled-keys=1,ms-cert={marker},size=528K,format=qcow2"))), 201, None, true).unwrap();
            let mut clone = config(Value::String(format!("file=target:401/vm-401-disk-2.raw,format=raw,size=4M,ms-cert={marker},pre-enrolled-keys=1,efitype=4m")));
            clone["scsi0"] = serde_json::json!("target:vm-401-disk-0,size=40G");
            assert_eq!(inspect(&clone, 401, Some("target"), false).unwrap(), source);
        }
        assert_eq!(capacity_allowance(&Some(legacy)), 16 * 1024 * 1024);
        assert_eq!(inspect(&Map::new(), 201, None, true).unwrap(), None);
        assert_eq!(capacity_allowance(&None), 0);
    }
    #[test]
    fn efi_rejects_host_foreign_ambiguous_custom_and_oversized_configuration_without_echo() {
        for raw in [
            "/dev/private-efi",
            "local-lvm:base-999-disk-2",
            "local-lvm:../base-201-disk-2",
            "local-lvm:base-201-disk-2,efitype=8m",
            "local-lvm:base-201-disk-2,efitype=4m,efitype=4m",
            "local-lvm:base-201-disk-2,efitype=2m,pre-enrolled-keys=1",
            "local-lvm:base-201-disk-2,pre-enrolled-keys=2",
            "local-lvm:base-201-disk-2,ms-cert=private-marker",
            "local-lvm:base-201-disk-2,import-from=/dev/private-efi",
            "local-lvm:base-201-disk-2,size=17M",
            "local-lvm:base-201-disk-2,size=0",
            "local-lvm:base-201-disk-2,file=other:vm-201-disk-2",
            "local-lvm:base-201-disk-2,format=unknown",
            "local-lvm:base-201-disk-2,efitype=4m ",
        ] {
            let error = inspect(&config(Value::String(raw.into())), 201, None, true).unwrap_err();
            assert!(!error.contains("/dev/") && !error.contains("private-marker"));
        }
        for raw in [
            serde_json::json!(null),
            serde_json::json!({"path":"private-efi"}),
            Value::String("x".repeat(1025)),
        ] {
            assert!(inspect(&config(raw), 201, None, true).is_err());
        }
        let valid = config(serde_json::json!("local-lvm:base-201-disk-2,efitype=4m"));
        for (key, value) in [
            ("bios", serde_json::json!("seabios")),
            ("bios", serde_json::json!("ovmf,code=/dev/private-efi")),
            ("arch", serde_json::json!("aarch64")),
            ("efidisk1", serde_json::json!("socket")),
            ("efidisk00", serde_json::json!("socket")),
            ("tpmstate0", serde_json::json!("local-lvm:vm-201-disk-3")),
            (
                "scsi0",
                serde_json::json!("local-lvm:base-201-disk-2,size=4G"),
            ),
        ] {
            let mut changed = valid.clone();
            changed.insert(key.into(), value);
            assert!(inspect(&changed, 201, None, true).is_err());
        }
        assert!(inspect(&valid, 201, Some("target"), true).is_err());
        assert!(inspect(&valid, 201, None, false).is_err());
        let mut missing = valid;
        missing.remove("efidisk0");
        assert!(inspect(&missing, 201, None, true).is_err());
    }
}
