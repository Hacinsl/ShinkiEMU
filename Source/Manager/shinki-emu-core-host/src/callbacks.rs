//! Owner-thread delivery for the optional, named callback interface.
//! No session pointer crosses the script/owner thread boundary.
use shinki_emu_abi as abi;
use std::{
    cell::RefCell,
    ffi::c_void,
    ptr,
    sync::mpsc::{self, Receiver, SyncSender},
};

#[derive(Clone, Debug)]
pub struct Method {
    pub name: String,
    pub version: u32,
    pub pure: bool,
}

pub type Reply = Result<Vec<u8>, abi::Status>;

pub struct Call {
    pub method: String,
    pub parent: u64,
    pub epoch: u64,
    pub args: Vec<u8>,
    pub reply: SyncSender<Reply>,
}
#[derive(Clone)]
pub struct CallQueue {
    pub methods: Vec<Method>,
    pub tx: SyncSender<Call>,
}

pub(super) struct Port {
    endpoint: abi::CallbackV1,
    session: u64,
    next: std::cell::Cell<u64>,
    methods: Vec<Method>,
    rx: Receiver<Call>,
    tx: SyncSender<Call>,
    pending: RefCell<std::collections::BTreeMap<u64, Pending>>,
}
struct Pending {
    call: Call,
    index: u32,
}
impl Port {
    pub(super) fn new(session: u64, endpoint: abi::CallbackV1) -> Result<Box<Self>, abi::Status> {
        // The directory borrows module storage retained by NativeSession.
        unsafe { endpoint.validate()? };
        if !endpoint.context.is_null() {
            return Err(abi::INVALID_ARGUMENT);
        }
        let raw = unsafe {
            abi::borrowed_array(endpoint.methods, endpoint.count, abi::CALLBACK_MAX_METHODS)
        }?;
        let mut methods = Vec::new();
        for m in raw {
            methods.push(Method {
                name: unsafe { m.name.text(128) }?.to_owned(),
                version: m.version,
                pure: m.flags & abi::CALLBACK_PURE != 0,
            });
        }
        let (tx, rx) = mpsc::sync_channel(32);
        Ok(Box::new(Self {
            session,
            endpoint,
            methods,
            rx,
            tx,
            next: std::cell::Cell::new(1),
            pending: Default::default(),
        }))
    }
    pub(super) fn queue(&self) -> CallQueue {
        CallQueue {
            methods: self.methods.clone(),
            tx: self.tx.clone(),
        }
    }
    pub(super) fn sink(&self) -> abi::CallbackV1 {
        abi::CallbackV1 {
            header: abi::CallbackV1::HEADER,
            context: ptr::from_ref(self).cast_mut().cast(),
            methods: ptr::null(),
            count: 0,
            callback: Some(receive),
        }
    }
    fn deliver(&self, handle: abi::Session, msg: &abi::CallbackMessageV1) -> abi::Status {
        unsafe { self.endpoint.callback.expect("validated callback")(handle, msg) }
    }
    pub(super) fn drain(&self, handle: abi::Session, epoch: Option<u64>) {
        let stale: Vec<_> = self
            .pending
            .borrow()
            .iter()
            .filter_map(|(&id, p)| (Some(p.call.epoch) != epoch).then_some(id))
            .collect();
        for id in stale {
            let p = self.pending.borrow_mut().remove(&id);
            if let Some(p) = p {
                let _ = p.call.reply.try_send(Err(abi::STALE_CONTEXT));
                self.deliver(
                    handle,
                    &abi::CallbackMessageV1 {
                        session_epoch: self.session,
                        context_epoch: p.call.epoch,
                        id,
                        parent: p.call.parent,
                        kind: abi::CALLBACK_CANCEL,
                        method: p.index,
                        status: 0,
                        reserved: 0,
                        payload: abi::Bytes::EMPTY,
                    },
                );
            }
        }
    }
    pub(super) fn pump(&self, handle: abi::Session, epoch: u64) {
        self.drain(handle, Some(epoch));
        for _ in 0..16 {
            let Ok(call) = self.rx.try_recv() else { break };
            let Some(index) = self
                .methods
                .iter()
                .position(|m| m.name == call.method && m.version == 1)
            else {
                let _ = call.reply.try_send(Err(abi::UNSUPPORTED));
                continue;
            };
            let reason = if epoch != call.epoch {
                Some(abi::STALE_CONTEXT)
            } else if call.parent != 0 && !self.methods[index].pure {
                Some(abi::INVALID_STATE)
            } else if call.args.len() > abi::CALLBACK_MAX_BYTES || self.pending.borrow().len() >= 32
            {
                Some(abi::CAPACITY)
            } else {
                None
            };
            if let Some(rc) = reason {
                let _ = call.reply.try_send(Err(rc));
                continue;
            }
            let mut id = self.next.get();
            if id == call.parent {
                id += 1
            }
            self.next.set(id + 1);
            let mut call = call;
            let args = std::mem::take(&mut call.args);
            let msg = abi::CallbackMessageV1 {
                session_epoch: self.session,
                context_epoch: epoch,
                id,
                parent: call.parent,
                kind: abi::CALLBACK_CALL,
                method: index as u32,
                status: 0,
                reserved: 0,
                payload: abi::Bytes::new(&args),
            };
            self.pending.borrow_mut().insert(
                id,
                Pending {
                    call,
                    index: index as u32,
                },
            );
            let rc = self.deliver(handle, &msg);
            if rc != abi::OK
                && let Some(p) = self.pending.borrow_mut().remove(&id)
            {
                let _ = p.call.reply.try_send(Err(rc));
            }
        }
    }
}
unsafe extern "C" fn receive(ctx: *mut c_void, raw: *const abi::CallbackMessageV1) -> abi::Status {
    let (Some(port), Some(msg)) = (unsafe { ctx.cast::<Port>().as_ref() }, unsafe {
        raw.as_ref()
    }) else {
        return abi::INVALID_ARGUMENT;
    };
    let Ok(mut pending) = port.pending.try_borrow_mut() else {
        return abi::INVALID_STATE;
    };
    let Some(p) = pending.get(&msg.id) else {
        return abi::STALE_CONTEXT;
    };
    if msg.kind != abi::CALLBACK_RETURN || msg.method != p.index || msg.parent != p.call.parent {
        return abi::INVALID_ARGUMENT;
    }
    if let Err(e) = unsafe { msg.check(port.session, p.call.epoch, &[]) } {
        return e;
    }
    let data = if msg.status == abi::OK {
        match unsafe { msg.payload.as_slice(abi::CALLBACK_MAX_BYTES) } {
            Ok(v) => Ok(v.to_vec()),
            Err(e) => return e,
        }
    } else {
        Err(msg.status)
    };
    let _ = p.call.reply.try_send(data);
    pending.remove(&msg.id);
    abi::OK
}
