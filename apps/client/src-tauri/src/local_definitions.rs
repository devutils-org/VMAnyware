//! Private local desired configuration; saving never contacts a provider.
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};
use vmanyware_definition::Definition;

const STORAGE: &str = "Cannot safely read or save local definitions. Check application storage; existing data has not been replaced.";
const MAX_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Record {
    name: String,
    yaml: String,
    hash: String,
    revision: u32,
    created_at: u64,
}

fn validate(yaml: &str) -> Result<Record, String> {
    let definition = Definition::parse(yaml).map_err(|error| error.to_string())?;
    let canonical = definition
        .canonical_yaml()
        .map_err(|error| error.to_string())?;
    if canonical.len() > vmanyware_definition::MAX_YAML_BYTES {
        return Err("Canonical definition exceeds 64 KiB.".into());
    }
    Ok(Record {
        name: definition.metadata.name.clone(),
        hash: definition.hash().map_err(|error| error.to_string())?,
        yaml: canonical,
        revision: 1,
        created_at: 0,
    })
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    schema: u8,
    definitions: Vec<Record>,
}

#[derive(Clone)]
pub struct LocalDefinitions {
    directory: PathBuf,
}
impl LocalDefinitions {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    fn access<T>(
        &self,
        write: bool,
        action: impl FnOnce(&mut Vec<Record>) -> Result<T, String>,
    ) -> Result<T, String> {
        fs::create_dir_all(self.directory.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&self.directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(STORAGE.into()),
        }
        let metadata = fs::symlink_metadata(&self.directory).map_err(|_| STORAGE)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(STORAGE.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                return Err(STORAGE.into());
            }
        }
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let lock = options
            .open(self.directory.join("catalog.lock"))
            .map_err(|_| STORAGE)?;
        if !lock.metadata().map_err(|_| STORAGE)?.is_file() {
            return Err(STORAGE.into());
        }
        lock.try_lock()
            .map_err(|_| "Another local definition update is in progress. Try again.")?;
        let path = self.directory.join("catalog.json");
        let mut saved = match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Saved {
                schema: 1,
                definitions: Vec::new(),
            },
            Err(_) => return Err(STORAGE.into()),
            Ok(metadata) => {
                if !metadata.is_file()
                    || metadata.file_type().is_symlink()
                    || metadata.len() > MAX_BYTES
                {
                    return Err(STORAGE.into());
                }
                let mut bytes = Vec::new();
                File::open(&path)
                    .map_err(|_| STORAGE)?
                    .take(MAX_BYTES + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| STORAGE)?;
                if bytes.len() as u64 > MAX_BYTES {
                    return Err(STORAGE.into());
                }
                serde_json::from_slice::<Saved>(&bytes).map_err(|_| STORAGE)?
            }
        };
        let mut names = std::collections::HashSet::new();
        if saved.schema != 1
            || saved.definitions.len() > 64
            || saved.definitions.iter().any(|record| {
                !names.insert(&record.name)
                    || record.created_at == 0
                    || record.revision != 1
                    || match validate(&record.yaml) {
                        Err(_) => true,
                        Ok(valid) => {
                            valid.name != record.name
                                || valid.hash != record.hash
                                || valid.yaml != record.yaml
                        }
                    }
            })
        {
            return Err(STORAGE.into());
        }
        let result = action(&mut saved.definitions)?;
        if write {
            let bytes = serde_json::to_vec(&saved).map_err(|_| STORAGE)?;
            if bytes.len() as u64 > MAX_BYTES {
                return Err(STORAGE.into());
            }
            let mut temporary =
                tempfile::NamedTempFile::new_in(&self.directory).map_err(|_| STORAGE)?;
            temporary.write_all(&bytes).map_err(|_| STORAGE)?;
            temporary.as_file().sync_all().map_err(|_| STORAGE)?;
            temporary.persist(&path).map_err(|_| STORAGE)?;
            #[cfg(unix)]
            File::open(&self.directory)
                .and_then(|directory| directory.sync_all())
                .map_err(|_| STORAGE)?;
        }
        Ok(result)
    }

    pub(crate) fn definition(&self, name: &str, hash: &str) -> Result<Definition, String> {
        let saved = self
            .list()?
            .into_iter()
            .find(|record| record.name == name && record.hash == hash)
            .ok_or(
                "The selected local definition is missing or its hash changed. Reload definitions.",
            )?;
        Definition::parse(&saved.yaml).map_err(|error| error.to_string())
    }

    fn list(&self) -> Result<Vec<Record>, String> {
        self.access(false, |records| {
            let mut records = records.clone();
            records.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(records)
        })
    }
    fn remove(&self, name: &str, hash: &str, confirmed: bool) -> Result<(), String> {
        if !confirmed {
            return Err("Confirm removal of this saved definition first.".into());
        }
        self.access(true, |records| {
            let index = records.iter().position(|record| record.name == name && record.hash == hash)
                .ok_or("The selected local definition is missing or its hash changed. Reload definitions.")?;
            records.remove(index);
            Ok(())
        })
    }

    fn save(&self, yaml: &str) -> Result<Record, String> {
        let mut record = validate(yaml)?;
        record.created_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| STORAGE)?
            .as_secs();
        self.access(true, |records| {
            if records.iter().any(|saved| saved.name == record.name) { return Err("A definition with this name already exists. Change metadata.name to save a new definition.".into()); }
            if records.len() >= 64 { return Err("The local catalog is full (64 definitions). Export your definitions before reorganizing the catalog.".into()); }
            records.push(record.clone()); Ok(record)
        })
    }
}

#[tauri::command]
pub async fn validate_local_definition(yaml: String) -> Result<Record, String> {
    tauri::async_runtime::spawn_blocking(move || validate(&yaml))
        .await
        .map_err(|_| STORAGE)?
}
#[tauri::command]
pub async fn list_local_definitions(
    state: tauri::State<'_, LocalDefinitions>,
) -> Result<Vec<Record>, String> {
    let store = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.list())
        .await
        .map_err(|_| STORAGE)?
}
#[tauri::command]
pub async fn save_local_definition(
    state: tauri::State<'_, LocalDefinitions>,
    yaml: String,
) -> Result<Record, String> {
    let store = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.save(&yaml))
        .await
        .map_err(|_| STORAGE)?
}

#[tauri::command]
pub async fn remove_local_definition(
    state: tauri::State<'_, LocalDefinitions>,
    name: String,
    hash: String,
    confirmed: bool,
) -> Result<(), String> {
    let store = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.remove(&name, &hash, confirmed))
        .await
        .map_err(|_| STORAGE)?
}

#[cfg(test)]
#[path = "local_definitions/tests.rs"]
mod tests;
