use anyhow::{Context, Result, ensure};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Write, path::PathBuf, time::Duration};

const RELEASES: &str =
    "https://api.github.com/repos/Project-Shinkirou/ShinkiEMU/releases?per_page=12";
const PRODUCERS: &str = "https://api.github.com/repos/Project-Shinkirou/Project-Shinkirou.github.io/contents/build/assembly-producers.json";
const ORG: &str = "https://github.com/Project-Shinkirou/";

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Plan {
    pub ohos: bool,
    pub base: Option<Input>,
    pub cores: Vec<Input>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) enum Input {
    Local(PathBuf),
    Release {
        id: String,
        tag: String,
        url: String,
        digest: String,
    },
}

impl Input {
    pub fn label(&self) -> String {
        match self {
            Self::Local(path) => path.display().to_string(),
            Self::Release { tag, .. } => tag.clone(),
        }
    }

    async fn resolve(&self, client: &Client, dest: PathBuf) -> Result<PathBuf> {
        let (url, digest) = match self {
            Self::Release { url, digest, .. } => (url, digest),
            Self::Local(path) => {
                ensure!(path.is_file(), "Missing file: {}", path.display());
                return Ok(path.clone());
            }
        };
        let mut response = client.get(url).send().await?.error_for_status()?;
        let mut file = fs::File::create_new(&dest)?;
        let mut hash = Sha256::new();
        let mut size = 0;
        while let Some(chunk) = response.chunk().await? {
            size += chunk.len();
            ensure!(size <= 512 * 1024 * 1024, "Package exceeds 512 MiB");
            hash.update(&chunk);
            file.write_all(&chunk)?;
        }
        ensure!(
            format!("sha256:{}", hex::encode(hash.finalize())) == *digest,
            "SHA-256 mismatch: {url}"
        );
        Ok(dest)
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Producer {
    repo: String,
    tag: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    digest: Option<String>,
    tag: Option<String>,
}

fn asset(repo: &str, id: &str, tag: &str, item: Asset) -> Result<Input> {
    let tag = item.tag.as_deref().unwrap_or(tag);
    let slug = repo.strip_prefix(ORG).context("Unexpected publisher")?;
    for segment in [slug, tag, &item.name] {
        ensure!(
            !matches!(segment, "" | "." | "..")
                && segment
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-+".contains(&c)),
            "Invalid release path"
        );
    }
    let digest = item.digest.context("Missing SHA-256")?;
    ensure!(
        digest
            .strip_prefix("sha256:")
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())),
        "Invalid SHA-256"
    );
    Ok(Input::Release {
        id: id.into(),
        tag: tag.into(),
        digest,
        url: format!("{repo}/releases/download/{tag}/{}", item.name),
    })
}

#[derive(Clone, Default)]
pub(super) struct Catalog {
    pub bases: Vec<Input>,
    pub cores: Vec<Input>,
}

async fn fetch<T: serde::de::DeserializeOwned>(client: &Client, url: &str) -> Result<T> {
    let mut response = client
        .get(url)
        .header("Accept", "application/vnd.github.raw+json")
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= 8 * 1024 * 1024,
            "Catalog too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

pub(super) fn client() -> Result<Client> {
    Ok(shinki_emu_http::client_builder()
        .user_agent("ShinkiEMU-Manager")
        .https_only(true)
        .timeout(Duration::from_secs(180))
        .build()?)
}

impl Plan {
    pub fn extension(&self) -> &'static str {
        if self.ohos { "hap" } else { "ipa" }
    }

    pub async fn catalog(&self, client: &Client) -> Result<Catalog> {
        let (releases, producers) = tokio::try_join!(
            fetch::<Vec<Release>>(client, RELEASES),
            fetch::<BTreeMap<String, Producer>>(client, PRODUCERS)
        )?;
        let mut catalog = Catalog::default();
        let (base_suffix, core_suffix) = if self.ohos {
            ("ohos-aarch64-debug-test-signed.hap", "-ohos-aarch64.zip")
        } else {
            ("ios-aarch64-device-sideload.ipa", "-ios-aarch64.zip")
        };
        for release in releases {
            let tag = release.tag_name;
            if release.draft || release.prerelease || semver::Version::parse(&tag).is_err() {
                continue;
            }
            let name = format!("ShinkiEMU-Manager-{tag}-{base_suffix}");
            if let Some(item) = release
                .assets
                .into_iter()
                .find(|a| a.name == name && a.digest.is_some())
            {
                catalog
                    .bases
                    .push(asset(&format!("{ORG}ShinkiEMU"), "Manager", &tag, item)?);
            }
        }
        for (id, producer) in producers {
            if let Some(item) = producer
                .assets
                .into_iter()
                .find(|a| a.name.ends_with(core_suffix))
            {
                let slug = id.to_ascii_lowercase().replace(['.', '_'], "-");
                ensure!(
                    item.name.starts_with(&format!("shinki-emu-core-{slug}-")),
                    "Unexpected package for {id}"
                );
                catalog
                    .cores
                    .push(asset(&producer.repo, &id, &producer.tag, item)?);
            }
        }
        Ok(catalog)
    }

    pub fn online_inputs(&self) -> impl Iterator<Item = &Input> {
        self.base
            .iter()
            .chain(&self.cores)
            .filter(|item| matches!(item, Input::Release { .. }))
    }

    pub async fn download(&self, client: &Client, parent: PathBuf) -> Result<PathBuf> {
        ensure!(
            self.online_inputs().next().is_some(),
            "No online resources selected"
        );
        // Keep the complete set together. A failed download drops the staging directory.
        let folder = tempfile::Builder::new()
            .prefix(if self.ohos {
                "ShinkiEMU-OHOS-"
            } else {
                "ShinkiEMU-iOS-"
            })
            .tempdir_in(parent)?;
        for item in self.online_inputs() {
            if let Input::Release { url, .. } = item {
                // Only catalog entries validated by asset() can reach this path.
                let name = url.rsplit('/').next().context("Missing asset name")?;
                item.resolve(client, folder.path().join(name)).await?;
            }
        }
        Ok(folder.keep())
    }

    pub async fn export(&self, client: &Client, out: PathBuf) -> Result<()> {
        let dir = tempfile::tempdir()?;
        let input = self.base.as_ref().context("Select a Manager base")?;
        let base = input
            .resolve(
                client,
                dir.path().join(format!("base.{}", self.extension())),
            )
            .await?;
        let info = shinki_emu_pack::verify(&base)?;
        let target = if self.ohos {
            "aarch64-unknown-linux-ohos"
        } else {
            "aarch64-apple-ios"
        };
        ensure!(
            info.target == target && info.bundled_cores == shinki_emu_pack::Selection::None,
            "Expected zero-core {target} base"
        );
        if let Input::Release { tag, .. } = input {
            ensure!(info.version == *tag, "Manager version mismatch");
        }
        ensure!(!self.cores.is_empty(), "Select a core");
        let mut core = Vec::new();
        for (index, item) in self.cores.iter().enumerate() {
            let path = item
                .resolve(client, dir.path().join(format!("{index}.zip")))
                .await
                .with_context(|| format!("Downloading {}", item.label()))?;
            core.push(path);
        }
        let staged = dir.path().join(format!("assembled.{}", self.extension()));
        shinki_emu_pack::assemble_unsigned(base, core, staged.clone())?;
        let receipt = shinki_emu_pack::verify(&staged)?;
        for item in &self.cores {
            if let Input::Release { id, .. } = item {
                ensure!(
                    receipt.cores.iter().any(|row| row.package_id == *id),
                    "Missing core {id}"
                );
            }
        }
        let mut file =
            tempfile::NamedTempFile::new_in(out.parent().context("Missing destination")?)?;
        std::io::copy(&mut fs::File::open(staged)?, &mut file)?;
        file.persist_noclobber(out)?;
        Ok(())
    }
}
