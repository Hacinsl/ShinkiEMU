use super::*;
pub(super) fn run(command: crate::ExtensionCommand) -> Result<(), String> {
    let directory = platform_data_dir().map_err(|e| e.to_string())?;
    let store = shinki_emu_manager_core::extensions::ExtensionStore::new(&directory);
    match command {
        crate::ExtensionCommand::Install { id, source } => store.install(&id, &source),
        crate::ExtensionCommand::Fetch { id, catalog } => {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?
                .block_on(fetch(&store, &id, &catalog))
        }
        crate::ExtensionCommand::FromCore { id, directory } => {
            let package = core_package::read_package_v2(&directory)?;
            core_package::verify_package_v2(&directory, &package)?;
            let name = format!("extensions/{id}.zip");
            let entry = package
                .manifest
                .files
                .iter()
                .find(|file| file.path == name)
                .ok_or("SHINKI_EMU_EXTENSION_MISSING")?;
            use std::io::Read;
            let mut bytes = Vec::new();
            fs::File::open(directory.join(&entry.path))
                .map_err(|e| e.to_string())?
                .take(shinki_emu_manager_core::extensions::MAX_PACKAGE + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            store.install_bytes(&id, &bytes, Some(&entry.sha256))
        }
        crate::ExtensionCommand::Enable { id, enabled } => {
            store.configure(&id, Some(enabled), None)
        }
        crate::ExtensionCommand::Configure { id, configuration } => {
            use std::io::Read;
            let mut bytes = Vec::new();
            fs::File::open(configuration)
                .map_err(|e| e.to_string())?
                .take(16385)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > 16384 {
                return Err("SHINKI_EMU_EXTENSION_CONFIG".into());
            }
            store.configure(
                &id,
                None,
                Some(serde_json::from_slice(&bytes).map_err(|e| e.to_string())?),
            )
        }
        crate::ExtensionCommand::List => {
            for extension in store.list()? {
                println!(
                    "{}\t{}",
                    extension.id,
                    if extension.enabled {
                        "enabled"
                    } else {
                        "disabled"
                    }
                );
            }
            Ok(())
        }
    }
}

async fn fetch(
    store: &shinki_emu_manager_core::extensions::ExtensionStore,
    id: &str,
    catalog: &str,
) -> Result<(), String> {
    use shinki_emu_manager_core::extensions::{Catalog, MAX_PACKAGE};
    let url = url::Url::parse(catalog).map_err(|e| e.to_string())?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err("SHINKI_EMU_EXTENSION_ORIGIN".into());
    }
    let client = shinki_emu_http::client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = download(&client, url.clone(), 256 * 1024).await?;
    let entry = Catalog::select(&bytes, id)?;
    let target = url.join(&entry.url).map_err(|e| e.to_string())?;
    if target.origin() != url.origin()
        || !target.username().is_empty()
        || target.password().is_some()
    {
        return Err("SHINKI_EMU_EXTENSION_ORIGIN".into());
    }
    let content = download(&client, target, MAX_PACKAGE).await?;
    store.install_bytes(id, &content, Some(&entry.sha256))
}
async fn download(client: &reqwest::Client, url: url::Url, limit: u64) -> Result<Vec<u8>, String> {
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    if !response.status().is_success() {
        return Err(format!("SHINKI_EMU_EXTENSION_HTTP {}", response.status()));
    }
    let mut result = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| e.without_url().to_string())?
    {
        if (result.len() + chunk.len()) as u64 > limit {
            return Err("SHINKI_EMU_EXTENSION_SIZE".into());
        }
        result.extend_from_slice(&chunk);
    }
    Ok(result)
}
