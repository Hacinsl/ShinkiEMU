#[path = "assembly_inputs.rs"]
mod inputs;

use super::{ManagerController, Wiring};
use anyhow::{Context, Result, ensure};
use inputs::{Catalog, Input, Plan};
use parking_lot::Mutex;
use shinki_emu_manager_ui_slint::{Assembly, AssemblyItem, ManagerWindow, tr};
use slint::{ComponentHandle, Model};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

#[derive(Clone, Default)]
struct State {
    catalog: Catalog,
    plan: Plan,
    output: Option<PathBuf>,
}

impl State {
    fn show(&self, window: &ManagerWindow, titles: &BTreeMap<String, String>) {
        let ui = window.global::<Assembly>();
        ui.set_ohos(self.plan.ohos);
        ui.set_base(
            self.plan
                .base
                .as_ref()
                .map(|base| match base {
                    Input::Local(path) => path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    Input::Release { .. } => base.label(),
                })
                .unwrap_or_default()
                .into(),
        );
        ui.set_count(self.plan.cores.len() as i32);
        ui.set_downloadable(self.plan.online_inputs().next().is_some());
        ui.set_exported(self.output.is_some());
        let versions = self
            .catalog
            .bases
            .iter()
            .map(|base| slint::SharedString::from(base.label()))
            .collect::<Vec<_>>();
        ui.set_versions(versions.as_slice().into());
        let cores = self
            .catalog
            .cores
            .iter()
            .map(|item| {
                let (label, detail) = match item {
                    Input::Local(path) => (
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                        item.label(),
                    ),
                    Input::Release { id, tag, .. } => {
                        (titles.get(id).unwrap_or(id).clone(), tag.clone())
                    }
                };
                AssemblyItem {
                    label: label.into(),
                    detail: detail.into(),
                    selected: self.plan.cores.contains(item),
                }
            })
            .collect::<Vec<_>>();
        ui.set_cores(cores.as_slice().into());
    }

    async fn refresh(&mut self, loading: bool) -> Result<Vec<String>> {
        let local_only = loading
            && self
                .plan
                .base
                .iter()
                .chain(&self.plan.cores)
                .all(|i| matches!(i, Input::Local(_)));
        let catalog = if local_only {
            Catalog::default()
        } else {
            self.plan.catalog(&inputs::client()?).await?
        };
        Ok(self.apply_catalog(catalog, loading))
    }

    fn apply_catalog(&mut self, mut catalog: Catalog, loading: bool) -> Vec<String> {
        // Imported URLs are usable only if the entire record matches the official list.
        let mut changed = Vec::new();
        if let Some(base @ Input::Release { .. }) = &self.plan.base
            && !catalog.bases.contains(base)
        {
            changed.push(format!("Manager {}", base.label()));
            self.plan.base = None;
        } else if self.plan.base.is_none() && !loading {
            self.plan.base = catalog.bases.first().cloned();
        }
        self.plan.cores.retain(|core| match core {
            Input::Local(_) => {
                catalog.cores.push(core.clone());
                true
            }
            Input::Release { id, .. } if !catalog.cores.contains(core) => {
                changed.push(id.clone());
                false
            }
            _ => true,
        });
        self.catalog = catalog;
        changed
    }
}

enum Job {
    Refresh,
    Load(PathBuf),
    Save(PathBuf),
    Download(PathBuf),
    Export(PathBuf),
}

fn refresh_message(changed: Vec<String>, message: &str) -> String {
    if changed.is_empty() {
        message.to_owned()
    } else {
        format!(
            "{} {}",
            tr!("以下版本已变更或不可用，请重新选择"),
            changed.join(", ")
        )
    }
}

impl Job {
    async fn run(self, state: &mut State) -> Result<String> {
        match self {
            Self::Refresh => Ok(refresh_message(
                state.refresh(false).await?,
                tr!("发布列表已更新"),
            )),
            Self::Load(path) => {
                ensure!(
                    fs::metadata(&path)?.len() <= 1024 * 1024,
                    "Profile too large"
                );
                state.plan = serde_json::from_slice(&fs::read(path)?)?;
                Ok(refresh_message(
                    state.refresh(true).await?,
                    tr!("已载入配置"),
                ))
            }
            Self::Save(path) => {
                ensure!(
                    path.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json")),
                    "Expected .json"
                );
                let mut file =
                    tempfile::NamedTempFile::new_in(path.parent().context("Missing destination")?)?;
                serde_json::to_writer_pretty(&mut file, &state.plan)?;
                file.persist(&path)?;
                Ok(tr!("已保存配置").to_string())
            }
            Self::Download(parent) => {
                let folder = state.plan.download(&inputs::client()?, parent).await?;
                let message = format!("{} {}", tr!("资源已下载并校验"), folder.display());
                state.output = Some(folder);
                Ok(message)
            }
            Self::Export(path) => {
                state.plan.export(&inputs::client()?, path.clone()).await?;
                state.output = path.parent().map(PathBuf::from);
                Ok(format!("{} {}", tr!("已导出，待外部签名"), path.display()))
            }
        }
    }
}

pub(super) fn install<C: ManagerController>(wiring: &Wiring<C>, window: &ManagerWindow) {
    let ui = window.global::<Assembly>();
    ui.set_available(true);
    let weak = window.as_weak();
    let controller = wiring.controller.clone();
    let mut ohos = State::default();
    ohos.plan.ohos = true;
    let states = Arc::new(Mutex::new([State::default(), ohos]));
    let version_window = window.as_weak();
    ui.on_select_version(move |version| {
        if let Some(window) = version_window.upgrade() {
            let ui = window.global::<Assembly>();
            if let Some(index) = ui.get_versions().iter().position(|item| item == version) {
                ui.invoke_action("version".into(), index as i32);
            }
        }
    });
    ui.on_action(move |action, index| {
        let Some(window) = weak.upgrade() else { return };
        let ui = window.global::<Assembly>();
        if ui.get_busy() {
            return;
        }
        let mut next = states.lock()[usize::from(ui.get_ohos())].clone();
        let index = index as usize;
        let ext = next.plan.extension();
        let dialog = rfd::FileDialog::new();
        let profile = || rfd::FileDialog::new().add_filter("ShinkiEMU", &["json"]);
        let job = match action.as_str() {
            "platform" => {
                if index > 1 || next.plan.ohos == (index == 1) {
                    return;
                }
                let cached = states.lock()[index].clone();
                cached.show(&window, &controller.borrow().assembly_titles());
                ui.set_status(Default::default());
                ui.set_failed(false);
                return;
            }
            "version" => {
                next.plan.base = next.catalog.bases.get(index).cloned();
                None
            }
            "base" => {
                let Some(path) = dialog.add_filter("Manager", &[ext]).pick_file() else {
                    return;
                };
                next.plan.base = Some(Input::Local(path));
                None
            }
            "local" => {
                let Some(files) = dialog.add_filter("ZIP", &["zip"]).pick_files() else {
                    return;
                };
                for path in files {
                    let item = Input::Local(path);
                    if !next.catalog.cores.contains(&item) {
                        next.catalog.cores.push(item.clone());
                    }
                    if !next.plan.cores.contains(&item) {
                        next.plan.cores.push(item);
                    }
                }
                None
            }
            "all" => {
                if next.plan.cores.len() == next.catalog.cores.len() {
                    next.plan.cores.clear();
                } else {
                    next.plan.cores.clone_from(&next.catalog.cores);
                }
                None
            }
            "toggle" => {
                let Some(item) = next.catalog.cores.get(index) else {
                    return;
                };
                if next.plan.cores.contains(item) {
                    next.plan.cores.retain(|i| i != item);
                } else {
                    next.plan.cores.push(item.clone());
                }
                None
            }
            "refresh" => Some(Job::Refresh),
            "save" => profile()
                .set_file_name("ShinkiEMU.json")
                .save_file()
                .map(Job::Save),
            "load" => profile().pick_file().map(Job::Load),
            "download" => dialog.pick_folder().map(Job::Download),
            "export" => dialog
                .add_filter("Manager", &[ext])
                .set_file_name(format!("ShinkiEMU-unsigned.{ext}"))
                .save_file()
                .map(|path| Job::Export(path.with_extension(ext))),
            "open" => {
                if let Some(dir) = next.output.as_deref()
                    && let Err(error) = crate::platform::open_path(dir)
                {
                    ui.set_status(error.into());
                    ui.set_failed(true);
                }
                return;
            }
            _ => return,
        };
        let titles = controller.borrow().assembly_titles();
        if job.is_none() && matches!(action.as_str(), "save" | "load" | "export" | "download") {
            return;
        }
        if !matches!(job, Some(Job::Save(_))) {
            next.output = None;
        }
        ui.set_failed(false);
        let Some(job) = job else {
            ui.set_status(Default::default());
            next.show(&window, &titles);
            states.lock()[usize::from(ui.get_ohos())] = next;
            return;
        };
        ui.set_busy(true);
        ui.set_status(
            match &job {
                Job::Refresh => tr!("正在获取发布列表…"),
                Job::Download(_) => tr!("正在下载并校验资源…"),
                Job::Export(_) => tr!("正在准备资源并装配…"),
                _ => tr!("处理中…"),
            }
            .into(),
        );
        let weak = weak.clone();
        let states = states.clone();
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|rt| rt.block_on(job.run(&mut next)));
            let _ = weak.upgrade_in_event_loop(move |window| {
                let ui = window.global::<Assembly>();
                ui.set_busy(false);
                match result {
                    Ok(message) => {
                        next.show(&window, &titles);
                        states.lock()[usize::from(ui.get_ohos())] = next;
                        ui.set_status(message.into());
                    }
                    Err(error) => {
                        ui.set_failed(true);
                        ui.set_status(format!("{error:#}").into());
                    }
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_requires_exact_published_inputs() {
        let release = Input::Release {
            id: "demo".into(),
            tag: "1.0.0".into(),
            digest: "sha256:original".into(),
            url: "https://example.org/demo.zip".into(),
        };
        let local = Input::Local("other.zip".into());
        let mut state = State::default();
        state.plan.cores = vec![release.clone(), local.clone()];
        let mut catalog = Catalog {
            bases: vec![],
            cores: vec![release],
        };
        assert!(state.apply_catalog(catalog.clone(), true).is_empty());
        assert_eq!(state.plan.cores.len(), 2);
        if let Input::Release { digest, .. } = &mut catalog.cores[0] {
            *digest = "sha256:changed".into();
        }
        assert_eq!(state.apply_catalog(catalog, true), ["demo"]);
        assert!(state.plan.cores == [local]);
    }
}
