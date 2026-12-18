//! One Emscripten instance per extension worker. No game directory is mounted.
#[cfg(target_os = "emscripten")]
mod worker {
    use serde_json::{Value, json};
    use shinki_emu_manager_core::{
        extensions::{Catalog, LocalExtension},
        luau::Dispatch,
    };
    use std::{cell::RefCell, fs};
    thread_local! {static ACTIVE:RefCell<Option<(Dispatch,Vec<LocalExtension>)>>=const{RefCell::new(None)};}
    fn event() -> Result<Value, String> {
        let raw = fs::read("/request.json").map_err(|e| e.to_string())?;
        let req: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        let id = req["id"].as_str().unwrap_or("");
        match req["op"].as_str() {
            Some("catalog") => {
                let bytes = fs::read("/data").map_err(|e| e.to_string())?;
                Ok(json!(Catalog::select(&bytes, id)?))
            }
            Some("install") => {
                let bytes = fs::read("/data").map_err(|e| e.to_string())?;
                let old: Vec<LocalExtension> =
                    serde_json::from_value(req["old"].clone()).map_err(|e| e.to_string())?;
                Ok(json!(LocalExtension::install(
                    id,
                    &bytes,
                    req["sha256"].as_str(),
                    &old
                )?))
            }
            Some("official") => Ok(json!(
                shinki_emu_manager_core::extensions::official_translation()
            )),
            Some("start") => {
                let ext: LocalExtension =
                    serde_json::from_value(req["extension"].clone()).map_err(|e| e.to_string())?;
                if !ext.enabled {
                    return Err("extension disabled".into());
                }
                let names =
                    serde_json::from_value(req["names"].clone()).map_err(|e| e.to_string())?;
                let entries: Vec<LocalExtension> = serde_json::from_value(
                    req.get("entries").cloned().unwrap_or_else(|| json!([])),
                )
                .map_err(|e| e.to_string())?;
                let mut vm = Dispatch::new(
                    &ext,
                    &entries,
                    names,
                    req["service"].as_str(),
                    req["input"].clone(),
                )
                .map_err(|e| e.to_string())?;
                let call = vm
                    .resume(&entries, Ok(Value::Null))
                    .map_err(|e| e.to_string())?;
                if let Some(result) = vm.result.take() {
                    ACTIVE.set(None);
                    return Ok(json!({"done":true,"value":result}));
                }
                ACTIVE.set(Some((vm, entries)));
                Ok(json!(call))
            }
            Some("reply") => ACTIVE.with_borrow_mut(|vm| {
                let (vm, entries) = vm.as_mut().ok_or("extension is not running")?;
                let res = if let Some(failure) = req["error"].as_str() {
                    Err(failure.into())
                } else {
                    Ok(req["value"].clone())
                };
                vm.resume(entries, res)
                    .map(|call| match vm.result.take() {
                        Some(value) => json!({"done":true,"value":value}),
                        None => json!(call),
                    })
                    .map_err(|e| e.to_string())
            }),
            _ => Err("unknown extension operation".into()),
        }
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn dispatch() -> i32 {
        let (result, code) = match event() {
            Ok(v) => (v, 0),
            Err(reason) => (json!(reason), 1),
        };
        if fs::write("/response.json", result.to_string()).is_err() {
            return 2;
        }
        code
    }
}
fn main() {}
