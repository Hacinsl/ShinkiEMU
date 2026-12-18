//! Shared per-extension Luau invocation. Only data traverses the owner boundary.
use crate::extensions::LocalExtension;
use mlua::{Lua, LuaSerdeExt, thread::ThreadStatus};
use serde_json::{Value, json};

pub struct Invocation {
    lua: Lua,
    coroutine: mlua::Thread,
    bindings: Vec<String>,
    remaining: usize,
    pub result: Option<Value>,
}

impl Invocation {
    /// Prepare an independent VM. Callers supply only the bindings authorized
    /// for the current root or nested invocation.
    pub fn open(entry: &LocalExtension, bindings: Vec<String>) -> mlua::Result<Self> {
        Self::start(entry, bindings, None, Value::Null)
    }

    pub fn start(
        entry: &LocalExtension,
        bindings: Vec<String>,
        service: Option<&str>,
        input: Value,
    ) -> mlua::Result<Self> {
        let method = match service {
            Some(s) => entry
                .provides
                .get(s)
                .ok_or_else(|| mlua::Error::runtime("service unavailable"))?
                .as_str(),
            None => "on_open",
        };
        let lua = Lua::new();
        lua.set_memory_limit(16 * 1024 * 1024)?;
        let interrupts = std::sync::atomic::AtomicUsize::new(0);
        lua.set_interrupt(move |_| {
            if interrupts.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 100_000 {
                return Err(mlua::Error::runtime("extension interrupt budget"));
            }
            Ok(mlua::VmState::Continue)
        });
        for key in ["os", "io", "debug", "loadstring", "require", "package"] {
            lua.globals().set(key, mlua::Value::Nil)?;
        }
        let core = lua.create_table()?;
        let services = lua.create_table()?;
        let wrap=lua.load("return function(name) return function(args) local result,err=coroutine.yield(name,args); if err then error(err) end; return result end end").eval::<mlua::Function>()?;
        for name in &bindings {
            let callback = wrap.call::<mlua::Function>(name.as_str())?;
            if let Some(id) = name.strip_prefix("service:") {
                services.set(id, callback)?;
            } else {
                core.set(name.as_str(), callback)?;
            }
        }
        services.set_readonly(true);
        lua.globals().set("services", services)?;
        core.set_readonly(true);
        lua.globals().set("core", core)?;
        lua.globals()
            .set("resources", lua.to_value(&entry.resources)?)?;
        let init = lua
            .load(&entry.source)
            .set_name(&entry.id)
            .set_mode(mlua::chunk::ChunkMode::Text)
            .into_function()?;
        let run = lua
            .load(
                r#"
            return function(init, cfg, method, input)
                return function()
                    local hooks = init()
                    if type(hooks) ~= "table" or hooks.on_text then
                        error("legacy text plugin requires migration")
                    end
                    if method == "on_open" then
                        if hooks.on_open then hooks.on_open(cfg) end
                        return
                    end
                    return hooks[method](input, cfg)
                end
            end
        "#,
            )
            .eval::<mlua::Function>()?;
        let handler = run.call::<mlua::Function>((
            init,
            lua.to_value(&entry.effective_configuration())?,
            method,
            lua.to_value(&input)?,
        ))?;
        let coroutine = lua.create_thread(handler)?;
        Ok(Self {
            lua,
            coroutine,
            bindings,
            remaining: 160,
            result: None,
        })
    }

    pub fn resume(&mut self, reply: Result<Value, String>) -> mlua::Result<Option<Value>> {
        let args = match reply {
            Ok(v) => (self.lua.to_value(&v)?, None),
            Err(e) => (mlua::Value::Nil, Some(e)),
        };
        let (event, args) = self.coroutine.resume::<(mlua::Value, mlua::Value)>(args)?;
        if self.coroutine.status() == ThreadStatus::Finished {
            let result: Value = self.lua.from_value(event)?;
            if serde_json::to_vec(&result)
                .map_err(mlua::Error::external)?
                .len()
                > 2 * 1024 * 1024
            {
                return Err(mlua::Error::runtime("oversized service result"));
            }
            self.result = Some(result);
            return Ok(None);
        }
        let name: String = self.lua.from_value(event)?;
        if self.remaining == 0 || !self.bindings.contains(&name) {
            return Err(mlua::Error::runtime("callback unavailable"));
        }
        self.remaining -= 1;
        let args: Value = self.lua.from_value(args)?;
        if serde_json::to_vec(&args)
            .map_err(mlua::Error::external)?
            .len()
            > 65536
        {
            return Err(mlua::Error::runtime("oversized callback payload"));
        }
        Ok(Some(json!({"name":name,"args":args})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::{TEXT_SERVICE, official_translation};
    #[test]
    fn service_yields_and_returns_opaque_ids() {
        let batch = json!({"items":[{"id":"18446744073709551615","text":"原文","kind":1}]});
        let mut vm = Invocation::start(
            &official_translation(),
            vec!["host.translate".into()],
            Some(TEXT_SERVICE),
            batch,
        )
        .unwrap();
        let call = vm.resume(Ok(Value::Null)).unwrap().unwrap();
        assert_eq!(call["args"]["text"], "原文");
        assert!(vm.resume(Ok(json!("译文"))).unwrap().is_none());
        assert_eq!(vm.result, Some(json!({"18446744073709551615":"译文"})));
    }
    #[test]
    fn false_is_a_result_and_legacy_text_is_rejected() {
        let mut entry = official_translation();
        entry.source = "return {translate=function() return false end}".into();
        let mut vm = Invocation::start(&entry, vec![], Some(TEXT_SERVICE), Value::Null).unwrap();
        assert!(vm.resume(Ok(Value::Null)).unwrap().is_none());
        assert_eq!(vm.result, Some(json!(false)));
        for code in ["return function() end", "return {on_text=function() end}"] {
            entry.source = code.into();
            assert!(
                Invocation::open(&entry, vec![])
                    .unwrap()
                    .resume(Ok(Value::Null))
                    .is_err()
            );
        }
    }
}

/// A single request owns its continuation stack. A nested service never re-enters
/// the blocked VM. Only calls to the host or core leave this dispatcher.
pub struct Dispatch {
    stack: Vec<(String, Invocation)>,
    bindings: Vec<String>,
    budget: usize,
    pub result: Option<Value>,
}

impl Dispatch {
    pub fn new(
        entry: &LocalExtension,
        entries: &[LocalExtension],
        mut bindings: Vec<String>,
        service: Option<&str>,
        input: Value,
    ) -> mlua::Result<Self> {
        bindings.retain(|name| !name.starts_with("service:"));
        for name in entries
            .iter()
            .filter(|e| e.enabled)
            .flat_map(|e| e.provides.keys())
        {
            bindings.push(format!("service:{name}"));
        }
        let vm = Invocation::start(entry, bindings.clone(), service, input)?;
        Ok(Self {
            stack: vec![(entry.id.clone(), vm)],
            bindings,
            budget: 192,
            result: None,
        })
    }

    pub fn resume(
        &mut self,
        entries: &[LocalExtension],
        mut reply: Result<Value, String>,
    ) -> mlua::Result<Option<Value>> {
        while let Some((_id, vm)) = self.stack.last_mut() {
            #[cfg(not(target_arch = "wasm32"))]
            if !entries.iter().any(|e| e.id == *_id && e.active()) {
                return Err(mlua::Error::runtime("extension disabled"));
            }
            let Some(call) = vm.resume(reply)? else {
                let value = vm.result.take().unwrap_or(Value::Null);
                self.stack.pop();
                if self.stack.is_empty() {
                    self.result = Some(value);
                    return Ok(None);
                }
                reply = Ok(value);
                continue;
            };
            self.budget = self
                .budget
                .checked_sub(1)
                .ok_or_else(|| mlua::Error::runtime("service call budget"))?;
            let Some(service) = call["name"]
                .as_str()
                .and_then(|s| s.strip_prefix("service:"))
            else {
                return Ok(Some(call));
            };
            let mut providers = entries
                .iter()
                .filter(|e| e.enabled && e.provides.contains_key(service));
            let provider = providers
                .next()
                .ok_or_else(|| mlua::Error::runtime("missing provider"))?;
            if providers.next().is_some() {
                return Err(mlua::Error::runtime("ambiguous provider"));
            }
            if self.stack.len() >= 8 || self.stack.iter().any(|(id, _)| id == &provider.id) {
                return Err(mlua::Error::runtime("recursive service call"));
            }
            let child = Invocation::start(
                provider,
                self.bindings.clone(),
                Some(service),
                call["args"].clone(),
            )?;
            self.stack.push((provider.id.clone(), child));
            reply = Ok(Value::Null)
        }
        Err(mlua::Error::runtime("invocation finished"))
    }
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    #[test]
    fn nested_service_returns_false_and_rejects_cycles() {
        let make = |id: &str, code: &str| LocalExtension {
            id: id.into(),
            enabled: true,
            provides: [(id.into(), "run".into())].into(),
            source: code.into(),
            ..Default::default()
        };
        let mut list = [
            make("a", "return {run=function() return services.b({}) end}"),
            make("b", "return {run=function() return false end}"),
        ];
        let mut vm = Dispatch::new(&list[0], &list, vec![], Some("a"), Value::Null).unwrap();
        assert!(vm.resume(&list, Ok(Value::Null)).unwrap().is_none());
        assert_eq!(vm.result, Some(json!(false)));
        list[1].source = "return {run=function() return services.a({}) end}".into();
        let mut vm = Dispatch::new(&list[0], &list, vec![], Some("a"), Value::Null).unwrap();
        assert!(vm.resume(&list, Ok(Value::Null)).is_err());
    }
}
