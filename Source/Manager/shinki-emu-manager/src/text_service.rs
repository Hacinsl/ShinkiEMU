use crossbeam_channel::{Sender, bounded};
use mlua::LuaSerdeExt;
use parking_lot::{Condvar, Mutex};
use shinki_emu_abi as abi;
use shinki_emu_manager_core::{
    extensions::LocalExtension,
    model::{FamilyError, FamilyResult},
};
use shinki_emu_translation::{
    AsyncTranslationService, SecretResolver, TranslationClient, TranslationPoll,
    TranslationProfile, TranslationSegment, TranslationSession,
};
use std::{
    ffi::c_void,
    sync::{
        Arc, LazyLock, Weak,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

const MAX_ITEMS: usize = 128;
const MAX_TEXT: usize = 1024 * 1024;
const TRANSLATION_LUA: &str =
    "return function(item, config) return shinki.translate(item.text, item.kind) end";
#[derive(Clone)]
struct Item {
    id: u64,
    kind: u32,
    text: String,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    session: u64,
    context: u64,
    request: u64,
}
struct Completed {
    key: Key,
    bytes: Vec<u8>,
    ranges: Vec<abi::TextRange>,
}
struct Pending {
    key: Key,
    finished: Option<FamilyResult<Completed>>,
}
struct State {
    epoch: u64,
    context: AtomicU64,
    request: AtomicU64,
    retired: AtomicU64,
    closed: AtomicBool,
    active: AtomicUsize,
    pending: Mutex<Option<Pending>>,
    changed: Condvar,
    provider: Option<AsyncTranslationService<dyn SecretResolver>>,
    extensions: Vec<LocalExtension>,
    callbacks: Mutex<Option<shinki_emu_core_host::callbacks::CallQueue>>,
    queue: Sender<Job>,
}
enum Job {
    Open(Arc<State>),
    Text(Arc<State>, Key, Vec<Item>),
    Stop,
}
struct Worker {
    sender: Sender<Job>,
    thread: Mutex<Option<JoinHandle<()>>>,
    handle: tokio::runtime::Handle,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.sender.send(Job::Stop);
        if let Some(thread) = self.thread.get_mut().take() {
            let _ = thread.join();
        }
    }
}
static WORKER: LazyLock<Mutex<Weak<Worker>>> = LazyLock::new(|| Mutex::new(Weak::new()));
fn worker() -> FamilyResult<Arc<Worker>> {
    let mut shared = WORKER.lock();
    if let Some(worker) = shared.upgrade() {
        return Ok(worker);
    }
    let (sender, receiver) = bounded(64);
    let (ready, initialized) = bounded(1);
    let thread = std::thread::Builder::new()
        .name("shinki-extensions-luau".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
            {
                Ok(v) => v,
                Err(_) => {
                    let _ = ready.send(Err(error("SHINKI_EMU_EXTENSION_RUNTIME")));
                    return;
                }
            };
            let lua = mlua::Lua::new();
            if lua.set_memory_limit(64 * 1024 * 1024).is_err() {
                let _ = ready.send(Err(error("SHINKI_EMU_EXTENSION_MEMORY")));
                return;
            }
            let _ = ready.send(Ok(runtime.handle().clone()));
            let mut compiled = None;
            while let Ok(job) = receiver.recv() {
                let (state, key, items) = match job {
                    Job::Stop => break,
                    Job::Text(s, k, i) => (s, k, i),
                    Job::Open(s) => {
                        let key = Key {
                            session: s.epoch,
                            context: 1,
                            request: 0,
                        };
                        (s, key, Vec::new())
                    }
                };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    execute(&lua, &runtime, &state, key, items, &mut compiled)
                }))
                .unwrap_or_else(|_| Err(error("SHINKI_EMU_EXTENSION_PANIC")));
                let mut pending = state.pending.lock();
                if let Some(pending) = pending.as_mut().filter(|pending| pending.key == key) {
                    pending.finished = Some(result);
                }
                state.active.fetch_sub(1, Ordering::AcqRel);
                state.changed.notify_all();
            }
        })
        .map_err(|_| error("SHINKI_EMU_EXTENSION_THREAD"))?;
    let handle = initialized
        .recv()
        .map_err(|_| error("SHINKI_EMU_EXTENSION_THREAD"))??;
    let worker = Arc::new(Worker {
        sender,
        thread: Mutex::new(Some(thread)),
        handle,
    });
    *shared = Arc::downgrade(&worker);
    Ok(worker)
}
#[derive(Clone)]
pub(crate) struct TextReplacementBridge {
    state: Arc<State>,
    _worker: Arc<Worker>,
}
impl TextReplacementBridge {
    pub(crate) fn new(
        epoch: u64,
        profile: Option<TranslationProfile>,
        secrets: Arc<dyn SecretResolver>,
        mut extensions: Vec<LocalExtension>,
    ) -> FamilyResult<Self> {
        let worker = worker()?;
        let provider = if let Some(profile) = profile {
            profile
                .validate()
                .map_err(|_| error("SHINKI_EMU_TEXT_PROFILE"))?;
            extensions.insert(
                0,
                LocalExtension {
                    id: "builtin-translation".into(),
                    enabled: true,
                    source: TRANSLATION_LUA.into(),
                    configuration: serde_json::json!({}),
                    ..Default::default()
                },
            );
            Some(AsyncTranslationService::new(
                Arc::new(TranslationSession::new(Arc::new(
                    TranslationClient::new(profile, secrets)
                        .map_err(|_| error("SHINKI_EMU_TEXT_PROVIDER"))?,
                ))),
                worker.handle.clone(),
            ))
        } else {
            None
        };
        extensions.retain(|entry| entry.enabled);
        Ok(Self {
            state: Arc::new(State {
                epoch,
                context: AtomicU64::new(0),
                request: AtomicU64::new(0),
                retired: AtomicU64::new(0),
                closed: AtomicBool::new(false),
                active: AtomicUsize::new(0),
                pending: Mutex::new(None),
                changed: Condvar::new(),
                provider,
                extensions,
                callbacks: Mutex::new(None),
                queue: worker.sender.clone(),
            }),
            _worker: worker,
        })
    }
    pub(crate) fn bind_callbacks(&self, queue: Option<shinki_emu_core_host::callbacks::CallQueue>) {
        *self.state.callbacks.lock() = queue;
        if self
            .state
            .extensions
            .iter()
            .any(|e| e.id != "builtin-translation")
        {
            self.state.active.fetch_add(1, Ordering::AcqRel);
            if self
                .state
                .queue
                .try_send(Job::Open(self.state.clone()))
                .is_err()
            {
                self.state.active.fetch_sub(1, Ordering::AcqRel);
            }
        }
    }
    pub(crate) fn sink(&self) -> abi::TextService {
        abi::TextService {
            context: Arc::as_ptr(&self.state).cast_mut().cast(),
            request: Some(request),
            acknowledge: Some(acknowledge),
            invalidate: Some(invalidate),
        }
    }
    pub(crate) fn async_sink(&self) -> abi::AsyncTextServiceV1 {
        abi::AsyncTextServiceV1 {
            version: 1,
            size: std::mem::size_of::<abi::AsyncTextServiceV1>() as u32,
            context: Arc::as_ptr(&self.state).cast_mut().cast(),
            submit: Some(submit),
            poll: Some(poll),
            cancel: Some(cancel_request),
            acknowledge: Some(acknowledge),
            invalidate: Some(invalidate),
        }
    }
    pub(crate) fn cancel(&self) {
        self.state.closed.store(true, Ordering::Release);
        self.state.pending.lock().take();
        self.state.changed.notify_all();
    }
    pub(crate) fn close(&self) -> FamilyResult<()> {
        self.state.closed.store(true, Ordering::Release);
        let mut pending = self.state.pending.lock();
        pending.take();
        self.state.changed.notify_all();
        while self.state.active.load(Ordering::Acquire) != 0 {
            self.state.changed.wait(&mut pending);
        }
        self.state.provider.as_ref().map_or(Ok(()), |provider| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| provider.reset()))
                .map_err(|_| error("SHINKI_EMU_TEXT_PROVIDER_PANIC"))
        })
    }
}
fn stale_context(state: &State, key: Key) -> bool {
    state.closed.load(Ordering::Acquire)
        || state.epoch != key.session
        || state.context.load(Ordering::Acquire) != key.context
}
fn cancelled(state: &State, key: Key) -> bool {
    if key.request == 0 {
        return state.closed.load(Ordering::Acquire)
            || state.context.load(Ordering::Acquire) > key.context;
    }
    stale_context(state, key) || state.request.load(Ordering::Acquire) != key.request
}
struct CompiledScripts {
    epoch: u64,
    chunks: Vec<(mlua::Function, mlua::Value)>,
}
fn invoke_core(
    state: &State,
    key: Key,
    tx: &std::sync::mpsc::SyncSender<shinki_emu_core_host::callbacks::Call>,
    name: &str,
    payload: serde_json::Value,
) -> mlua::Result<serde_json::Value> {
    use std::sync::mpsc::{RecvTimeoutError, sync_channel};

    let args = serde_json::to_vec(&payload).map_err(mlua::Error::external)?;
    if args.len() > abi::CALLBACK_MAX_BYTES || cancelled(state, key) {
        return Err(mlua::Error::runtime("callback unavailable"));
    }
    let (reply, rx) = sync_channel(1);
    tx.try_send(shinki_emu_core_host::callbacks::Call {
        method: name.to_owned(),
        parent: key.request,
        epoch: key.context,
        args,
        reply,
    })
    .map_err(|_| mlua::Error::runtime("callback queue unavailable"))?;
    // Only the script worker waits. Never block the session owner.
    let deadline = std::time::Instant::now() + Duration::from_millis(500);
    loop {
        if cancelled(state, key) || std::time::Instant::now() >= deadline {
            return Err(mlua::Error::runtime("callback expired"));
        }
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(Ok(bytes)) => {
                let result: serde_json::Value =
                    serde_json::from_slice(&bytes).map_err(mlua::Error::external)?;
                return Ok(result);
            }
            Err(RecvTimeoutError::Timeout) => continue,
            _ => return Err(mlua::Error::runtime("callback rejected")),
        }
    }
}
fn on_open(state: &State, key: Key, entry: &LocalExtension) -> mlua::Result<()> {
    let queue = state.callbacks.lock().clone();
    let names = queue
        .as_ref()
        .map(|q| {
            q.methods
                .iter()
                .filter(|m| m.version == 1)
                .map(|m| m.name.clone())
                .collect()
        })
        .unwrap_or_default();
    let mut invocation = shinki_emu_manager_core::luau::Invocation::open(entry, names)?;
    let mut reply = Ok(serde_json::Value::Null);
    while entry.active() && !cancelled(state, key) {
        let Some(call) = invocation.resume(reply)? else {
            break;
        };
        let q = queue
            .as_ref()
            .ok_or_else(|| mlua::Error::runtime("callback unavailable"))?;
        let name = call["name"]
            .as_str()
            .ok_or_else(|| mlua::Error::runtime("invalid binding"))?;
        if !entry.active() {
            break;
        }
        reply = invoke_core(state, key, &q.tx, name, call["args"].clone())
            .map_err(|err| err.to_string());
    }
    Ok(())
}
fn execute(
    lua: &mlua::Lua,
    runtime: &tokio::runtime::Runtime,
    state: &Arc<State>,
    key: Key,
    mut items: Vec<Item>,
    compiled: &mut Option<CompiledScripts>,
) -> FamilyResult<Completed> {
    if cancelled(state, key) {
        return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
    }
    if key.request == 0 {
        for extension in &state.extensions {
            if extension.id != "builtin-translation"
                && extension.active()
                && on_open(state, key, extension).is_err()
            {
                tracing::warn!(extension=%extension.id,"Extension activation failed");
            }
        }
        return Ok(Completed {
            key,
            bytes: Vec::new(),
            ranges: Vec::new(),
        });
    }
    let cancellation = state.clone();
    let interrupts = AtomicUsize::new(0);
    lua.set_interrupt(move |_| {
        if cancelled(&cancellation, key) || interrupts.fetch_add(1, Ordering::Relaxed) > 100_000 {
            Err(mlua::Error::RuntimeError(
                "SHINKI_EMU_TEXT_CANCELLED".into(),
            ))
        } else {
            Ok(mlua::VmState::Continue)
        }
    });
    let native_error = Mutex::new(None);
    let speaker = items
        .iter()
        .find(|item| item.kind == abi::TEXT_SPEAKER)
        .map(|item| item.text.clone());
    let sequence = AtomicUsize::new(0);
    let result = lua.scope(|scope| {
        if compiled
            .as_ref()
            .is_none_or(|compiled| compiled.epoch != state.epoch)
        {
            let chunks = state
                .extensions
                .iter()
                .map(|extension| {
                    Ok((
                        lua.load(&extension.source)
                            .set_name(&extension.id)
                            .into_function()?,
                        lua.to_value(&extension.configuration)?,
                    ))
                })
                .collect::<mlua::Result<Vec<_>>>()?;
            *compiled = Some(CompiledScripts {
                epoch: state.epoch,
                chunks,
            });
        }
        let api = lua.create_table()?;
        let translate = scope.create_function(|_, (text, kind): (String, Option<u32>)| {
            let provider = state.provider.as_ref().ok_or_else(|| {
                mlua::Error::RuntimeError("SHINKI_EMU_TEXT_PROFILE_REQUIRED".into())
            })?;
            let id = format!(
                "{}:{}:{}:{}",
                key.session,
                key.context,
                key.request,
                sequence.fetch_add(1, Ordering::Relaxed)
            );
            let translated = runtime
                .block_on(async {
                    if cancelled(state, key) {
                        return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
                    }
                    provider
                        .submit(
                            &id,
                            TranslationSegment {
                                text,
                                speaker: speaker
                                    .clone()
                                    .filter(|_| kind != Some(abi::TEXT_SPEAKER)),
                                ruby: None,
                            },
                        )
                        .map_err(|_| error("SHINKI_EMU_TEXT_REQUEST"))?;
                    let mut poll_ms = 5_u64;
                    loop {
                        if cancelled(state, key) {
                            let _ = provider.cancel(&id);
                            let _ = provider.poll(&id);
                            return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
                        }
                        match provider.poll(&id) {
                            Ok(TranslationPoll::Pending) => {
                                tokio::time::sleep(Duration::from_millis(poll_ms)).await;
                                poll_ms = (poll_ms * 2).min(50);
                            }
                            Ok(TranslationPoll::Ready(result)) => return Ok(result.translated),
                            Ok(TranslationPoll::Failed(cause)) => {
                                return Err(translation_error(cause));
                            }
                            Ok(TranslationPoll::Cancelled) | Err(_) => {
                                return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
                            }
                        }
                    }
                })
                .map_err(|error| {
                    let code = error.code().to_owned();
                    *native_error.lock() = Some(error);
                    mlua::Error::RuntimeError(code)
                })?;
            Ok(translated)
        })?;
        api.set("translate", translate)?;
        lua.globals().set("shinki", api)?;
        let core = lua.create_table()?;
        if let Some(queue) = state.callbacks.lock().clone() {
            for method in queue.methods.iter().filter(|m| m.version == 1 && m.pure) {
                let name = method.name.clone();
                let tx = queue.tx.clone();
                let call = scope.create_function(move |lua, value: mlua::Value| {
                    let payload = lua.from_value(value)?;
                    lua.to_value(&invoke_core(state, key, &tx, &name, payload)?)
                })?;
                core.set(method.name.as_str(), call)?;
            }
        }
        core.set_readonly(true);
        lua.globals().set("core", core)?;
        for ((chunk, configuration), extension) in compiled
            .as_ref()
            .expect("compiled for current epoch")
            .chunks
            .iter()
            .zip(&state.extensions)
        {
            if !extension.active() {
                continue;
            }
            let resources = lua.to_value(&extension.resources)?;
            lua.globals().set("resources", resources)?;
            let entry: mlua::Value = chunk.call(())?;
            let transform: mlua::Function = match entry {
                mlua::Value::Function(f) => f,
                mlua::Value::Table(hooks) => {
                    match hooks.get::<Option<mlua::Function>>("on_text")? {
                        Some(f) => f,
                        None => continue,
                    }
                }
                _ => return Err(mlua::Error::runtime("expected extension function or table")),
            };
            let original = items.clone();
            for item in &mut items {
                let input = lua.create_table()?;
                input.set("id", item.id)?;
                input.set("kind", item.kind)?;
                input.set("text", item.text.as_str())?;
                input.set("session_epoch", key.session)?;
                input.set("context_epoch", key.context)?;
                input.set("request_id", key.request)?;
                let output: String = transform.call((input, configuration.clone()))?;
                if output.len() > MAX_TEXT || output.contains('\0') {
                    return Err(mlua::Error::RuntimeError(
                        "SHINKI_EMU_TEXT_RESULT_BOUNDS".into(),
                    ));
                }
                item.text = output;
            }
            if !extension.active() {
                items = original;
            }
        }
        Ok(())
    });
    lua.remove_interrupt();
    lua.globals()
        .set("resources", mlua::Value::Nil)
        .map_err(|_| error("SHINKI_EMU_EXTENSION_LUA"))?;
    lua.globals()
        .set("core", mlua::Value::Nil)
        .map_err(|_| error("SHINKI_EMU_EXTENSION_LUA"))?;
    lua.globals()
        .set("shinki", mlua::Value::Nil)
        .map_err(|_| error("SHINKI_EMU_EXTENSION_LUA"))?;
    result.map_err(|_| {
        native_error.lock().take().unwrap_or_else(|| {
            error(if cancelled(state, key) {
                "SHINKI_EMU_TEXT_CANCELLED"
            } else {
                "SHINKI_EMU_EXTENSION_LUA"
            })
        })
    })?;
    if cancelled(state, key) {
        return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
    }
    let total = items
        .iter()
        .try_fold(0usize, |n, item| n.checked_add(item.text.len()))
        .filter(|&n| n <= MAX_TEXT)
        .ok_or_else(|| error("SHINKI_EMU_TEXT_RESULT_BOUNDS"))?;
    let mut result = Completed {
        key,
        bytes: Vec::with_capacity(total),
        ranges: Vec::with_capacity(items.len()),
    };
    for item in items {
        result.ranges.push(abi::TextRange {
            id: item.id,
            offset: result.bytes.len(),
            len: item.text.len(),
        });
        result.bytes.extend_from_slice(item.text.as_bytes());
    }
    Ok(result)
}
unsafe extern "C" fn request(
    context: *mut c_void,
    raw: *const abi::TextRequest,
    output: *mut abi::TextResult,
    error_out: *mut abi::Error,
) -> abi::Status {
    text_boundary(error_out, || unsafe {
        request_inner(context, raw, output, Mode::Wait)
    })
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Wait,
    Submit,
    Poll,
}
unsafe extern "C" fn submit(
    context: *mut c_void,
    raw: *const abi::TextRequest,
    error_out: *mut abi::Error,
) -> abi::Status {
    text_boundary(error_out, || unsafe {
        request_inner(context, raw, std::ptr::null_mut(), Mode::Submit)
    })
}
unsafe extern "C" fn poll(
    context: *mut c_void,
    session: u64,
    epoch: u64,
    id: u64,
    output: *mut abi::TextResult,
    error_out: *mut abi::Error,
) -> abi::Status {
    let raw = abi::TextRequest {
        session_epoch: session,
        context_epoch: epoch,
        request_id: id,
        items: std::ptr::null(),
        item_count: 0,
    };
    text_boundary(error_out, || unsafe {
        request_inner(context, &raw, output, Mode::Poll)
    })
}
unsafe extern "C" fn cancel_request(
    context: *mut c_void,
    session: u64,
    epoch: u64,
    id: u64,
) -> abi::Status {
    let Some(state) = (unsafe { context.cast::<State>().as_ref() }) else {
        return abi::INVALID_ARGUMENT;
    };
    let key = Key {
        session,
        context: epoch,
        request: id,
    };
    let mut pending = state.pending.lock();
    if cancelled(state, key) {
        return abi::CANCELLED;
    }
    if pending.as_ref().is_some_and(|pending| pending.key == key) {
        state.retired.fetch_max(id, Ordering::AcqRel);
        state.request.store(0, Ordering::Release);
        pending.take();
        state.changed.notify_all();
        abi::OK
    } else {
        abi::CANCELLED
    }
}
fn text_boundary(
    error_out: *mut abi::Error,
    operation: impl FnOnce() -> FamilyResult<abi::Status>,
) -> abi::Status {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation)) {
        Ok(Ok(status)) => status,
        Ok(Err(error)) => {
            if let Some(out) = unsafe { error_out.as_mut() } {
                out.set(error.code(), &error.message);
            }
            if error.code().contains("CANCELLED") {
                abi::CANCELLED
            } else if error.code().ends_with("PANIC") {
                abi::PANICKED
            } else {
                abi::CORE_ERROR
            }
        }
        Err(_) => {
            if let Some(out) = unsafe { error_out.as_mut() } {
                out.set("SHINKI_EMU_EXTENSION_PANIC", "text service panicked");
            }
            abi::PANICKED
        }
    }
}
unsafe fn request_inner(
    context: *mut c_void,
    raw: *const abi::TextRequest,
    output: *mut abi::TextResult,
    mode: Mode,
) -> FamilyResult<abi::Status> {
    let state = unsafe { context.cast::<State>().as_ref() }
        .ok_or_else(|| error("SHINKI_EMU_TEXT_REQUEST"))?;
    let raw = unsafe { raw.as_ref() }.ok_or_else(|| error("SHINKI_EMU_TEXT_REQUEST"))?;
    let key = Key {
        session: raw.session_epoch,
        context: raw.context_epoch,
        request: raw.request_id,
    };
    if key.context == 0 {
        return Err(error("SHINKI_EMU_TEXT_CONTEXT"));
    }
    let _ = state
        .context
        .compare_exchange(0, key.context, Ordering::AcqRel, Ordering::Acquire);
    if key.request == 0 || stale_context(state, key) {
        return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
    }
    let mut pending = state.pending.lock();
    if stale_context(state, key)
        || (mode != Mode::Wait && key.request <= state.retired.load(Ordering::Acquire))
    {
        return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
    }
    if let Some(existing) = pending.as_ref() {
        if existing.key != key {
            return Err(error("SHINKI_EMU_TEXT_BUSY"));
        }
    } else {
        if mode == Mode::Poll {
            return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
        }
        let raw_items = unsafe { abi::borrowed_array(raw.items, raw.item_count, MAX_ITEMS) }
            .map_err(|_| error("SHINKI_EMU_TEXT_REQUEST"))?;
        if raw_items.is_empty() {
            return Err(error("SHINKI_EMU_TEXT_REQUEST"));
        }
        let mut items = Vec::with_capacity(raw_items.len());
        let mut total = 0usize;
        for (i, item) in raw_items.iter().enumerate() {
            if !matches!(
                item.kind,
                abi::TEXT_DIALOGUE | abi::TEXT_SPEAKER | abi::TEXT_CHOICE
            ) || item.reserved != 0
                || raw_items[..i].iter().any(|prior| prior.id == item.id)
            {
                return Err(error("SHINKI_EMU_TEXT_REQUEST"));
            }
            let text = unsafe { item.text.text(MAX_TEXT) }
                .map_err(|_| error("SHINKI_EMU_TEXT_REQUEST"))?;
            total += text.len();
            if total > MAX_TEXT {
                return Err(error("SHINKI_EMU_TEXT_REQUEST"));
            }
            items.push(Item {
                id: item.id,
                kind: item.kind,
                text: text.to_owned(),
            });
        }
        state.request.store(key.request, Ordering::Release);
        *pending = Some(Pending {
            key,
            finished: None,
        });
        unsafe {
            Arc::increment_strong_count(context.cast::<State>());
        }
        let owned = unsafe { Arc::from_raw(context.cast::<State>()) };
        state.active.fetch_add(1, Ordering::AcqRel);
        if state.queue.try_send(Job::Text(owned, key, items)).is_err() {
            state.active.fetch_sub(1, Ordering::AcqRel);
            pending.take();
            return Err(error("SHINKI_EMU_EXTENSION_QUEUE"));
        }
    }
    if mode == Mode::Submit {
        return Ok(abi::OK);
    }
    let output = unsafe { output.as_mut() }.ok_or_else(|| error("SHINKI_EMU_TEXT_REQUEST"))?;
    loop {
        if cancelled(state, key) {
            pending.take();
            return Err(error("SHINKI_EMU_TEXT_CANCELLED"));
        }
        let current = pending
            .as_mut()
            .ok_or_else(|| error("SHINKI_EMU_TEXT_CANCELLED"))?;
        if current.finished.is_some() {
            break;
        }
        if mode == Mode::Poll {
            return Ok(abi::PENDING);
        }
        state.changed.wait(&mut pending);
    }
    if pending
        .as_ref()
        .and_then(|p| p.finished.as_ref())
        .is_some_and(Result::is_err)
    {
        return Err(pending.take().unwrap().finished.unwrap().err().unwrap());
    }
    let completed = pending
        .as_ref()
        .unwrap()
        .finished
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap();
    output.byte_count = completed.bytes.len();
    output.item_count = completed.ranges.len();
    if output.byte_capacity < output.byte_count || output.item_capacity < output.item_count {
        return Ok(abi::CAPACITY);
    }
    if (output.byte_count != 0 && output.bytes.is_null())
        || output.items.is_null()
        || !output.items.is_aligned()
    {
        return Err(error("SHINKI_EMU_TEXT_RESULT_BUFFER"));
    }
    unsafe {
        if !completed.bytes.is_empty() {
            std::ptr::copy_nonoverlapping(
                completed.bytes.as_ptr(),
                output.bytes,
                completed.bytes.len(),
            );
        }
        std::ptr::copy_nonoverlapping(
            completed.ranges.as_ptr(),
            output.items,
            completed.ranges.len(),
        );
    }
    Ok(abi::OK)
}
unsafe extern "C" fn acknowledge(
    context: *mut c_void,
    session: u64,
    epoch: u64,
    request: u64,
) -> abi::Status {
    let Some(state) = (unsafe { context.cast::<State>().as_ref() }) else {
        return abi::INVALID_ARGUMENT;
    };
    let key = Key {
        session,
        context: epoch,
        request,
    };
    if cancelled(state, key) {
        return abi::STALE_CONTEXT;
    }
    let mut pending = state.pending.lock();
    if pending
        .as_ref()
        .and_then(|p| p.finished.as_ref())
        .and_then(|r| r.as_ref().ok())
        .is_some_and(|r| r.key == key)
    {
        state.retired.fetch_max(request, Ordering::AcqRel);
        pending.take();
        abi::OK
    } else {
        abi::INVALID_STATE
    }
}
unsafe extern "C" fn invalidate(context: *mut c_void, session: u64, epoch: u64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some(state) = (unsafe { context.cast::<State>().as_ref() }) else {
            return;
        };
        if session != state.epoch {
            return;
        }
        let mut pending = state.pending.lock();
        if epoch <= state.context.load(Ordering::Acquire) {
            return;
        }
        state.context.store(epoch, Ordering::Release);
        state.request.store(0, Ordering::Release);
        state.retired.store(0, Ordering::Release);
        pending.take();
        state.changed.notify_all();
        if let Some(provider) = &state.provider {
            provider.reset();
        }
    }));
}
fn error(code: &str) -> FamilyError {
    FamilyError::new(code, "text extension operation failed")
}
fn translation_error(value: shinki_emu_translation::TranslationError) -> FamilyError {
    use shinki_emu_translation::TranslationError as E;
    error(match value {
        E::InvalidProfile(_) => "SHINKI_EMU_TEXT_PROFILE",
        E::InvalidRequest(_) => "SHINKI_EMU_TEXT_REQUEST",
        E::ContextLimit => "SHINKI_EMU_TEXT_CONTEXT_LIMIT",
        E::SecretUnavailable | E::InvalidApiKey | E::HttpStatus(401 | 403) => {
            "SHINKI_EMU_TEXT_AUTH"
        }
        E::Timeout => "SHINKI_EMU_TEXT_TIMEOUT",
        E::HttpStatus(429) => "SHINKI_EMU_TEXT_RATE_LIMITED",
        E::HttpStatus(_) | E::Transport => "SHINKI_EMU_TEXT_NETWORK",
        E::Protocol(_) => "SHINKI_EMU_TEXT_PROTOCOL",
        E::SessionReset => "SHINKI_EMU_TEXT_CANCELLED",
    })
}

/// Application-scoped owner keeps the shared serial VM on one thread across
/// native session close/reopen, then joins it during Manager teardown.
pub(crate) struct ExtensionRuntime {
    _worker: Arc<Worker>,
}
impl ExtensionRuntime {
    pub(crate) fn new() -> FamilyResult<Self> {
        Ok(Self { _worker: worker()? })
    }
}

#[cfg(test)]
mod callback_tests {
    use super::*;
    use shinki_emu_core_host::callbacks::{CallQueue, Method};

    struct NoSecrets;
    impl SecretResolver for NoSecrets {
        fn resolve(&self, _: &str) -> Result<String, shinki_emu_translation::TranslationError> {
            panic!("a local callback must not access credentials")
        }
    }

    #[test]
    fn a_script_can_use_false_as_data_and_request_an_action() {
        let (tx, rx) = std::sync::mpsc::sync_channel(2);
        let bridge = TextReplacementBridge::new(
            987654,
            None,
            Arc::new(NoSecrets),
            vec![LocalExtension {
                id: "exercise".into(),
                enabled: true,
                configuration: serde_json::json!({}),
                source: r#"return {on_open=function()
              local enabled=core.is_ready()
              if enabled == false then core.show({page="menu"}) end
            end}"#
                    .into(),
                ..Default::default()
            }],
        )
        .unwrap();
        bridge.bind_callbacks(Some(CallQueue {
            methods: vec![
                Method {
                    name: "is_ready".into(),
                    version: 1,
                    pure: true,
                },
                Method {
                    name: "show".into(),
                    version: 1,
                    pure: false,
                },
            ],
            tx,
        }));
        let first = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(first.method, "is_ready");
        assert_eq!(first.parent, 0);
        first.reply.send(Ok(b"false".to_vec())).unwrap();
        let action = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(action.method, "show");
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&action.args).unwrap()["page"],
            "menu"
        );
        action.reply.send(Ok(b"true".to_vec())).unwrap();
        bridge.close().unwrap();
    }
}
