//! One host output per negotiated session. The ABI borrows only the input slice.
use crate::model::{FamilyError, FamilyResult};
#[cfg(not(target_env = "ohos"))]
use parking_lot::Mutex;
use shinki_emu_abi as abi;
#[cfg(target_env = "ohos")]
use shinki_emu_sdk::runtime::{AudioSink, OhosAudioOutput, PcmFormat, PcmFormatSpec};
#[cfg(not(target_env = "ohos"))]
use shinki_emu_sdk::{NativeAudioOutput, NativeAudioProgressReader};
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) struct Output {
    stop: Arc<AtomicBool>,
    #[cfg(not(target_env = "ohos"))]
    writer: Mutex<(NativeAudioOutput, Vec<f32>)>,
    #[cfg(not(target_env = "ohos"))]
    reader: NativeAudioProgressReader,
    #[cfg(target_env = "ohos")]
    reader: OhosAudioOutput,
}
impl Output {
    #[cfg(target_env = "ohos")]
    pub fn open(null: bool) -> FamilyResult<Box<Self>> {
        if null {
            return Err(FamilyError::invalid(
                "SHINKI_EMU_HOST_AUDIO",
                "null device unsupported on OpenHarmony",
            ));
        }
        let reader = OhosAudioOutput::tracked(std::time::Duration::from_secs(3));
        reader
            .configure(PcmFormatSpec {
                sample_rate: 48000,
                channels: 2,
                format: PcmFormat::F32,
            })
            .map_err(|e| FamilyError::invalid("SHINKI_EMU_HOST_AUDIO", e.to_string()))?;
        Ok(Box::new(Self {
            reader,
            stop: Arc::new(AtomicBool::new(false)),
        }))
    }
    #[cfg(not(target_env = "ohos"))]
    pub fn open(null: bool) -> FamilyResult<Box<Self>> {
        let stop = Arc::new(AtomicBool::new(false));
        let device = if null {
            NativeAudioOutput::open_null()
        } else {
            NativeAudioOutput::open(stop.clone())
        }
        .map_err(|e| FamilyError::invalid("SHINKI_EMU_HOST_AUDIO", e.to_string()))?;
        Ok(Box::new(Self {
            stop,
            reader: device.progress_reader(),
            writer: Mutex::new((device, vec![])),
        }))
    }
    pub fn service(&self) -> abi::AudioOutputV1 {
        abi::AudioOutputV1 {
            header: abi::AudioOutputV1::HEADER,
            context: std::ptr::from_ref(self).cast_mut().cast(),
            write: Some(write),
            flush: Some(flush),
            progress: Some(progress),
            cancel: Some(cancel),
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        #[cfg(target_env = "ohos")]
        let _ = self.reader.cancel();
    }
}
fn guarded(p: *mut c_void, f: impl FnOnce(&Output) -> abi::Status) -> abi::Status {
    if p.is_null() || !p.cast::<Output>().is_aligned() {
        return abi::INVALID_ARGUMENT;
    }
    // The session holds the boxed output through the core's final close.
    catch_unwind(AssertUnwindSafe(|| f(unsafe { &*p.cast::<Output>() }))).unwrap_or(abi::PANICKED)
}
unsafe extern "C" fn write(p: *mut c_void, data: *const f32, frames: usize) -> abi::Status {
    if data.is_null() || !data.is_aligned() || frames > 48000 * 10 {
        return abi::INVALID_ARGUMENT;
    }
    guarded(p, |out| {
        #[cfg(target_env = "ohos")]
        return match out
            .reader
            .write(unsafe { std::slice::from_raw_parts(data, frames * 2) }.to_vec())
        {
            Ok(Some(_)) => abi::OK,
            Ok(None) => abi::CANCELLED,
            Err(_) => abi::CORE_ERROR,
        };
        #[cfg(not(target_env = "ohos"))]
        {
            let (device, tmp) = &mut *out.writer.lock();
            if device.check().is_err() {
                return abi::CORE_ERROR;
            }
            if out.stop.load(Ordering::Acquire) {
                return abi::CANCELLED;
            }
            tmp.clear();
            tmp.extend_from_slice(unsafe { std::slice::from_raw_parts(data, frames * 2) });
            match device.write(std::mem::take(tmp), &out.stop) {
                Ok(Some(reuse)) => {
                    *tmp = reuse;
                    abi::OK
                }
                Ok(None) => abi::CANCELLED,
                Err(_) => abi::CORE_ERROR,
            }
        }
    })
}
unsafe extern "C" fn flush(p: *mut c_void) -> abi::Status {
    guarded(p, |out| {
        #[cfg(target_env = "ohos")]
        let result = out.reader.drain();
        #[cfg(not(target_env = "ohos"))]
        let result = out.writer.lock().0.flush(&out.stop);
        match result {
            Ok(Some(())) => abi::OK,
            Ok(None) => abi::CANCELLED,
            Err(_) => abi::CORE_ERROR,
        }
    })
}
unsafe extern "C" fn progress(p: *mut c_void, to: *mut abi::AudioProgressV1) -> abi::Status {
    if to.is_null() || !to.is_aligned() {
        return abi::INVALID_ARGUMENT;
    }
    guarded(p, |out| {
        let value = out.reader.progress();
        unsafe {
            to.write(abi::AudioProgressV1 {
                accepted_frames: value.accepted_frames,
                played_frames: value.played_frames,
            })
        }
        abi::OK
    })
}
unsafe extern "C" fn cancel(p: *mut c_void) {
    guarded(p, |o| {
        o.stop();
        abi::OK
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_unblocks_full_output_and_progress_is_monotonic() {
        let out = Output::open(true).unwrap();
        let service = out.service();
        let mut p = abi::AudioProgressV1::default();
        let mut last = 0;
        std::thread::scope(|scope| {
            let shared = &*out;
            let worker = scope.spawn(move || {
                let s = shared.service();
                let pcm = vec![0.1; 1024];
                for _ in 0..512 {
                    let status =
                        unsafe { s.write.unwrap()(s.context, pcm.as_ptr(), pcm.len() / 2) };
                    if status != abi::OK {
                        return status;
                    }
                }
                abi::OK
            });
            let start = std::time::Instant::now();
            while p.played_frames < 512 && start.elapsed() < std::time::Duration::from_secs(2) {
                assert_eq!(
                    unsafe { service.progress.unwrap()(service.context, &mut p) },
                    abi::OK
                );
                assert!(p.played_frames >= last && p.played_frames <= p.accepted_frames);
                last = p.played_frames;
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            unsafe { service.cancel.unwrap()(service.context) };
            assert_eq!(worker.join().unwrap(), abi::CANCELLED);
            assert!(p.played_frames >= 512);
        });
    }
}
