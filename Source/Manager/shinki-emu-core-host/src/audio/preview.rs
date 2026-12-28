//! Browser-only playback. Use the same clocked 48 kHz stereo output as a game.
use super::{Output, abi};
use parking_lot::Mutex;
use std::{
    sync::{Arc, atomic::AtomicBool},
    thread,
    time::Duration,
};

const RATE: u64 = 48_000;
struct Controls {
    paused: bool,
    gain: f32,
    seek: Option<u64>,
    position: u64,
    stop: bool,
}

pub struct AudioPreview {
    controls: Arc<Mutex<Controls>>,
    cancel_write: Arc<AtomicBool>,
    duration: u64,
    worker: thread::JoinHandle<()>,
}

impl AudioPreview {
    pub fn play(wav: Vec<u8>) -> Result<Self, String> {
        Self::start(wav, false)
    }
    fn start(wav: Vec<u8>, null_audio: bool) -> Result<Self, String> {
        let audio = shinki_emu_sdk::decode_audio(&wav, 16 * 1024 * 1024, &AtomicBool::new(false))
            .map_err(|e| e.to_string())?;
        let rate = u64::from(audio.sample_rate);
        let duration = (audio.frames.len() as u64 * RATE).div_ceil(rate);
        let controls = Arc::new(Mutex::new(Controls {
            paused: false,
            gain: 1.,
            seek: None,
            position: 0,
            stop: false,
        }));
        let state = controls.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("resource-preview".into())
            .spawn(move || {
                let out = match Output::open(null_audio) {
                    Ok(out) => out,
                    Err(e) => {
                        let _ = tx.send(Err(e.to_string()));
                        return;
                    }
                };
                if tx.send(Ok(out.stop.clone())).is_err() {
                    return;
                }
                let service = out.service();
                let mut next = 0;
                let mut base = 0;
                let mut played_start = 0;
                let mut pcm = Vec::with_capacity(960);
                loop {
                    let progress = out.snapshot(&out.timeline.lock());
                    let played = base + progress.played_frames.saturating_sub(played_start);
                    let (paused, gain, seek) = {
                        let mut c = state.lock();
                        if c.stop {
                            break;
                        }
                        // A pending seek already published the new cursor to the UI.
                        if c.seek.is_none() {
                            c.position = played.min(duration);
                        }
                        (c.paused, c.gain, c.seek.take())
                    };
                    if let Some(position) = seek {
                        if out.discard() != abi::OK {
                            break;
                        }
                        next = position;
                        base = position;
                        played_start = out.snapshot(&out.timeline.lock()).played_frames;
                        continue;
                    }
                    if paused || next >= duration || next.saturating_sub(played) >= RATE / 20 {
                        thread::park_timeout(Duration::from_millis(10));
                        continue;
                    }
                    pcm.clear();
                    let end = (next + 480).min(duration);
                    for frame in next..end {
                        let index = (frame * rate / RATE) as usize;
                        let frac = (frame * rate % RATE) as f32 / RATE as f32;
                        let a = audio.frames[index];
                        let b = audio.frames.get(index + 1).copied().unwrap_or(a);
                        pcm.push((a.left + (b.left - a.left) * frac) * gain);
                        pcm.push((a.right + (b.right - a.right) * frac) * gain);
                    }
                    // SAFETY: out owns service.context, and the interleaved vector
                    // stays alive and immutable for the synchronous host write.
                    if unsafe { super::write(service.context, pcm.as_ptr(), pcm.len() / 2) }
                        != abi::OK
                    {
                        break;
                    }
                    next = end;
                    if next == duration {
                        // SAFETY: service.context is still backed by out.
                        if unsafe { super::flush(service.context) } != abi::OK {
                            break;
                        }
                    }
                }
                out.stop();
            })
            .map_err(|e| e.to_string())?;
        let cancel_write = rx.recv().map_err(|e| e.to_string())??;
        Ok(Self {
            controls,
            cancel_write,
            worker,
            duration,
        })
    }

    pub fn position(&self) -> f32 {
        self.controls.lock().position as f32 / RATE as f32
    }
    pub fn duration(&self) -> f32 {
        self.duration as f32 / RATE as f32
    }
    pub fn pause(&self, paused: bool) {
        let mut c = self.controls.lock();
        if !paused && c.position == self.duration && c.seek.is_none() {
            c.seek = Some(0);
        }
        c.paused = paused;
        self.worker.thread().unpark();
    }
    pub fn seek(&self, seconds: f32) {
        let position = ((seconds * RATE as f32) as u64).min(self.duration);
        let mut c = self.controls.lock();
        c.seek = Some(position);
        c.position = position;
        self.worker.thread().unpark();
    }
    pub fn volume(&self, gain: f32) {
        if gain.is_finite() {
            self.controls.lock().gain = gain.clamp(0., 1.)
        }
    }
}

impl Drop for AudioPreview {
    fn drop(&mut self) {
        self.controls.lock().stop = true;
        self.cancel_write
            .store(true, std::sync::atomic::Ordering::Release);
        self.worker.thread().unpark();
    }
}

#[cfg(all(test, not(target_env = "ohos")))]
#[test]
fn null_audio_preview_decodes_mono_and_seeks() {
    assert!(AudioPreview::start(vec![], true).is_err());
    let mut wav = b"RIFF".to_vec();
    wav.extend(16036u32.to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(8000u32.to_le_bytes());
    wav.extend(16000u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(16000u32.to_le_bytes());
    wav.resize(16044, 0);
    let output = AudioPreview::start(wav, true).unwrap();
    assert_eq!(output.duration(), 1.);
    output.pause(true);
    output.volume(0.25);
    output.seek(0.5);
    assert_eq!(output.position(), 0.5);
    output.pause(false);
    let limit = std::time::Instant::now() + Duration::from_secs(3);
    while output.position() <= 0.5 && std::time::Instant::now() < limit {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(output.position() > 0.5);
}
