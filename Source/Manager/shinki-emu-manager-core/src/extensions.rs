//! Portable extension package rules. Filesystem persistence is native-only.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const MAX_SOURCE: u64 = 256 * 1024;
pub const MAX_PACKAGE: u64 = 4 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_RECORD: u64 = MAX_PACKAGE * 6 + 64 * 1024;

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 128
        || id == "builtin-translation"
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err("SHINKI_EMU_EXTENSION_ID".into());
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LocalExtension {
    pub id: String,
    pub enabled: bool,
    pub configuration: serde_json::Value,
    pub source: String,
    #[serde(default)]
    pub generation: u64,
    #[serde(default)]
    pub resources: BTreeMap<String, String>,
    #[serde(default)]
    pub sha256: String,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(skip)]
    pub record: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: String,
    api: u32,
    entry: String,
}

#[derive(Deserialize)]
pub struct Catalog {
    schema: String,
    entries: Vec<CatalogEntry>,
}
#[derive(Deserialize, Serialize)]
pub struct CatalogEntry {
    pub id: String,
    pub url: String,
    pub sha256: String,
}
impl Catalog {
    pub fn select(bytes: &[u8], id: &str) -> Result<CatalogEntry, String> {
        validate_id(id)?;
        if bytes.len() > 256 * 1024 {
            return Err("SHINKI_EMU_EXTENSION_SIZE".into());
        }
        let catalog: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if catalog.schema != "shinki.emu.extensions.v1" {
            return Err("SHINKI_EMU_EXTENSION_CATALOG".into());
        }
        let mut matches = catalog.entries.into_iter().filter(|e| e.id == id);
        let entry = matches.next().ok_or("SHINKI_EMU_EXTENSION_MISSING")?;
        if matches.next().is_some() {
            return Err("SHINKI_EMU_EXTENSION_DUPLICATE".into());
        }
        if entry.sha256.len() != 64 || !entry.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("SHINKI_EMU_EXTENSION_DIGEST".into());
        }
        Ok(entry)
    }
}

impl LocalExtension {
    /// Updates preserve the running source. Disable/enable invalidates the old lease.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn active(&self) -> bool {
        let Some(path) = self.record.as_ref() else {
            return self.enabled;
        };
        #[derive(Deserialize)]
        struct Switch {
            id: String,
            enabled: bool,
            #[serde(default)]
            generation: u64,
        }
        let mut bytes = Vec::new();
        let Ok(file) = fs::File::open(path) else {
            return false;
        };
        if file.take(MAX_RECORD + 1).read_to_end(&mut bytes).is_err()
            || bytes.len() as u64 > MAX_RECORD
        {
            return false;
        }
        serde_json::from_slice::<Switch>(&bytes)
            .is_ok_and(|s| s.enabled && s.id == self.id && s.generation == self.generation)
    }

    /// Install a trusted local file or a verified archive. Records, including
    /// their enablement, belong to the host. Archives cannot supply them.
    pub fn install(
        id: &str,
        bytes: &[u8],
        expected: Option<&str>,
        previous: &[Self],
    ) -> Result<Self, String> {
        validate_id(id)?;
        if bytes.len() as u64 > MAX_PACKAGE {
            return Err("SHINKI_EMU_EXTENSION_SIZE".into());
        }
        let sha256 = hex::encode(Sha256::digest(bytes));
        if expected.is_some_and(|v| !v.eq_ignore_ascii_case(&sha256)) {
            return Err("SHINKI_EMU_EXTENSION_DIGEST".into());
        }
        let mut resources = BTreeMap::new();
        let source = if bytes.starts_with(b"PK\x03\x04") {
            let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
            if zip.len() > 128 {
                return Err("SHINKI_EMU_EXTENSION_LIMIT".into());
            }
            let mut remaining = MAX_PACKAGE;
            for i in 0..zip.len() {
                let file = zip.by_index(i).map_err(|e| e.to_string())?;
                if file.is_dir() {
                    continue;
                }
                let name = file.name().map_err(|e| e.to_string())?.to_string();
                if name.len() > 256
                    || name.contains(['\\', ':', '\0'])
                    || name.split('/').any(|s| matches!(s, "" | "." | ".."))
                    || file.is_symlink()
                {
                    return Err("SHINKI_EMU_EXTENSION_PATH".into());
                }
                let mut data = String::new();
                file.take(remaining + 1)
                    .read_to_string(&mut data)
                    .map_err(|e| e.to_string())?;
                remaining = remaining
                    .checked_sub(data.len() as u64)
                    .ok_or("SHINKI_EMU_EXTENSION_SIZE")?;
                if resources.insert(name, data).is_some() {
                    return Err("SHINKI_EMU_EXTENSION_DUPLICATE".into());
                }
            }
            let manifest: Manifest = serde_json::from_str(
                &resources
                    .remove("extension.json")
                    .ok_or("SHINKI_EMU_EXTENSION_MANIFEST")?,
            )
            .map_err(|e| e.to_string())?;
            if manifest.id != id || manifest.api != 1 || !manifest.entry.ends_with(".luau") {
                return Err("SHINKI_EMU_EXTENSION_MANIFEST".into());
            }
            resources
                .remove(&manifest.entry)
                .ok_or("SHINKI_EMU_EXTENSION_ENTRY")?
        } else {
            std::str::from_utf8(bytes)
                .map_err(|e| e.to_string())?
                .to_owned()
        };
        if source.len() as u64 > MAX_SOURCE || source.is_empty() || source.contains('\0') {
            return Err("SHINKI_EMU_EXTENSION_SIZE".into());
        }
        let old = previous.iter().find(|e| e.id == id);
        if old.is_none() && previous.len() >= 64 {
            return Err("SHINKI_EMU_EXTENSION_LIMIT".into());
        }
        if previous
            .iter()
            .any(|e| e.id != id && e.id.eq_ignore_ascii_case(id))
        {
            return Err("SHINKI_EMU_EXTENSION_DUPLICATE".into());
        }
        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            record: None,
            id: id.into(),
            source,
            sha256,
            resources,
            enabled: old.is_some_and(|v| v.enabled),
            generation: old.map_or(0, |v| v.generation),
            configuration: old.map_or_else(|| serde_json::json!({}), |v| v.configuration.clone()),
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct ExtensionStore {
    directory: PathBuf,
}
#[cfg(not(target_arch = "wasm32"))]
impl ExtensionStore {
    pub fn new(data: &Path) -> Self {
        Self {
            directory: data.join("extensions"),
        }
    }
    fn path(&self, id: &str) -> Result<PathBuf, String> {
        validate_id(id)?;
        Ok(self.directory.join(format!("{id}.json")))
    }
    pub fn list(&self) -> Result<Vec<LocalExtension>, String> {
        let entries = match fs::read_dir(&self.directory) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
        };
        let mut result = Vec::new();
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().and_then(|v| v.to_str()) != Some("json") {
                continue;
            }
            if result.len() == 64 {
                return Err("SHINKI_EMU_EXTENSION_LIMIT".into());
            }
            let mut bytes = Vec::new();
            fs::File::open(&path)
                .map_err(|e| e.to_string())?
                .take(MAX_RECORD + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() as u64 > MAX_RECORD {
                return Err("SHINKI_EMU_EXTENSION_SIZE".into());
            }
            let mut extension: LocalExtension =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            if self.path(&extension.id)? != path
                || extension.source.len() as u64 > MAX_SOURCE
                || !extension.configuration.is_object()
            {
                return Err("SHINKI_EMU_EXTENSION_INVALID".into());
            }
            extension.record = Some(path);
            result.push(extension);
        }
        result.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(result)
    }
    pub fn install(&self, id: &str, source: &Path) -> Result<(), String> {
        let mut bytes = Vec::new();
        fs::File::open(source)
            .map_err(|e| e.to_string())?
            .take(MAX_PACKAGE + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        self.install_bytes(id, &bytes, None)
    }

    pub fn install_bytes(
        &self,
        id: &str,
        bytes: &[u8],
        expected: Option<&str>,
    ) -> Result<(), String> {
        self.path(id)?;
        let entries = self.list()?;
        let entry = LocalExtension::install(id, bytes, expected, &entries)?;
        self.save(&entry)
    }
    pub fn configure(
        &self,
        id: &str,
        enabled: Option<bool>,
        config: Option<serde_json::Value>,
    ) -> Result<(), String> {
        let mut entry = self
            .list()?
            .into_iter()
            .find(|v| v.id == id)
            .ok_or("SHINKI_EMU_EXTENSION_MISSING")?;
        if let Some(enabled) = enabled {
            if entry.enabled && !enabled {
                entry.generation = entry
                    .generation
                    .checked_add(1)
                    .ok_or("SHINKI_EMU_EXTENSION_GENERATION")?;
            }
            entry.enabled = enabled;
        }
        if let Some(config) = config {
            if !config.is_object()
                || serde_json::to_vec(&config)
                    .map_err(|e| e.to_string())?
                    .len()
                    > 16384
            {
                return Err("SHINKI_EMU_EXTENSION_CONFIG".into());
            }
            entry.configuration = config;
        }
        self.save(&entry)
    }
    fn save(&self, entry: &LocalExtension) -> Result<(), String> {
        fs::create_dir_all(&self.directory).map_err(|e| e.to_string())?;
        let target = self.path(&entry.id)?;
        let mut temporary =
            tempfile::NamedTempFile::new_in(&self.directory).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec(entry).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_RECORD {
            return Err("SHINKI_EMU_EXTENSION_SIZE".into());
        }
        temporary.write_all(&bytes).map_err(|e| e.to_string())?;
        temporary.flush().map_err(|e| e.to_string())?;
        temporary.as_file().sync_all().map_err(|e| e.to_string())?;
        temporary.persist(target).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn package(resource: &str) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, body) in [
            (
                "extension.json",
                r#"{"api":1,"id":"test","entry":"main.luau"}"#,
            ),
            ("main.luau", "return function(item) return item.text end"),
            (resource, "{}"),
        ] {
            z.start_file(path, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    #[test]
    fn verify_before_replacing() {
        let dir = tempfile::tempdir().unwrap();
        let store = ExtensionStore::new(dir.path());
        store.install_bytes("test", b"return true", None).unwrap();
        assert!(!store.list().unwrap()[0].enabled);
        store
            .configure("test", Some(true), Some(serde_json::json!({"mode":1})))
            .unwrap();
        let zip = package("names.json");
        assert!(store.install_bytes("test", &zip, Some("bad")).is_err());
        assert!(store.install_bytes("other", &zip, None).is_err());
        assert!(
            store
                .install_bytes("test", &package("../names.json"), None)
                .is_err()
        );
        assert_eq!(store.list().unwrap()[0].source, "return true");
        store
            .install_bytes("test", &zip, Some(&hex::encode(Sha256::digest(&zip))))
            .unwrap();
        let updated = store.list().unwrap().pop().unwrap();
        assert!(updated.enabled);
        assert_eq!(updated.configuration["mode"], 1);
        assert_eq!(updated.resources["names.json"], "{}");
        store.configure("test", Some(false), None).unwrap();
        store.install_bytes("test", b"return false", None).unwrap();
        let disabled = store.list().unwrap().pop().unwrap();
        assert!(!disabled.enabled);
        assert_ne!(updated.generation, disabled.generation);
        assert!(!updated.active());
        store.configure("test", Some(true), None).unwrap();
        assert!(!updated.active());
        assert!(store.list().unwrap()[0].active());
    }
}
