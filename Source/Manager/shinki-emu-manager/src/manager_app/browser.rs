use super::*;
use shinki_emu_manager::browser::BrowserSource;

impl ShinkiEmuManagerController {
    pub(super) fn browser_games(&self) -> Vec<(String, String)> {
        self.visible_library_games()
            .into_iter()
            .flatten()
            .map(|game| (game.game_id.clone(), game.display_title().to_string()))
            .collect()
    }

    pub(super) fn browser_source(&self, id: &str) -> Result<BrowserSource, String> {
        self.ensure_game_launch_ready()?;
        let game = self
            .visible_library_games()?
            .find(|game| game.game_id == id)
            .ok_or("SHINKI_EMU_GAME_NOT_FOUND")?;
        let detections = self.game_detections(id)?;
        if detections.is_empty() {
            return Err("SHINKI_EMU_FAMILY_PROBE_REQUIRED".into());
        }
        let selected = self.recognized_emulator(&game, &detections)?;
        let plugin = selected
            .as_deref()
            .ok_or("SHINKI_EMU_FAMILY_PROVIDER_SELECTION_REQUIRED")?;
        if !self.plugin_available(plugin) {
            return Err("SHINKI_EMU_CORE_MISSING".into());
        }
        let candidate = self
            .launch_candidate_for_game(&game, Some(plugin))
            .ok_or("SHINKI_EMU_FAMILY_PROBE_REQUIRED")?;
        let plugin = candidate.plugin_id.clone();
        let installed = self.registry.installed().clone();
        let location = PathBuf::from(&game.location);
        #[cfg(any(
            windows,
            target_os = "macos",
            all(target_os = "linux", not(target_env = "ohos"))
        ))]
        let (location, volume) = if optical::is_optical(&game.location) {
            let binding = self
                .available_optical_game(&game)
                .ok_or(OPTICAL_MEDIA_UNAVAILABLE)?;
            (binding.path.clone(), Some(binding.volume.clone()))
        } else {
            (location, None)
        };
        if shinki_emu_patch::is_staging_path(&location) {
            return Err("SHINKI_EMU_PATCH_INVALID_REQUEST".into());
        }
        Ok(BrowserSource::new(location.clone(), move || {
            #[cfg(any(
                windows,
                target_os = "macos",
                all(target_os = "linux", not(target_env = "ohos"))
            ))]
            if let Some(volume) = volume {
                volume.validate()?;
            }
            let mut registry = FamilyProviderRegistry::new();
            owner_worker::activate(&mut registry, &installed, &plugin)?;
            #[cfg(target_os = "android")]
            let location = {
                use shinki_emu_manager::platform::android_tree::{
                    SafSource, document, is_library_uri, local_path, open_file,
                };
                if is_library_uri(&game.location) {
                    let doc = document(&game.location).map_err(|e| e.to_string())?;
                    let data = support::platform_data_dir()?;
                    let tree = if doc.directory {
                        shinki_emu_core_host::NativeFileTree::directory(doc.uri, SafSource, &data)
                    } else {
                        let (file, _) = open_file(&doc.uri).map_err(|e| e.to_string())?;
                        shinki_emu_core_host::NativeFileTree::single(doc.name, file, &data)
                    }
                    .map_err(|e| e.to_string())?;
                    match registry.browse_tree(&plugin, tree) {
                        Ok(reader) => return Ok(reader),
                        Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {
                            local_path(&game.location)?.ok_or("SHINKI_EMU_FILE_TREE_UNSUPPORTED")?
                        }
                        Err(e) => return Err(e.to_string()),
                    }
                } else {
                    location
                }
            };
            let path =
                fs::canonicalize(location).map_err(|_| "SHINKI_EMU_GAME_DIRECTORY_INVALID")?;
            registry
                .browse(&plugin, &path)
                .map_err(|error| error.to_string())
        }))
    }
}
