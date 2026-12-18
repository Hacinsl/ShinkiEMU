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
    pub provides: BTreeMap<String, String>,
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
    #[serde(default)]
    provides: BTreeMap<String, String>,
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
        let mut provides = BTreeMap::new();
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
            if manifest.id != id
                || !matches!(manifest.api, 1 | 2)
                || (manifest.api == 1 && !manifest.provides.is_empty())
                || !manifest.entry.ends_with(".luau")
            {
                return Err("SHINKI_EMU_EXTENSION_MANIFEST".into());
            }
            for (service, handler) in manifest.provides {
                if service.is_empty()
                    || service.len() > 128
                    || handler.is_empty()
                    || handler.len() > 128
                    || handler == "on_text"
                    || handler == "on_open"
                {
                    return Err("SHINKI_EMU_EXTENSION_SERVICE".into());
                }
                provides.insert(service, handler);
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
            provides,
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

pub const TEXT_SERVICE: &str = "shinki.emu.async_text@1";
pub fn official_translation() -> LocalExtension {
    LocalExtension {
        id: "builtin-translation".into(),
        enabled: true,
        configuration: serde_json::json!({}),
        source: include_str!("translation.luau").into(),
        provides: [(TEXT_SERVICE.into(), "translate".into())].into(),
        ..Default::default()
    }
}

/// Static fields are inspected without executing an extension.
#[derive(Deserialize, Debug)]
pub struct Setting {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub default: serde_json::Value,
    #[serde(default)]
    pub options: Vec<Choice>,
}
#[derive(Deserialize, Debug)]
pub struct Choice {
    pub label: String,
    pub value: String,
}

impl Setting {
    fn parse(&self, raw: &str) -> Option<serde_json::Value> {
        match self.kind.as_str() {
            "bool" => Some(raw.parse::<bool>().ok()?.into()),
            "enum" if self.options.iter().any(|c| c.value == raw) => Some(raw.into()),
            "string" if raw.len() <= 4096 && !raw.contains('\0') => Some(raw.into()),
            _ => None,
        }
    }
}

impl LocalExtension {
    pub fn settings(&self) -> Vec<Setting> {
        let Some(body) = self.resources.get("settings.json") else {
            return vec![];
        };
        let Ok(fields) = serde_json::from_str::<Vec<Setting>>(body) else {
            return vec![];
        };
        fields
            .into_iter()
            .take(64)
            .filter(|f| {
                validate_id(&f.id).is_ok()
                    && f.options.len() <= 128
                    && f.label.len() <= 256
                    && f.description.len() <= 2048
                    && f.parse(f.default.as_str().unwrap_or(&f.default.to_string()))
                        .as_ref()
                        == Some(&f.default)
            })
            .collect()
    }
    pub fn effective_configuration(&self) -> serde_json::Value {
        let mut config = self.configuration.clone();
        for f in self.settings() {
            if config.get(&f.id).is_none() {
                config[f.id] = f.default;
            }
        }
        config
    }
    pub fn change_setting(&mut self, key: &str, raw: Option<&str>) -> Result<(), String> {
        let field = self
            .settings()
            .into_iter()
            .find(|f| f.id == key)
            .ok_or("unknown extension field")?;
        let mut next = self.configuration.clone();
        let table = next.as_object_mut().ok_or("invalid extension settings")?;
        if let Some(value) = raw {
            table.insert(
                key.into(),
                field.parse(value).ok_or("invalid extension value")?,
            );
        } else {
            table.remove(key);
        }
        if serde_json::to_vec(&next).map_err(|e| e.to_string())?.len() > 16384 {
            return Err("extension settings too large".into());
        }
        self.configuration = next;
        Ok(())
    }
}

#[test]
fn declarative_settings_validate_and_reset_without_running_luau() {
    let mut ext=LocalExtension{source:"error('must not run')".into(),
        configuration:serde_json::json!({}),resources:[("settings.json".into(),r#"[{"type":"bool","id":"names","label":"Names","default":true},{"type":"enum","id":"mode","label":"Style","default":"short","options":[{"value":"short","label":"Brief"}]}]"#.into())].into(),..Default::default()};
    assert_eq!(ext.effective_configuration()["names"],true);
    ext.change_setting("names",Some("false")).unwrap();
    assert_eq!(ext.effective_configuration()["names"],false);
    assert!(ext.change_setting("mode",Some("unknown")).is_err());
    assert!(ext.change_setting("unknown",Some("1")).is_err());
    ext.change_setting("names",None).unwrap();
    assert_eq!(ext.effective_configuration()["names"],true);
    assert!(ext.configuration.get("names").is_none());
}
