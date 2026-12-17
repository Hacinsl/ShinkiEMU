//! Shared per-extension Luau invocation. Only data traverses the owner boundary.
use crate::extensions::LocalExtension;
use mlua::{Lua, LuaSerdeExt, thread::ThreadStatus};
use serde_json::{Value, json};

pub struct Invocation {
    lua: Lua,
    coroutine: mlua::Thread,
    bindings: Vec<String>,
    remaining: usize,
}

impl Invocation {
    /// Prepare an independent VM. Callers supply only the bindings authorized
    /// for the current root or nested invocation.
    pub fn open(entry: &LocalExtension, bindings: Vec<String>) -> mlua::Result<Self> {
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
        let wrap=lua.load("return function(name) return function(args) local result,err=coroutine.yield(name,args); if err then error(err) end; return result end end").eval::<mlua::Function>()?;
        for name in &bindings {
            core.set(name.as_str(), wrap.call::<mlua::Function>(name.as_str())?)?;
        }
        core.set_readonly(true);
        lua.globals().set("core", core)?;
        lua.globals()
            .set("resources", lua.to_value(&entry.resources)?)?;
        let init = lua
            .load(&entry.source)
            .set_name(&entry.id)
            .set_mode(mlua::chunk::ChunkMode::Text)
            .into_function()?;
        let run=lua.load("return function(init,cfg) return function() local hooks=init(); if type(hooks)=='table' and hooks.on_open then hooks.on_open(cfg) end end end").eval::<mlua::Function>()?;
        let handler = run.call::<mlua::Function>((init, lua.to_value(&entry.configuration)?))?;
        let coroutine = lua.create_thread(handler)?;
        Ok(Self {
            lua,
            coroutine,
            bindings,
            remaining: 32,
        })
    }

    pub fn resume(&mut self, reply: Result<Value, String>) -> mlua::Result<Option<Value>> {
        let args = match reply {
            Ok(v) => (self.lua.to_value(&v)?, None),
            Err(e) => (mlua::Value::Nil, Some(e)),
        };
        let (name, args) = self
            .coroutine
            .resume::<(Option<String>, mlua::Value)>(args)?;
        if self.coroutine.status() == ThreadStatus::Finished {
            return Ok(None);
        }
        let name = name.ok_or_else(|| mlua::Error::runtime("missing callback name"))?;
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
