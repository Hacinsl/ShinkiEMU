//! Project plugin declarations into the existing cross-platform config editor.
pub use shinki_emu_manager_core::extensions::LocalExtension;
use shinki_emu_manager_ui_slint::{ConfigField, ManagerWindow, Settings};
use slint::{ComponentHandle, SharedString, VecModel};
use std::rc::Rc;

pub fn present(w: &ManagerWindow, plugins: &[LocalExtension]) {
    let mut fields = Vec::new();
    for plugin in plugins.iter().filter(|p| p.enabled) {
        let effective = plugin.effective_configuration();
        for f in plugin.settings() {
            let v = &effective[&f.id];
            let value = v
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| v.to_string());
            let display = f
                .options
                .iter()
                .find(|o| o.value == value)
                .map_or(value.as_str(), |o| o.label.as_str());
            let opts = |labels: bool| {
                Rc::new(VecModel::from(
                    f.options
                        .iter()
                        .map(|o| {
                            SharedString::from(if labels {
                                o.label.as_str()
                            } else {
                                o.value.as_str()
                            })
                        })
                        .collect::<Vec<_>>(),
                ))
            };
            fields.push(ConfigField {
                group: plugin.id.as_str().into(),
                key: format!("{}/{}", plugin.id, f.id).into(),
                label: f.label.as_str().into(),
                description: f.description.as_str().into(),
                kind: f.kind.as_str().into(),
                value: value.as_str().into(),
                display_value: display.into(),
                options: opts(true).into(),
                option_values: opts(false).into(),
                overridden: plugin.configuration.get(&f.id).is_some(),
                ..Default::default()
            });
        }
    }
    w.global::<Settings>()
        .set_extension_fields(Rc::new(VecModel::from(fields)).into());
}

pub fn change(
    entries: &mut [LocalExtension],
    key: &str,
    value: Option<&str>,
) -> Result<usize, String> {
    let (plugin, field) = key.split_once('/').ok_or("invalid extension field")?;
    let i = entries
        .iter()
        .position(|p| p.id == plugin && p.enabled)
        .ok_or("extension unavailable")?;
    entries[i].change_setting(field, value)?;
    Ok(i)
}
