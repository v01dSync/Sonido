use std::f32::consts::{FRAC_PI_2, PI};
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{
    CodecType, DecoderOptions, CODEC_TYPE_AAC, CODEC_TYPE_ALAC, CODEC_TYPE_FLAC, CODEC_TYPE_MP3,
    CODEC_TYPE_NULL, CODEC_TYPE_OPUS, CODEC_TYPE_PCM_F32LE, CODEC_TYPE_PCM_F64LE,
    CODEC_TYPE_PCM_S16BE, CODEC_TYPE_PCM_S16LE, CODEC_TYPE_PCM_S24BE, CODEC_TYPE_PCM_S24LE,
    CODEC_TYPE_PCM_S32BE, CODEC_TYPE_PCM_S32LE, CODEC_TYPE_PCM_U8, CODEC_TYPE_VORBIS,
};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;
use tauri::ipc::Channel;

use crate::audio::dsp::{
    build_eq_state_response, EqConfig, EqProcessor, EqRuntimeParams, EqStateResponse,
};
use crate::audio::fft::FftAnalyzer;
use crate::models::{
    AudioDeviceInfo, AudioFrame, PlaybackConfig, PlaybackSnapshot, TrackInfo, TrackTransitionEvent,
};

const RING_SECONDS: usize = 4;
const FFT_RING_SAMPLES: usize = 16384;
const LOUDNESS_REF_DB: f32 = -14.0;
const MIN_CROSSFADE_TRACK_MS: u64 = 10_000;

type TransitionEmitter = Arc<dyn Fn(TrackTransitionEvent) + Send + Sync>;
static TRANSITION_EMITTER: OnceLock<TransitionEmitter> = OnceLock::new();

pub fn register_transition_emitter<F>(emitter: F)
where
    F: Fn(TrackTransitionEvent) + Send + Sync + 'static,
{
    let _ = TRANSITION_EMITTER.set(Arc::new(emitter));
}

fn emit_track_transition(event: TrackTransitionEvent) {
    if let Some(cb) = TRANSITION_EMITTER.get() {
        cb(event);
    }
}

pub fn normalize_playback_config(mut cfg: PlaybackConfig) -> PlaybackConfig {
    if !cfg.crossfade_secs.is_finite() {
        cfg.crossfade_secs = 4.0;
    }
    cfg.crossfade_secs = cfg.crossfade_secs.clamp(1.0, 12.0);
    if !cfg.loudness_target_db.is_finite() {
        cfg.loudness_target_db = LOUDNESS_REF_DB;
    }
    cfg.loudness_target_db = cfg.loudness_target_db.clamp(-20.0, -6.0);
    cfg.preferred_audio_quality = match cfg.preferred_audio_quality.trim().to_ascii_lowercase().as_str() {
        "lossless" => String::from("lossless"),
        "320k" => String::from("320k"),
        "256k" => String::from("256k"),
        "128k" => String::from("128k"),
        _ => String::from("highest"),
    };
    cfg
}

pub fn compute_loudness_gain(loudness_db: Option<f32>, enabled: bool, target_db: f32) -> f32 {
    if !enabled {
        return 1.0;
    }
    let Some(ldb) = loudness_db.filter(|v| v.is_finite()) else {
        return 1.0;
    };
    let target_offset = target_db - LOUDNESS_REF_DB;
    let delta_db = (target_offset - ldb).clamp(-18.0, 6.0);
    10.0_f32.powf(delta_db / 20.0)
}

pub fn equal_power_gains(progress: f32) -> (f32, f32) {
    let t = progress.clamp(0.0, 1.0);
    // Raised-cosine S-curve warp gives zero slope at both ends (eliminating abrupt
    // fade-in/fade-out corners) while preserving exact equal-power energy (cos^2 + sin^2 == 1).
    let s = 0.5 - 0.5 * (t * PI).cos();
    let angle = s * FRAC_PI_2;
    (angle.cos(), angle.sin())
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    const THRESH: f32 = 0.92;
    let ax = x.abs();
    if ax <= THRESH {
        x
    } else {
        let excess = (ax - THRESH) / (1.0 - THRESH);
        (THRESH + (1.0 - THRESH) * excess.tanh()).copysign(x)
    }
}

#[cfg(target_os = "windows")]
mod win_rt {
    use std::ffi::c_void;
    use std::mem::size_of;

    const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
    const PROCESS_POWER_THROTTLING: u32 = 4;
    const THREAD_POWER_THROTTLING: u32 = 4;
    const EXECUTION_SPEED_MASK: u32 = 0x1;

    #[repr(C)]
    struct PowerThrottlingState {
        version: u32,
        control_mask: u32,
        state_mask: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(h_thread: *mut c_void, n_priority: i32) -> i32;
        fn SetProcessInformation(
            h_process: *mut c_void,
            process_information_class: u32,
            process_information: *const PowerThrottlingState,
            process_information_size: u32,
        ) -> i32;
        fn SetThreadInformation(
            h_thread: *mut c_void,
            thread_information_class: u32,
            thread_information: *const PowerThrottlingState,
            thread_information_size: u32,
        ) -> i32;
    }

    #[link(name = "avrt")]
    extern "system" {
        fn AvSetMmThreadCharacteristicsW(task_name: *const u16, task_index: *mut u32)
            -> *mut c_void;
    }

    /// Prevents Windows 11 Efficiency Mode / EcoQoS from throttling audio playback when
    /// minimized or unfocused, without elevating UI/WebView process priority or timer rate.
    pub fn init_process_realtime_audio() {
        let state = PowerThrottlingState {
            version: 1,
            control_mask: EXECUTION_SPEED_MASK,
            state_mask: 0,
        };
        unsafe {
            let proc_handle = GetCurrentProcess();
            let _ = SetProcessInformation(
                proc_handle,
                PROCESS_POWER_THROTTLING,
                &state,
                size_of::<PowerThrottlingState>() as u32,
            );
        }
    }

    pub fn boost_decoder_thread() {
        let state = PowerThrottlingState {
            version: 1,
            control_mask: EXECUTION_SPEED_MASK,
            state_mask: 0,
        };
        unsafe {
            let th = GetCurrentThread();
            let _ = SetThreadInformation(
                th,
                THREAD_POWER_THROTTLING,
                &state,
                size_of::<PowerThrottlingState>() as u32,
            );
            let _ = SetThreadPriority(th, THREAD_PRIORITY_ABOVE_NORMAL);
        }
    }

    pub fn boost_audio_callback_thread() {
        let mut task_name: Vec<u16> = "Pro Audio".encode_utf16().collect();
        task_name.push(0);
        let mut task_idx: u32 = 0;
        let state = PowerThrottlingState {
            version: 1,
            control_mask: EXECUTION_SPEED_MASK,
            state_mask: 0,
        };
        unsafe {
            let th = GetCurrentThread();
            let _ = SetThreadInformation(
                th,
                THREAD_POWER_THROTTLING,
                &state,
                size_of::<PowerThrottlingState>() as u32,
            );
            let _ = AvSetMmThreadCharacteristicsW(task_name.as_ptr(), &mut task_idx);
            let _ = SetThreadPriority(th, THREAD_PRIORITY_ABOVE_NORMAL);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_rt {
    pub fn init_process_realtime_audio() {}
    pub fn boost_decoder_thread() {}
    pub fn boost_audio_callback_thread() {}
}

enum EngineCommand {
    LoadFile {
        path: PathBuf,
        loudness_db: Option<f32>,
        track: TrackInfo,
        autoplay: bool,
        ack: mpsc::SyncSender<Result<(), String>>,
    },
    LoadStream {
        source: Box<dyn MediaSource>,
        ext: String,
        fallback_path: Option<PathBuf>,
        seek_enabled: Option<Arc<AtomicBool>>,
        bitrate_kbps: Option<u32>,
        loudness_db: Option<f32>,
        track: TrackInfo,
        autoplay: bool,
        ack: mpsc::SyncSender<Result<(), String>>,
    },
    QueueNextFile {
        path: PathBuf,
        loudness_db: Option<f32>,
        track: TrackInfo,
        ack: mpsc::SyncSender<Result<(), String>>,
    },
    QueueNextStream {
        source: Box<dyn MediaSource>,
        ext: String,
        fallback_path: Option<PathBuf>,
        seek_enabled: Option<Arc<AtomicBool>>,
        bitrate_kbps: Option<u32>,
        loudness_db: Option<f32>,
        track: TrackInfo,
        ack: mpsc::SyncSender<Result<(), String>>,
    },
    ClearQueuedNext,
    LoadDemo {
        track: TrackInfo,
        autoplay: bool,
        ack: mpsc::SyncSender<Result<(), String>>,
    },
    SeekMs {
        target_ms: u64,
        ack: mpsc::SyncSender<Result<(), String>>,
    },
    Stop,
}

pub struct SharedAudioState {
    pub is_playing: AtomicBool,
    pub has_source: AtomicBool,
    pub volume_bits: AtomicU32,
    pub frames_played: AtomicU64,
    pub seek_base_ms: AtomicU64,
    pub duration_ms: AtomicU64,
    pub ended_count: AtomicU64,
    pub decoder_finished: AtomicBool,
    pub sample_rate: AtomicU32,
    pub audio_quality: Mutex<Option<String>>,
    pub current_track: Mutex<Option<TrackInfo>>,
    pub current_track_id: Mutex<Option<String>>,
    pub track_seq: AtomicU64,
    pub rb_epoch: AtomicU64,
    pub ui_focused: AtomicBool,
    pub ui_visible: AtomicBool,
    pub playback_error: Mutex<Option<String>>,
    pub stream_broken: AtomicBool,
    pub active_device_name: Mutex<String>,
    pub preferred_device_name: Mutex<Option<String>>,
    pub eq_config: Mutex<EqConfig>,
    pub playback_config: Mutex<PlaybackConfig>,
}

impl SharedAudioState {
    pub fn set_current_track_meta(&self, track: Option<TrackInfo>) {
        let id = track.as_ref().map(|t| t.id.clone());
        if let Ok(mut guard) = self.current_track.lock() {
            *guard = track;
        }
        if let Ok(mut guard) = self.current_track_id.lock() {
            *guard = id;
        }
        self.track_seq.fetch_add(1, Ordering::Release);
    }

    pub fn position_ms(&self) -> u64 {
        let base = self.seek_base_ms.load(Ordering::Relaxed);
        let frames = self.frames_played.load(Ordering::Relaxed);
        let sr = self.sample_rate.load(Ordering::Relaxed).max(1) as u64;
        let pos = base.saturating_add(frames.saturating_mul(1000) / sr);
        let dur = self.duration_ms.load(Ordering::Relaxed);
        if dur > 0 {
            pos.min(dur)
        } else {
            pos
        }
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        PlaybackSnapshot {
            is_playing: self.is_playing.load(Ordering::Relaxed),
            has_source: self.has_source.load(Ordering::Relaxed),
            position_ms: self.position_ms(),
            duration_ms: self.duration_ms.load(Ordering::Relaxed),
            volume: f32::from_bits(self.volume_bits.load(Ordering::Relaxed)),
            current_track: self.current_track.lock().ok().and_then(|g| g.clone()),
            sample_rate: self.sample_rate.load(Ordering::Relaxed),
            audio_quality: self.audio_quality.lock().ok().and_then(|g| g.clone()),
            ended_count: self.ended_count.load(Ordering::Relaxed),
            playback_error: self.playback_error.lock().ok().and_then(|g| g.clone()),
        }
    }
}

struct PendingTransition {
    epoch: u64,
    trigger_frame: u64,
    start_offset_ms: u64,
    track: TrackInfo,
    quality: String,
}

#[inline]
fn apply_transition_clock(
    tr: &PendingTransition,
    total_frames_consumed: u64,
    shared: &SharedAudioState,
) {
    let overshoot = total_frames_consumed.saturating_sub(tr.trigger_frame);
    shared.seek_base_ms.store(tr.start_offset_ms, Ordering::Relaxed);
    shared.frames_played.store(overshoot, Ordering::Relaxed);
    shared.duration_ms.store(tr.track.duration_ms, Ordering::Relaxed);
    shared.decoder_finished.store(false, Ordering::Relaxed);
}

struct OutputPipe {
    active_cons: HeapCons<f32>,
    swap_cons: HeapCons<(u64, HeapCons<f32>)>,
    current_epoch: u64,
    total_frames_consumed: u64,
    pending_trans_cons: HeapCons<PendingTransition>,
    next_transition: Option<PendingTransition>,
    ready_trans_prod: HeapProd<PendingTransition>,
    fft_prod: HeapProd<f32>,
    dsp: EqProcessor,
    eq_swap_cons: HeapCons<EqRuntimeParams>,
}

pub struct AudioEngine {
    shared: Arc<SharedAudioState>,
    cmd_tx: mpsc::Sender<EngineCommand>,
    channel_slot: Arc<Mutex<Option<Channel<AudioFrame>>>>,
    glow_channel_slot: Arc<Mutex<Vec<(String, Channel<AudioFrame>)>>>,
    lyrics_channel_slot: Arc<Mutex<Option<Channel<AudioFrame>>>>,
    pipe: Arc<Mutex<OutputPipe>>,
    eq_swap_prod: Mutex<HeapProd<EqRuntimeParams>>,
    stream: Mutex<Option<Stream>>,
}

// Keep cpal::Stream alive on main state; on Windows WASAPI, Stream is Send.
unsafe impl Send for AudioEngine {}
unsafe impl Sync for AudioEngine {}

impl AudioEngine {
    pub fn new() -> Result<Self, String> {
        win_rt::init_process_realtime_audio();

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| String::from("No default audio output device found"))?;
        let device_name = device.name().unwrap_or_else(|_| String::from("Default Output"));
        let supported = device
            .default_output_config()
            .map_err(|e| format!("Failed to read default output config: {e}"))?;

        let sample_rate = supported.sample_rate().0;

        let shared = Arc::new(SharedAudioState {
            is_playing: AtomicBool::new(false),
            has_source: AtomicBool::new(false),
            volume_bits: AtomicU32::new(0.8_f32.to_bits()),
            frames_played: AtomicU64::new(0),
            seek_base_ms: AtomicU64::new(0),
            duration_ms: AtomicU64::new(0),
            ended_count: AtomicU64::new(0),
            decoder_finished: AtomicBool::new(false),
            sample_rate: AtomicU32::new(sample_rate),
            audio_quality: Mutex::new(None),
            current_track: Mutex::new(None),
            current_track_id: Mutex::new(None),
            track_seq: AtomicU64::new(0),
            rb_epoch: AtomicU64::new(0),
            ui_focused: AtomicBool::new(true),
            ui_visible: AtomicBool::new(true),
            playback_error: Mutex::new(None),
            stream_broken: AtomicBool::new(false),
            active_device_name: Mutex::new(device_name),
            preferred_device_name: Mutex::new(None),
            eq_config: Mutex::new(EqConfig::default()),
            playback_config: Mutex::new(PlaybackConfig::default()),
        });

        let swap_rb = HeapRb::<(u64, HeapCons<f32>)>::new(8);
        let (swap_prod, swap_cons) = swap_rb.split();

        let pending_trans_rb = HeapRb::<PendingTransition>::new(16);
        let (pending_trans_prod, pending_trans_cons) = pending_trans_rb.split();

        let ready_trans_rb = HeapRb::<PendingTransition>::new(16);
        let (ready_trans_prod, ready_trans_cons) = ready_trans_rb.split();

        let fft_rb = HeapRb::<f32>::new(FFT_RING_SAMPLES);
        let (fft_prod, fft_cons) = fft_rb.split();

        let eq_rb = HeapRb::<EqRuntimeParams>::new(64);
        let (eq_swap_prod, eq_swap_cons) = eq_rb.split();
        let initial_eq = EqRuntimeParams::from_config(&EqConfig::default(), sample_rate);

        let initial_rb = HeapRb::<f32>::new(sample_rate as usize * 2 * RING_SECONDS);
        let (_init_prod, init_cons) = initial_rb.split();

        let pipe = Arc::new(Mutex::new(OutputPipe {
            active_cons: init_cons,
            swap_cons,
            current_epoch: 0,
            total_frames_consumed: 0,
            pending_trans_cons,
            next_transition: None,
            ready_trans_prod,
            fft_prod,
            dsp: EqProcessor::new(initial_eq),
            eq_swap_cons,
        }));

        let stream = open_cpal_stream(&device, Arc::clone(&shared), Arc::clone(&pipe))?;

        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCommand>();
        let decoder_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name(String::from("sonido-audio-decoder"))
            .spawn(move || {
                decoder_thread_loop(
                    cmd_rx,
                    decoder_shared,
                    swap_prod,
                    pending_trans_prod,
                    sample_rate,
                )
            })
            .map_err(|e| format!("Failed to spawn decoder thread: {e}"))?;

        let channel_slot: Arc<Mutex<Option<Channel<AudioFrame>>>> = Arc::new(Mutex::new(None));
        let glow_channel_slot: Arc<Mutex<Vec<(String, Channel<AudioFrame>)>>> =
            Arc::new(Mutex::new(Vec::new()));
        let lyrics_channel_slot: Arc<Mutex<Option<Channel<AudioFrame>>>> = Arc::new(Mutex::new(None));
        let fft_shared = Arc::clone(&shared);
        let fft_channel_slot = Arc::clone(&channel_slot);
        let fft_glow_slot = Arc::clone(&glow_channel_slot);
        let fft_lyrics_slot = Arc::clone(&lyrics_channel_slot);
        thread::Builder::new()
            .name(String::from("sonido-fft-broadcaster"))
            .spawn(move || {
                fft_broadcaster_loop(
                    fft_cons,
                    ready_trans_cons,
                    fft_shared,
                    fft_channel_slot,
                    fft_glow_slot,
                    fft_lyrics_slot,
                )
            })
            .map_err(|e| format!("Failed to spawn FFT thread: {e}"))?;

        let engine = Self {
            shared,
            cmd_tx,
            channel_slot,
            glow_channel_slot,
            lyrics_channel_slot,
            pipe,
            eq_swap_prod: Mutex::new(eq_swap_prod),
            stream: Mutex::new(Some(stream)),
        };

        Ok(engine)
    }

    pub fn spawn_device_watchdog(self: &Arc<Self>) {
        let engine = Arc::clone(self);
        thread::Builder::new()
            .name(String::from("sonido-audio-watchdog"))
            .spawn(move || loop {
                thread::sleep(Duration::from_millis(1500));
                let broken = engine.shared.stream_broken.load(Ordering::Relaxed);
                let preferred = engine
                    .shared
                    .preferred_device_name
                    .lock()
                    .ok()
                    .and_then(|g| g.clone());

                let mut should_reopen = broken;
                if !should_reopen && preferred.is_none() {
                    if let Some(def) = cpal::default_host().default_output_device() {
                        if let Ok(def_name) = def.name() {
                            let cur = engine
                                .shared
                                .active_device_name
                                .lock()
                                .map(|g| g.clone())
                                .unwrap_or_default();
                            if def_name != cur {
                                should_reopen = true;
                            }
                        }
                    }
                }

                if should_reopen {
                    let _ = engine.reopen_output_device(preferred);
                }
            })
            .ok();
    }

    pub fn list_output_devices(&self) -> Vec<AudioDeviceInfo> {
        let host = cpal::default_host();
        let default_name = host
            .default_output_device()
            .and_then(|d| d.name().ok());
        let active_name = self
            .shared
            .active_device_name
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        let Ok(devs) = host.output_devices() else {
            return Vec::new();
        };

        let mut list: Vec<AudioDeviceInfo> = Vec::new();
        for d in devs {
            let Ok(name) = d.name() else {
                continue;
            };
            let is_default = default_name.as_deref() == Some(name.as_str());
            let is_active = name == active_name;
            if let Some(existing) = list.iter_mut().find(|item| item.name == name) {
                existing.is_default |= is_default;
                existing.is_active |= is_active;
            } else {
                list.push(AudioDeviceInfo {
                    name,
                    is_default,
                    is_active,
                });
            }
        }
        list
    }

    pub fn reopen_output_device(&self, preferred_name: Option<String>) -> Result<Vec<AudioDeviceInfo>, String> {
        let host = cpal::default_host();
        let device = if let Some(ref target) = preferred_name {
            host.output_devices()
                .map_err(|e| format!("Failed listing audio devices: {e}"))?
                .find(|d| d.name().ok().as_deref() == Some(target.as_str()))
                .or_else(|| host.default_output_device())
                .ok_or_else(|| String::from("No audio output device found"))?
        } else {
            host.default_output_device()
                .ok_or_else(|| String::from("No default audio output device found"))?
        };

        let new_name = device.name().unwrap_or_else(|_| String::from("Default Output"));
        let new_stream = open_cpal_stream(&device, Arc::clone(&self.shared), Arc::clone(&self.pipe))?;

        if let Ok(mut guard) = self.stream.lock() {
            // Drop old stream before storing new one so WASAPI releases cleanly
            *guard = None;
            *guard = Some(new_stream);
        }
        if let Ok(mut pref) = self.shared.preferred_device_name.lock() {
            *pref = preferred_name;
        }
        if let Ok(mut act) = self.shared.active_device_name.lock() {
            *act = new_name;
        }
        self.shared.stream_broken.store(false, Ordering::Relaxed);
        Ok(self.list_output_devices())
    }

    pub fn set_channel(&self, channel: Channel<AudioFrame>) {
        if let Ok(mut guard) = self.channel_slot.lock() {
            *guard = Some(channel);
        }
    }

    pub fn add_glow_channel(&self, label: String, channel: Channel<AudioFrame>) {
        if let Ok(mut guard) = self.glow_channel_slot.lock() {
            if let Some((_, existing)) = guard.iter_mut().find(|(l, _)| l == &label) {
                *existing = channel;
            } else {
                guard.push((label, channel));
            }
        }
    }

    pub fn clear_glow_channels(&self) {
        if let Ok(mut guard) = self.glow_channel_slot.lock() {
            guard.clear();
        }
    }

    pub fn retain_glow_channels(&self, labels: &[String]) {
        if let Ok(mut guard) = self.glow_channel_slot.lock() {
            guard.retain(|(l, _)| labels.iter().any(|k| k == l));
        }
    }

    pub fn set_lyrics_channel(&self, channel: Option<Channel<AudioFrame>>) {
        if let Ok(mut guard) = self.lyrics_channel_slot.lock() {
            *guard = channel;
        }
    }

    pub fn set_ui_visibility(&self, focused: bool, visible: bool) {
        self.shared.ui_focused.store(focused, Ordering::Relaxed);
        self.shared.ui_visible.store(visible, Ordering::Relaxed);
    }

    pub fn set_ui_focused(&self, focused: bool) {
        self.shared.ui_focused.store(focused, Ordering::Relaxed);
    }

    pub fn load_and_play_file(
        &self,
        path: PathBuf,
        track: TrackInfo,
        loudness_db: Option<f32>,
    ) -> Result<PlaybackSnapshot, String> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .send(EngineCommand::LoadFile {
                path,
                loudness_db,
                track,
                autoplay: true,
                ack: ack_tx,
            })
            .map_err(|e| format!("Audio engine channel closed: {e}"))?;
        ack_rx
            .recv()
            .map_err(|e| format!("Audio decoder dropped ACK: {e}"))??;
        Ok(self.shared.snapshot())
    }

    pub fn load_and_play_stream(
        &self,
        source: Box<dyn MediaSource>,
        ext: String,
        fallback_path: Option<PathBuf>,
        seek_enabled: Option<Arc<AtomicBool>>,
        bitrate_kbps: Option<u32>,
        loudness_db: Option<f32>,
        track: TrackInfo,
    ) -> Result<PlaybackSnapshot, String> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .send(EngineCommand::LoadStream {
                source,
                ext,
                fallback_path,
                seek_enabled,
                bitrate_kbps,
                loudness_db,
                track,
                autoplay: true,
                ack: ack_tx,
            })
            .map_err(|e| format!("Audio engine channel closed: {e}"))?;
        ack_rx
            .recv()
            .map_err(|e| format!("Audio decoder dropped ACK: {e}"))??;
        Ok(self.shared.snapshot())
    }

    pub fn queue_next_file(
        &self,
        path: PathBuf,
        track: TrackInfo,
        loudness_db: Option<f32>,
    ) -> Result<(), String> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .send(EngineCommand::QueueNextFile {
                path,
                loudness_db,
                track,
                ack: ack_tx,
            })
            .map_err(|e| format!("Audio engine channel closed: {e}"))?;
        ack_rx
            .recv()
            .map_err(|e| format!("Audio decoder dropped ACK: {e}"))?
    }

    pub fn queue_next_stream(
        &self,
        source: Box<dyn MediaSource>,
        ext: String,
        fallback_path: Option<PathBuf>,
        seek_enabled: Option<Arc<AtomicBool>>,
        bitrate_kbps: Option<u32>,
        loudness_db: Option<f32>,
        track: TrackInfo,
    ) -> Result<(), String> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .send(EngineCommand::QueueNextStream {
                source,
                ext,
                fallback_path,
                seek_enabled,
                bitrate_kbps,
                loudness_db,
                track,
                ack: ack_tx,
            })
            .map_err(|e| format!("Audio engine channel closed: {e}"))?;
        ack_rx
            .recv()
            .map_err(|e| format!("Audio decoder dropped ACK: {e}"))?
    }

    pub fn clear_queued_next(&self) {
        let _ = self.cmd_tx.send(EngineCommand::ClearQueuedNext);
    }

    pub fn get_playback_config(&self) -> PlaybackConfig {
        self.shared
            .playback_config
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn set_playback_config(&self, config: PlaybackConfig) -> PlaybackConfig {
        let norm = normalize_playback_config(config);
        if let Ok(mut guard) = self.shared.playback_config.lock() {
            *guard = norm.clone();
        }
        norm
    }

    pub fn play_demo(&self, track: TrackInfo) -> Result<PlaybackSnapshot, String> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .send(EngineCommand::LoadDemo {
                track,
                autoplay: true,
                ack: ack_tx,
            })
            .map_err(|e| format!("Audio engine channel closed: {e}"))?;
        ack_rx
            .recv()
            .map_err(|e| format!("Audio decoder dropped ACK: {e}"))??;
        Ok(self.shared.snapshot())
    }

    pub fn set_playing(&self, playing: bool) -> PlaybackSnapshot {
        let can_play = playing && self.shared.has_source.load(Ordering::Relaxed);
        self.shared.is_playing.store(can_play, Ordering::Relaxed);
        self.shared.snapshot()
    }

    pub fn toggle_play_pause(&self) -> PlaybackSnapshot {
        let was_playing = self.shared.is_playing.load(Ordering::Relaxed);
        let next = !was_playing && self.shared.has_source.load(Ordering::Relaxed);
        self.shared.is_playing.store(next, Ordering::Relaxed);
        self.shared.snapshot()
    }

    pub fn seek_to(&self, position_ms: u64) -> Result<PlaybackSnapshot, String> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .send(EngineCommand::SeekMs {
                target_ms: position_ms,
                ack: ack_tx,
            })
            .map_err(|e| format!("Audio engine channel closed: {e}"))?;
        match ack_rx.recv_timeout(Duration::from_millis(600)) {
            Ok(res) => res?,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(String::from("Still buffering — try seeking again in a moment"));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(String::from("Audio decoder disconnected"));
            }
        }
        Ok(self.shared.snapshot())
    }

    pub fn stop(&self) -> PlaybackSnapshot {
        self.shared.is_playing.store(false, Ordering::Relaxed);
        self.shared.has_source.store(false, Ordering::Relaxed);
        self.shared.frames_played.store(0, Ordering::Relaxed);
        self.shared.seek_base_ms.store(0, Ordering::Relaxed);
        self.shared.decoder_finished.store(false, Ordering::Relaxed);
        let _ = self.cmd_tx.send(EngineCommand::Stop);
        self.shared.snapshot()
    }

    /// Immediately silences output, resets the seekbar/clock, and clears the old source
    /// before resolving the next track over the network.
    pub fn prepare_track_switch(&self, next_track: TrackInfo) {
        self.shared.is_playing.store(false, Ordering::Relaxed);
        self.shared.has_source.store(false, Ordering::Relaxed);
        self.shared.frames_played.store(0, Ordering::Relaxed);
        self.shared.seek_base_ms.store(0, Ordering::Relaxed);
        self.shared
            .duration_ms
            .store(next_track.duration_ms, Ordering::Relaxed);
        self.shared.decoder_finished.store(false, Ordering::Relaxed);
        self.shared.set_current_track_meta(Some(next_track));
        if let Ok(mut guard) = self.shared.playback_error.lock() {
            *guard = None;
        }
        let _ = self.cmd_tx.send(EngineCommand::Stop);
    }

    pub fn set_volume(&self, volume: f32) -> PlaybackSnapshot {
        let clamped = volume.clamp(0.0, 1.0);
        self.shared
            .volume_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
        self.shared.snapshot()
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.shared.snapshot()
    }

    pub fn get_eq_state(&self) -> EqStateResponse {
        let cfg = self
            .shared
            .eq_config
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let sr = self.shared.sample_rate.load(Ordering::Relaxed).max(8000);
        build_eq_state_response(&cfg, sr)
    }

    pub fn set_eq_config(&self, config: EqConfig) -> EqStateResponse {
        let norm = config.normalized();
        if let Ok(mut guard) = self.shared.eq_config.lock() {
            *guard = norm.clone();
        }
        let sr = self.shared.sample_rate.load(Ordering::Relaxed).max(8000);
        let runtime = EqRuntimeParams::from_config(&norm, sr);
        if let Ok(mut prod) = self.eq_swap_prod.lock() {
            let _ = prod.try_push(runtime);
        }
        build_eq_state_response(&norm, sr)
    }
}

fn open_cpal_stream(
    device: &cpal::Device,
    shared: Arc<SharedAudioState>,
    pipe: Arc<Mutex<OutputPipe>>,
) -> Result<Stream, String> {
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Failed to read output config: {e}"))?;
    let sample_rate = supported.sample_rate().0;
    let out_channels = supported.channels() as usize;
    let sample_format = supported.sample_format();
    let stream_config: StreamConfig = supported.into();

    shared.sample_rate.store(sample_rate, Ordering::Relaxed);
    if let Ok(cfg_guard) = shared.eq_config.lock() {
        let runtime = EqRuntimeParams::from_config(&cfg_guard, sample_rate);
        if let Ok(mut p) = pipe.lock() {
            p.dsp.apply_params(runtime);
            p.dsp.reset_states();
        }
    }

    let stream = match sample_format {
        SampleFormat::F32 => {
            build_output_stream::<f32>(device, &stream_config, out_channels, shared, pipe)?
        }
        SampleFormat::I16 => {
            build_output_stream::<i16>(device, &stream_config, out_channels, shared, pipe)?
        }
        SampleFormat::U16 => {
            build_output_stream::<u16>(device, &stream_config, out_channels, shared, pipe)?
        }
        other => return Err(format!("Unsupported audio sample format: {other:?}")),
    };

    stream
        .play()
        .map_err(|e| format!("Failed to start audio stream: {e}"))?;
    Ok(stream)
}

fn build_output_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    out_channels: usize,
    shared: Arc<SharedAudioState>,
    pipe: Arc<Mutex<OutputPipe>>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let err_shared = Arc::clone(&shared);
    let err_fn = move |err| {
        eprintln!("cpal output error: {err}");
        err_shared.stream_broken.store(true, Ordering::Relaxed);
    };

    let mut thread_boosted = false;

    device
        .build_output_stream(
            config,
            move |output: &mut [T], _| {
                if !thread_boosted {
                    thread_boosted = true;
                    win_rt::boost_audio_callback_thread();
                }

                let Ok(mut p) = pipe.try_lock() else {
                    for sample in output.iter_mut() {
                        *sample = T::from_sample(0.0);
                    }
                    return;
                };

                while let Some((new_epoch, new_cons)) = p.swap_cons.try_pop() {
                    p.active_cons = new_cons;
                    p.current_epoch = new_epoch;
                    p.total_frames_consumed = 0;
                    p.next_transition = None;
                    while let Some(stale) = p.pending_trans_cons.try_pop() {
                        if stale.epoch == new_epoch {
                            p.next_transition = Some(stale);
                            break;
                        }
                    }
                    p.dsp.reset_states();
                }

                while let Some(next_eq) = p.eq_swap_cons.try_pop() {
                    p.dsp.apply_params(next_eq);
                }

                let playing = shared.is_playing.load(Ordering::Relaxed);
                if !playing {
                    for sample in output.iter_mut() {
                        *sample = T::from_sample(0.0);
                    }
                    return;
                }

                let volume = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed));
                let mut frames_consumed = 0_u64;
                let mut fft_batch = [0.0_f32; 256];
                let mut fft_idx = 0_usize;

                for frame in output.chunks_mut(out_channels) {
                    let l = p.active_cons.try_pop();
                    let r = p.active_cons.try_pop();

                    match (l, r) {
                        (Some(left), Some(right)) => {
                            frames_consumed += 1;
                            let (eq_l, eq_r) = p.dsp.process_stereo(left, right);
                            let sl = (eq_l * volume).clamp(-1.0, 1.0);
                            let sr = (eq_r * volume).clamp(-1.0, 1.0);

                            for (ch, out_sample) in frame.iter_mut().enumerate() {
                                let v = if ch % 2 == 0 { sl } else { sr };
                                *out_sample = T::from_sample(v);
                            }

                            if fft_idx + 1 >= fft_batch.len() {
                                let _ = p.fft_prod.push_slice(&fft_batch[..fft_idx]);
                                fft_idx = 0;
                            }
                            fft_batch[fft_idx] = sl;
                            fft_batch[fft_idx + 1] = sr;
                            fft_idx += 2;
                        }
                        _ => {
                            for out_sample in frame.iter_mut() {
                                *out_sample = T::from_sample(0.0);
                            }
                        }
                    }
                }

                if fft_idx > 0 {
                    let _ = p.fft_prod.push_slice(&fft_batch[..fft_idx]);
                }

                if frames_consumed > 0 {
                    // Advance monotonic ring-buffer frame counter and flip track clock at the
                    // exact sample boundary where gapless/crossfade Track 2 hits the speakers.
                    if p.next_transition.is_none() {
                        while let Some(cand) = p.pending_trans_cons.try_pop() {
                            if cand.epoch == p.current_epoch {
                                p.next_transition = Some(cand);
                                break;
                            }
                        }
                    }
                    p.total_frames_consumed =
                        p.total_frames_consumed.saturating_add(frames_consumed);
                    let mut triggered_now = false;
                    while let Some(ref tr_ref) = p.next_transition {
                        if tr_ref.epoch < p.current_epoch {
                            p.next_transition = None;
                            continue;
                        }
                        if p.total_frames_consumed >= tr_ref.trigger_frame {
                            if let Some(tr) = p.next_transition.take() {
                                apply_transition_clock(&tr, p.total_frames_consumed, &shared);
                                let _ = p.ready_trans_prod.try_push(tr);
                                triggered_now = true;
                            }
                            while let Some(cand) = p.pending_trans_cons.try_pop() {
                                if cand.epoch == p.current_epoch {
                                    p.next_transition = Some(cand);
                                    break;
                                }
                            }
                        } else {
                            break;
                        }
                    }
                    if !triggered_now {
                        shared
                            .frames_played
                            .fetch_add(frames_consumed, Ordering::Relaxed);
                    }
                } else if shared.decoder_finished.load(Ordering::Relaxed)
                    && p.active_cons.occupied_len() < 2
                {
                    // Natural end of track
                    shared.is_playing.store(false, Ordering::Relaxed);
                    shared.has_source.store(false, Ordering::Relaxed);
                    shared.decoder_finished.store(false, Ordering::Relaxed);
                    shared.ended_count.fetch_add(1, Ordering::Relaxed);
                }
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("Failed to build cpal output stream: {e}"))
}

enum ActiveSource {
    None,
    File(Box<FileSourceState>),
    Demo(DemoSynthState),
}

struct FileSourceState {
    path: Option<PathBuf>,
    probed_duration_ms: u64,
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track_id: u32,
    src_channels: usize,
    codec_name: &'static str,
    is_lossless: bool,
    src_sample_rate: u32,
    bits_per_sample: Option<u32>,
    loudness_db: Option<f32>,
    resampler: StereoResampler,
    pending_stereo: Vec<f32>,
    pending_offset: usize,
    hit_eof: bool,
    aborted: bool,
}

struct QueuedSource {
    fs: Box<FileSourceState>,
    track: TrackInfo,
    quality: String,
    loudness_db: Option<f32>,
}

fn effective_crossfade_ms(active_duration_ms: u64, cfg: &PlaybackConfig) -> u64 {
    if !cfg.crossfade_enabled || active_duration_ms < MIN_CROSSFADE_TRACK_MS {
        return 0;
    }
    let requested_ms = (cfg.crossfade_secs.clamp(1.0, 12.0) * 1000.0) as f32;
    let capped_ms = requested_ms.min(active_duration_ms as f32 / 4.0);
    capped_ms.max(0.0) as u64
}

fn compute_file_bitrate_kbps(path: &PathBuf, is_lossless: bool, duration_ms: u64) -> Option<u32> {
    if is_lossless || duration_ms <= 1000 {
        return None;
    }
    std::fs::metadata(path).ok().and_then(|m| {
        let kbps = (m.len().saturating_mul(8)) / duration_ms;
        u32::try_from(kbps).ok().filter(|&k| k > 0 && k < 2000)
    })
}

fn mix_crossfade_stereo(
    active_samples: &[f32],
    next_samples: &[f32],
    active_gain: &mut f32,
    target_out_gain: f32,
    in_gain: f32,
    smooth_coeff: f32,
    crossfade_pos_frames: &mut u64,
    crossfade_total_frames: u64,
    out: &mut Vec<f32>,
) {
    out.clear();
    let active_frames = active_samples.len() / 2;
    let next_frames = next_samples.len() / 2;
    let total_chunk_frames = active_frames.max(next_frames);
    let denom = crossfade_total_frames.max(1) as f32;
    out.reserve(total_chunk_frames * 2);

    for i in 0..total_chunk_frames {
        let t = (*crossfade_pos_frames as f32 / denom).clamp(0.0, 1.0);
        let (eq_out, eq_in) = equal_power_gains(t);
        *active_gain += (target_out_gain - *active_gain) * smooth_coeff;
        let out_g = *active_gain;
        let (al, ar) = if i < active_frames {
            (active_samples[i * 2], active_samples[i * 2 + 1])
        } else {
            (0.0, 0.0)
        };
        let (nl, nr) = if i < next_frames {
            (next_samples[i * 2], next_samples[i * 2 + 1])
        } else {
            (0.0, 0.0)
        };
        let l = soft_limit(al * eq_out * out_g + nl * eq_in * in_gain);
        let r = soft_limit(ar * eq_out * out_g + nr * eq_in * in_gain);
        out.push(l);
        out.push(r);
        *crossfade_pos_frames = crossfade_pos_frames.saturating_add(1);
    }
}

impl FileSourceState {
    fn pull_stereo_frames(
        &mut self,
        max_frames: usize,
        out: &mut Vec<f32>,
        sample_buf: &mut Option<SampleBuffer<f32>>,
        scratch: &mut Vec<f32>,
    ) -> (usize, Option<String>) {
        out.clear();
        let target_samples = max_frames * 2;
        if target_samples == 0 {
            return (0, None);
        }

        let mut error_msg: Option<String> = None;
        while out.len() < target_samples {
            if self.pending_offset < self.pending_stereo.len() {
                let avail = self.pending_stereo.len() - self.pending_offset;
                let need = target_samples - out.len();
                let take = avail.min(need);
                out.extend_from_slice(&self.pending_stereo[self.pending_offset..self.pending_offset + take]);
                self.pending_offset += take;
                if self.pending_offset >= self.pending_stereo.len() {
                    self.pending_stereo.clear();
                    self.pending_offset = 0;
                }
                continue;
            }

            if self.hit_eof || self.aborted {
                break;
            }

            match self.format.next_packet() {
                Ok(packet) => {
                    if packet.track_id() != self.track_id {
                        continue;
                    }
                    match self.decoder.decode(&packet) {
                        Ok(decoded) => {
                            let spec = *decoded.spec();
                            let frames = decoded.frames();
                            if frames == 0 {
                                continue;
                            }
                            let buf = sample_buf.get_or_insert_with(|| {
                                SampleBuffer::<f32>::new(decoded.capacity() as u64, spec)
                            });
                            if buf.capacity() < frames {
                                *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                            }
                            buf.copy_interleaved_ref(decoded);
                            self.resampler.process_interleaved_to_stereo(
                                buf.samples(),
                                self.src_channels,
                                scratch,
                            );
                            if !scratch.is_empty() {
                                self.pending_stereo.clear();
                                self.pending_stereo.extend_from_slice(scratch);
                                self.pending_offset = 0;
                            }
                        }
                        Err(SymphoniaError::DecodeError(_)) => continue,
                        Err(_) => {
                            self.hit_eof = true;
                            break;
                        }
                    }
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                }
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::Interrupted =>
                {
                    self.aborted = true;
                    break;
                }
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.hit_eof = true;
                    break;
                }
                Err(SymphoniaError::IoError(err)) => {
                    error_msg = Some(format!("Audio stream interrupted: {err}"));
                    self.hit_eof = true;
                    break;
                }
                Err(_) => {
                    self.hit_eof = true;
                    break;
                }
            }
        }

        (out.len() / 2, error_msg)
    }
}

fn format_quality_label(
    codec_name: &str,
    is_lossless: bool,
    src_sample_rate: u32,
    bits_per_sample: Option<u32>,
    bitrate_kbps: Option<u32>,
    source: &str,
) -> String {
    let sr_khz = format!("{:.1} kHz", src_sample_rate as f32 / 1000.0);
    if is_lossless {
        let hi_res = bits_per_sample.unwrap_or(16) >= 24 || src_sample_rate > 48_000;
        let tier = if hi_res { "Lossless Hi-Res" } else { "Lossless" };
        match bits_per_sample {
            Some(b) => format!("{codec_name} · {b}-bit / {sr_khz} ({tier})"),
            None => format!("{codec_name} · {sr_khz} ({tier})"),
        }
    } else {
        let is_aac_320 = bitrate_kbps.unwrap_or(0) >= 300 && source != "local";
        let is_ytm_premium = bitrate_kbps.unwrap_or(0) >= 200 && bitrate_kbps.unwrap_or(0) < 300 && source != "local";
        let origin = match source {
            "local" => "Lossy",
            "spotify" if is_aac_320 => "Spotify Match · 320k AAC",
            "spotify" if is_ytm_premium => "Spotify Match · YTM Premium",
            "spotify" => "Spotify Match · YouTube Lossy",
            _ if is_aac_320 => "320k AAC Fallback",
            _ if is_ytm_premium => "YTM Premium",
            _ => "YouTube Stream · Lossy",
        };
        match bitrate_kbps.filter(|&k| k > 0) {
            Some(kbps) => format!("{codec_name} · {kbps} kbps / {sr_khz} ({origin})"),
            None => format!("{codec_name} · {sr_khz} ({origin})"),
        }
    }
}

impl FileSourceState {
    fn honest_quality_label(&self, source: &str, bitrate_kbps: Option<u32>) -> String {
        format_quality_label(
            self.codec_name,
            self.is_lossless,
            self.src_sample_rate,
            self.bits_per_sample,
            bitrate_kbps,
            source,
        )
    }
}

fn describe_symphonia_codec(codec: CodecType, ext_hint: Option<&str>) -> (&'static str, bool) {
    match codec {
        CODEC_TYPE_FLAC => ("FLAC", true),
        CODEC_TYPE_ALAC => ("ALAC", true),
        CODEC_TYPE_PCM_S16LE
        | CODEC_TYPE_PCM_S16BE
        | CODEC_TYPE_PCM_S24LE
        | CODEC_TYPE_PCM_S24BE
        | CODEC_TYPE_PCM_S32LE
        | CODEC_TYPE_PCM_S32BE
        | CODEC_TYPE_PCM_F32LE
        | CODEC_TYPE_PCM_F64LE
        | CODEC_TYPE_PCM_U8 => ("PCM / WAV", true),
        CODEC_TYPE_AAC => ("AAC", false),
        CODEC_TYPE_MP3 => ("MP3", false),
        CODEC_TYPE_OPUS => ("Opus", false),
        CODEC_TYPE_VORBIS => ("Ogg Vorbis", false),
        _ => match ext_hint.map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("flac") => ("FLAC", true),
            Some("wav") => ("WAV", true),
            Some("alac") => ("ALAC", true),
            Some("m4a") | Some("aac") => ("AAC", false),
            Some("mp3") => ("MP3", false),
            Some("opus") => ("Opus", false),
            Some("ogg") => ("Ogg Vorbis", false),
            _ => ("Compressed Audio", false),
        },
    }
}

struct DemoSynthState {
    sample_idx: u64,
    total_samples: u64,
    device_sample_rate: u32,
}

struct StereoResampler {
    in_rate: u32,
    out_rate: u32,
    pos: f64,
    prev_l: f32,
    prev_r: f32,
}

impl StereoResampler {
    fn new(in_rate: u32, out_rate: u32) -> Self {
        Self {
            in_rate: in_rate.max(1),
            out_rate: out_rate.max(1),
            pos: 0.0,
            prev_l: 0.0,
            prev_r: 0.0,
        }
    }

    fn reset(&mut self) {
        self.pos = 0.0;
        self.prev_l = 0.0;
        self.prev_r = 0.0;
    }

    fn process_interleaved_to_stereo(
        &mut self,
        input: &[f32],
        src_channels: usize,
        out: &mut Vec<f32>,
    ) {
        out.clear();
        if src_channels == 0 || input.is_empty() {
            return;
        }

        let in_frames = input.len() / src_channels;
        if in_frames == 0 {
            return;
        }

        let get_lr = |frame_idx: usize| -> (f32, f32) {
            let base = frame_idx * src_channels;
            if src_channels == 1 {
                let m = input[base];
                (m, m)
            } else {
                (input[base], input[base + 1])
            }
        };

        if self.in_rate == self.out_rate {
            out.reserve(in_frames * 2);
            for i in 0..in_frames {
                let (l, r) = get_lr(i);
                out.push(l);
                out.push(r);
            }
            return;
        }

        let step = self.in_rate as f64 / self.out_rate as f64;
        while self.pos < (in_frames - 1) as f64 {
            let idx = self.pos.floor() as usize;
            let frac = (self.pos - idx as f64) as f32;
            let (l0, r0) = if idx == 0 && self.pos < 1.0 {
                get_lr(0)
            } else {
                get_lr(idx)
            };
            let (l1, r1) = get_lr((idx + 1).min(in_frames - 1));
            out.push(l0 + (l1 - l0) * frac);
            out.push(r0 + (r1 - r0) * frac);
            self.pos += step;
        }
        self.pos -= (in_frames - 1) as f64;
        let (last_l, last_r) = get_lr(in_frames - 1);
        self.prev_l = last_l;
        self.prev_r = last_r;
    }
}

fn open_file_source(path: &PathBuf, out_sample_rate: u32) -> Result<(FileSourceState, u64), String> {
    let file = File::open(path).map_err(|e| format!("Failed to open audio file: {e}"))?;
    let ext = path.extension().and_then(|e| e.to_str());
    open_media_source(Box::new(file), Some(path.clone()), ext, None, out_sample_rate)
}

fn open_media_source(
    source: Box<dyn MediaSource>,
    path: Option<PathBuf>,
    ext_hint: Option<&str>,
    seek_enabled: Option<&Arc<AtomicBool>>,
    out_sample_rate: u32,
) -> Result<(FileSourceState, u64), String> {
    let mss = MediaSourceStream::new(source, Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = ext_hint {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("Unsupported or invalid audio format: {e}"))?;

    if let Some(flag) = seek_enabled {
        flag.store(true, Ordering::Release);
    }

    let format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| String::from("No playable audio track found in source"))?;

    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let src_sample_rate = codec_params.sample_rate.unwrap_or(out_sample_rate);
    let src_channels = codec_params.channels.map(|c| c.count()).unwrap_or(2);

    let duration_ms = match (codec_params.n_frames, codec_params.sample_rate) {
        (Some(n_frames), Some(sr)) if sr > 0 => n_frames.saturating_mul(1000) / sr as u64,
        _ => 0,
    };

    let decoder = symphonia::default::get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Failed to create audio decoder: {e}"))?;

    let (codec_name, is_lossless) = describe_symphonia_codec(codec_params.codec, ext_hint);
    let state = FileSourceState {
        path,
        probed_duration_ms: duration_ms,
        format,
        decoder,
        track_id,
        src_channels,
        codec_name,
        is_lossless,
        src_sample_rate,
        bits_per_sample: codec_params.bits_per_sample,
        loudness_db: None,
        resampler: StereoResampler::new(src_sample_rate, out_sample_rate),
        pending_stereo: Vec::new(),
        pending_offset: 0,
        hit_eof: false,
        aborted: false,
    };

    Ok((state, duration_ms))
}

fn fresh_ring_buffer(
    sample_rate: u32,
    swap_prod: &mut HeapProd<(u64, HeapCons<f32>)>,
    shared: &SharedAudioState,
    current_epoch: &mut u64,
    total_frames_pushed: &mut u64,
) -> HeapProd<f32> {
    let next_epoch = shared.rb_epoch.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    *current_epoch = next_epoch;
    *total_frames_pushed = 0;
    let rb = HeapRb::<f32>::new(sample_rate as usize * 2 * RING_SECONDS);
    let (prod, cons) = rb.split();
    let _ = swap_prod.try_push((next_epoch, cons));
    prod
}

fn promote_queued_source(
    shared: &Arc<SharedAudioState>,
    next: QueuedSource,
    active_gain: &mut f32,
    active_frames_decoded: &mut u64,
    active_seek_base_ms: &mut u64,
    active_duration_ms: &mut u64,
    active_loudness_db: &mut Option<f32>,
    source: &mut ActiveSource,
    next_frames_already_decoded: u64,
    current_epoch: u64,
    total_frames_pushed: u64,
    out_sample_rate: u32,
    pending_trans_prod: &mut HeapProd<PendingTransition>,
) {
    let cfg = shared
        .playback_config
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let track = next.track.clone();
    *active_loudness_db = next.loudness_db;
    *active_duration_ms = next.track.duration_ms;
    *active_seek_base_ms = 0;
    *active_frames_decoded = next_frames_already_decoded;
    *active_gain = compute_loudness_gain(
        next.loudness_db,
        cfg.loudness_norm_enabled,
        cfg.loudness_target_db,
    );

    // Do NOT reset shared.frames_played / seek_base_ms or emit track-transition yet!
    // Up to RING_SECONDS of the previous track are still sitting unplayed in the ring buffer.
    // The real-time audio callback will flip the clock and hand this off to fft_broadcaster_loop
    // at the exact output frame boundary where Track 2 hits the speakers.
    let start_offset_ms =
        next_frames_already_decoded.saturating_mul(1000) / out_sample_rate.max(1) as u64;
    let _ = pending_trans_prod.try_push(PendingTransition {
        epoch: current_epoch,
        trigger_frame: total_frames_pushed,
        start_offset_ms,
        track,
        quality: next.quality,
    });
    *source = ActiveSource::File(next.fs);
    shared.has_source.store(true, Ordering::Relaxed);
}

fn decoder_thread_loop(
    cmd_rx: mpsc::Receiver<EngineCommand>,
    shared: Arc<SharedAudioState>,
    mut swap_prod: HeapProd<(u64, HeapCons<f32>)>,
    mut pending_trans_prod: HeapProd<PendingTransition>,
    _initial_sample_rate: u32,
) {
    win_rt::boost_decoder_thread();
    let mut source = ActiveSource::None;
    let mut queued_next: Option<QueuedSource> = None;
    let mut current_sr = shared.sample_rate.load(Ordering::Relaxed).max(1);
    let mut current_epoch: u64 = 0;
    let mut total_frames_pushed: u64 = 0;
    let mut rb_prod = fresh_ring_buffer(
        current_sr,
        &mut swap_prod,
        &shared,
        &mut current_epoch,
        &mut total_frames_pushed,
    );
    let mut active_sample_buf: Option<SampleBuffer<f32>> = None;
    let mut next_sample_buf: Option<SampleBuffer<f32>> = None;
    let mut resampled_scratch = Vec::<f32>::with_capacity(4096);
    let mut next_resampled_scratch = Vec::<f32>::with_capacity(4096);
    let mut active_chunk = Vec::<f32>::with_capacity(4096);
    let mut next_chunk = Vec::<f32>::with_capacity(4096);
    let mut mix_chunk = Vec::<f32>::with_capacity(4096);

    let mut active_loudness_db: Option<f32> = None;
    let mut active_gain: f32 = 1.0;
    let mut active_frames_decoded: u64 = 0;
    let mut active_seek_base_ms: u64 = 0;
    let mut active_duration_ms: u64 = 0;

    let mut crossfade_active = false;
    let mut crossfade_pos_frames: u64 = 0;
    let mut crossfade_total_frames: u64 = 0;
    let mut next_frames_decoded: u64 = 0;

    loop {
        let out_sample_rate = shared.sample_rate.load(Ordering::Relaxed).max(1);
        if out_sample_rate != current_sr {
            current_sr = out_sample_rate;
            if let ActiveSource::File(ref mut fs) = source {
                fs.resampler.out_rate = out_sample_rate;
            } else if let ActiveSource::Demo(ref mut demo) = source {
                demo.device_sample_rate = out_sample_rate;
            }
            if let Some(ref mut qn) = queued_next {
                qn.fs.resampler.out_rate = out_sample_rate;
            }
        }

        // Drain pending commands; block if nothing is playing/loaded
        let should_block = matches!(source, ActiveSource::None)
            || !shared.is_playing.load(Ordering::Relaxed)
            || shared.decoder_finished.load(Ordering::Relaxed);

        let cmd_opt = if should_block {
            match cmd_rx.recv_timeout(Duration::from_millis(40)) {
                Ok(cmd) => Some(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match cmd_rx.try_recv() {
                Ok(cmd) => Some(cmd),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        };

        if let Some(cmd) = cmd_opt {
            match cmd {
                EngineCommand::LoadFile {
                    path,
                    loudness_db,
                    mut track,
                    autoplay,
                    ack,
                } => {
                    match open_file_source(&path, out_sample_rate) {
                        Ok((mut file_state, probed_dur)) => {
                            file_state.loudness_db = loudness_db;
                            if track.duration_ms == 0 && probed_dur > 0 {
                                track.duration_ms = probed_dur;
                            }
                            let computed_kbps = compute_file_bitrate_kbps(
                                &path,
                                file_state.is_lossless,
                                track.duration_ms,
                            );
                            let quality = file_state.honest_quality_label(&track.source, computed_kbps);
                            let cfg = shared
                                .playback_config
                                .lock()
                                .map(|g| g.clone())
                                .unwrap_or_default();
                            active_loudness_db = loudness_db;
                            active_gain = compute_loudness_gain(
                                loudness_db,
                                cfg.loudness_norm_enabled,
                                cfg.loudness_target_db,
                            );
                            active_frames_decoded = 0;
                            active_seek_base_ms = 0;
                            active_duration_ms = track.duration_ms;
                            queued_next = None;
                            crossfade_active = false;
                            crossfade_pos_frames = 0;
                            crossfade_total_frames = 0;
                            next_frames_decoded = 0;

                            shared.duration_ms.store(track.duration_ms, Ordering::Relaxed);
                            shared.frames_played.store(0, Ordering::Relaxed);
                            shared.seek_base_ms.store(0, Ordering::Relaxed);
                            shared.decoder_finished.store(false, Ordering::Relaxed);
                            if let Ok(mut guard) = shared.audio_quality.lock() {
                                *guard = Some(quality);
                            }
                            shared.set_current_track_meta(Some(track));
                            if let Ok(mut guard) = shared.playback_error.lock() {
                                *guard = None;
                            }
                            rb_prod = fresh_ring_buffer(out_sample_rate, &mut swap_prod, &shared, &mut current_epoch, &mut total_frames_pushed);
                            active_sample_buf = None;
                            next_sample_buf = None;
                            source = ActiveSource::File(Box::new(file_state));
                            shared.has_source.store(true, Ordering::Relaxed);
                            shared.is_playing.store(autoplay, Ordering::Relaxed);
                            let _ = ack.send(Ok(()));
                        }
                        Err(err) => {
                            let _ = ack.send(Err(err));
                        }
                    }
                    continue;
                }
                EngineCommand::LoadStream {
                    source: media_src,
                    ext,
                    fallback_path,
                    seek_enabled,
                    bitrate_kbps,
                    loudness_db,
                    mut track,
                    autoplay,
                    ack,
                } => {
                    match open_media_source(
                        media_src,
                        fallback_path,
                        Some(ext.as_str()),
                        seek_enabled.as_ref(),
                        out_sample_rate,
                    ) {
                        Ok((mut file_state, probed_dur)) => {
                            file_state.loudness_db = loudness_db;
                            if track.duration_ms == 0 && probed_dur > 0 {
                                track.duration_ms = probed_dur;
                            }
                            let quality = file_state.honest_quality_label(&track.source, bitrate_kbps);
                            let cfg = shared
                                .playback_config
                                .lock()
                                .map(|g| g.clone())
                                .unwrap_or_default();
                            active_loudness_db = loudness_db;
                            active_gain = compute_loudness_gain(
                                loudness_db,
                                cfg.loudness_norm_enabled,
                                cfg.loudness_target_db,
                            );
                            active_frames_decoded = 0;
                            active_seek_base_ms = 0;
                            active_duration_ms = track.duration_ms;
                            queued_next = None;
                            crossfade_active = false;
                            crossfade_pos_frames = 0;
                            crossfade_total_frames = 0;
                            next_frames_decoded = 0;

                            shared.duration_ms.store(track.duration_ms, Ordering::Relaxed);
                            shared.frames_played.store(0, Ordering::Relaxed);
                            shared.seek_base_ms.store(0, Ordering::Relaxed);
                            shared.decoder_finished.store(false, Ordering::Relaxed);
                            if let Ok(mut guard) = shared.audio_quality.lock() {
                                *guard = Some(quality);
                            }
                            shared.set_current_track_meta(Some(track));
                            if let Ok(mut guard) = shared.playback_error.lock() {
                                *guard = None;
                            }
                            rb_prod = fresh_ring_buffer(out_sample_rate, &mut swap_prod, &shared, &mut current_epoch, &mut total_frames_pushed);
                            active_sample_buf = None;
                            next_sample_buf = None;
                            source = ActiveSource::File(Box::new(file_state));
                            shared.has_source.store(true, Ordering::Relaxed);
                            shared.is_playing.store(autoplay, Ordering::Relaxed);
                            let _ = ack.send(Ok(()));
                        }
                        Err(err) => {
                            let _ = ack.send(Err(err));
                        }
                    }
                    continue;
                }
                EngineCommand::QueueNextFile {
                    path,
                    loudness_db,
                    mut track,
                    ack,
                } => {
                    match open_file_source(&path, out_sample_rate) {
                        Ok((mut file_state, probed_dur)) => {
                            file_state.loudness_db = loudness_db;
                            if track.duration_ms == 0 && probed_dur > 0 {
                                track.duration_ms = probed_dur;
                            }
                            let computed_kbps = compute_file_bitrate_kbps(
                                &path,
                                file_state.is_lossless,
                                track.duration_ms,
                            );
                            let quality = file_state.honest_quality_label(&track.source, computed_kbps);
                            next_sample_buf = None;
                            next_frames_decoded = 0;
                            if !crossfade_active {
                                queued_next = Some(QueuedSource {
                                    fs: Box::new(file_state),
                                    track,
                                    quality,
                                    loudness_db,
                                });
                            }
                            let _ = ack.send(Ok(()));
                        }
                        Err(err) => {
                            let _ = ack.send(Err(err));
                        }
                    }
                    continue;
                }
                EngineCommand::QueueNextStream {
                    source: media_src,
                    ext,
                    fallback_path,
                    seek_enabled,
                    bitrate_kbps,
                    loudness_db,
                    mut track,
                    ack,
                } => {
                    match open_media_source(
                        media_src,
                        fallback_path,
                        Some(ext.as_str()),
                        seek_enabled.as_ref(),
                        out_sample_rate,
                    ) {
                        Ok((mut file_state, probed_dur)) => {
                            file_state.loudness_db = loudness_db;
                            if track.duration_ms == 0 && probed_dur > 0 {
                                track.duration_ms = probed_dur;
                            }
                            let quality = file_state.honest_quality_label(&track.source, bitrate_kbps);
                            next_sample_buf = None;
                            next_frames_decoded = 0;
                            if !crossfade_active {
                                queued_next = Some(QueuedSource {
                                    fs: Box::new(file_state),
                                    track,
                                    quality,
                                    loudness_db,
                                });
                            }
                            let _ = ack.send(Ok(()));
                        }
                        Err(err) => {
                            let _ = ack.send(Err(err));
                        }
                    }
                    continue;
                }
                EngineCommand::ClearQueuedNext => {
                    if !crossfade_active {
                        queued_next = None;
                        next_sample_buf = None;
                        next_frames_decoded = 0;
                    }
                    continue;
                }
                EngineCommand::LoadDemo { track, autoplay, ack } => {
                    let total_samples = (track.duration_ms.max(1000) * out_sample_rate as u64) / 1000;
                    let quality = format!(
                        "Synthesized Demo · {:.1} kHz",
                        out_sample_rate as f32 / 1000.0
                    );
                    queued_next = None;
                    crossfade_active = false;
                    crossfade_pos_frames = 0;
                    crossfade_total_frames = 0;
                    next_frames_decoded = 0;
                    active_loudness_db = None;
                    active_gain = 1.0;
                    active_frames_decoded = 0;
                    active_seek_base_ms = 0;
                    active_duration_ms = track.duration_ms;
                    shared.duration_ms.store(track.duration_ms, Ordering::Relaxed);
                    shared.frames_played.store(0, Ordering::Relaxed);
                    shared.seek_base_ms.store(0, Ordering::Relaxed);
                    shared.decoder_finished.store(false, Ordering::Relaxed);
                    if let Ok(mut guard) = shared.audio_quality.lock() {
                        *guard = Some(quality);
                    }
                    if let Ok(mut guard) = shared.current_track.lock() {
                        *guard = Some(track);
                    }
                    if let Ok(mut guard) = shared.playback_error.lock() {
                        *guard = None;
                    }
                    rb_prod = fresh_ring_buffer(out_sample_rate, &mut swap_prod, &shared, &mut current_epoch, &mut total_frames_pushed);
                    source = ActiveSource::Demo(DemoSynthState {
                        sample_idx: 0,
                        total_samples,
                        device_sample_rate: out_sample_rate,
                    });
                    shared.has_source.store(true, Ordering::Relaxed);
                    shared.is_playing.store(autoplay, Ordering::Relaxed);
                    let _ = ack.send(Ok(()));
                    continue;
                }
                EngineCommand::SeekMs { target_ms, ack } => {
                    let dur = shared.duration_ms.load(Ordering::Relaxed);
                    let mut seek_res: Result<(), String> = Ok(());
                    let mut final_ms = if dur > 0 { target_ms.min(dur) } else { target_ms };
                    match &mut source {
                        ActiveSource::File(ref mut fs) => {
                            let max_ms = match (dur, fs.probed_duration_ms) {
                                (d, p) if d > 500 && p > 500 => d.min(p).saturating_sub(250),
                                (d, 0) if d > 500 => d.saturating_sub(250),
                                (0, p) if p > 500 => p.saturating_sub(250),
                                _ => final_ms,
                            };
                            final_ms = final_ms.min(max_ms);
                            let secs = final_ms / 1000;
                            let frac = (final_ms % 1000) as f64 / 1000.0;
                            let seek_to = SeekTo::Time {
                                time: Time::new(secs, frac),
                                track_id: Some(fs.track_id),
                            };
                            let mut did_seek = fs.format.seek(SeekMode::Accurate, seek_to).is_ok();
                            if did_seek {
                                fs.decoder.reset();
                            } else if let Some(ref local_path) = fs.path {
                                if local_path.is_file() {
                                    if let Ok((mut reopened, _)) = open_file_source(local_path, out_sample_rate) {
                                        reopened.loudness_db = active_loudness_db;
                                        let retry_seek = SeekTo::Time {
                                            time: Time::new(secs, frac),
                                            track_id: Some(reopened.track_id),
                                        };
                                        if reopened.format.seek(SeekMode::Accurate, retry_seek).is_ok() {
                                            reopened.decoder.reset();
                                            **fs = reopened;
                                            did_seek = true;
                                        }
                                    }
                                }
                            }
                            if did_seek {
                                fs.resampler.reset();
                                fs.pending_stereo.clear();
                                fs.pending_offset = 0;
                                fs.hit_eof = false;
                                fs.aborted = false;
                                if crossfade_active {
                                    queued_next = None;
                                    next_sample_buf = None;
                                    next_frames_decoded = 0;
                                }
                                crossfade_active = false;
                                crossfade_pos_frames = 0;
                                crossfade_total_frames = 0;
                                active_frames_decoded = 0;
                                active_seek_base_ms = final_ms;
                                shared.frames_played.store(0, Ordering::Relaxed);
                                shared.seek_base_ms.store(final_ms, Ordering::Relaxed);
                                shared.decoder_finished.store(false, Ordering::Relaxed);
                                rb_prod = fresh_ring_buffer(out_sample_rate, &mut swap_prod, &shared, &mut current_epoch, &mut total_frames_pushed);
                            } else {
                                seek_res = Err(String::from("Seek is not ready for this stream yet"));
                            }
                        }
                        ActiveSource::Demo(ref mut demo) => {
                            demo.sample_idx =
                                final_ms.saturating_mul(demo.device_sample_rate as u64) / 1000;
                            shared.frames_played.store(0, Ordering::Relaxed);
                            shared.seek_base_ms.store(final_ms, Ordering::Relaxed);
                            shared.decoder_finished.store(false, Ordering::Relaxed);
                            rb_prod = fresh_ring_buffer(out_sample_rate, &mut swap_prod, &shared, &mut current_epoch, &mut total_frames_pushed);
                        }
                        ActiveSource::None => {}
                    }
                    let _ = ack.send(seek_res);
                    continue;
                }
                EngineCommand::Stop => {
                    source = ActiveSource::None;
                    queued_next = None;
                    crossfade_active = false;
                    crossfade_pos_frames = 0;
                    crossfade_total_frames = 0;
                    next_frames_decoded = 0;
                    active_frames_decoded = 0;
                    active_seek_base_ms = 0;
                    active_duration_ms = 0;
                    active_loudness_db = None;
                    active_gain = 1.0;
                    shared.is_playing.store(false, Ordering::Relaxed);
                    shared.has_source.store(false, Ordering::Relaxed);
                    shared.frames_played.store(0, Ordering::Relaxed);
                    shared.seek_base_ms.store(0, Ordering::Relaxed);
                    shared.decoder_finished.store(false, Ordering::Relaxed);
                    if let Ok(mut guard) = shared.audio_quality.lock() {
                        *guard = None;
                    }
                    rb_prod = fresh_ring_buffer(out_sample_rate, &mut swap_prod, &shared, &mut current_epoch, &mut total_frames_pushed);
                    continue;
                }
            }
        }

        if !shared.is_playing.load(Ordering::Relaxed) || shared.decoder_finished.load(Ordering::Relaxed) {
            continue;
        }

        // Keep the 6-second ring buffer generously topped up; only sleep when near full
        let vacant_samples = rb_prod.vacant_len();
        if vacant_samples < 4096 {
            thread::sleep(Duration::from_millis(6));
            continue;
        }

        let cfg = shared
            .playback_config
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let target_active_gain = compute_loudness_gain(
            active_loudness_db,
            cfg.loudness_norm_enabled,
            cfg.loudness_target_db,
        );
        let smooth_coeff = 1.0 - (-1.0 / (out_sample_rate.max(1) as f32 * 0.05)).exp();

        match &mut source {
            ActiveSource::None => {
                thread::sleep(Duration::from_millis(20));
            }
            ActiveSource::Demo(demo) => {
                let mut chunk = [0.0_f32; 1024];
                let frames = chunk.len() / 2;
                let sr = demo.device_sample_rate as f32;
                let mut produced = 0_usize;

                for i in 0..frames {
                    if demo.sample_idx >= demo.total_samples {
                        shared.decoder_finished.store(true, Ordering::Relaxed);
                        break;
                    }
                    let t = demo.sample_idx as f32 / sr;
                    let beat_hz = 112.0 / 60.0;
                    let beat_phase = (t * beat_hz).fract();
                    let kick_env = (-beat_phase * 11.0).exp();
                    let kick = (2.0 * PI * (52.0 + 90.0 * (-beat_phase * 28.0).exp()) * t).sin()
                        * kick_env
                        * 0.42;

                    let bar = ((t * beat_hz / 4.0) as usize) % 4;
                    let roots = [110.0_f32, 87.31, 98.0, 82.41];
                    let r = roots[bar];
                    let pad_l = (2.0 * PI * r * t).sin() * 0.14
                        + (2.0 * PI * (r * 1.5) * t).sin() * 0.10
                        + (2.0 * PI * (r * 2.378) * t).sin() * 0.08
                        + (2.0 * PI * (r * 4.5 + 0.3) * t).sin() * 0.04;
                    let pad_r = (2.0 * PI * (r * 1.002) * t).sin() * 0.14
                        + (2.0 * PI * (r * 1.498) * t).sin() * 0.10
                        + (2.0 * PI * (r * 2.382) * t).sin() * 0.08
                        + (2.0 * PI * (r * 4.5 - 0.3) * t).sin() * 0.04;

                    let shimmer = (2.0 * PI * 880.0 * t).sin() * (1.0 - beat_phase).powi(4) * 0.04;
                    chunk[i * 2] = (kick + pad_l + shimmer).clamp(-0.95, 0.95);
                    chunk[i * 2 + 1] = (kick + pad_r + shimmer * 0.7).clamp(-0.95, 0.95);
                    demo.sample_idx += 1;
                    produced += 2;
                }

                if produced > 0 {
                    let pushed = rb_prod.push_slice(&chunk[..produced]);
                    total_frames_pushed = total_frames_pushed.saturating_add((pushed / 2) as u64);
                    if pushed < produced {
                        thread::sleep(Duration::from_millis(5));
                    }
                }
            }
            ActiveSource::File(fs) => {
                // Check whether we should enter equal-power crossfade now
                if !crossfade_active && queued_next.is_some() && active_duration_ms > 0 {
                    let fade_ms = effective_crossfade_ms(active_duration_ms, &cfg);
                    if fade_ms > 0 {
                        let decoded_ms = active_seek_base_ms
                            .saturating_add(active_frames_decoded.saturating_mul(1000) / out_sample_rate.max(1) as u64);
                        if decoded_ms.saturating_add(fade_ms) >= active_duration_ms {
                            crossfade_active = true;
                            crossfade_pos_frames = 0;
                            crossfade_total_frames =
                                (fade_ms.saturating_mul(out_sample_rate.max(1) as u64) / 1000).max(1);
                            next_frames_decoded = 0;
                        }
                    }
                }

                let max_frames = (vacant_samples / 2).min(1024);

                if crossfade_active {
                    let Some(qn) = queued_next.as_mut() else {
                        crossfade_active = false;
                        continue;
                    };
                    let (a_frames, a_err) = fs.pull_stereo_frames(
                        max_frames,
                        &mut active_chunk,
                        &mut active_sample_buf,
                        &mut resampled_scratch,
                    );
                    if let Some(err) = a_err {
                        if let Ok(mut guard) = shared.playback_error.lock() {
                            *guard = Some(err);
                        }
                    }
                    let (n_frames, _n_err) = qn.fs.pull_stereo_frames(
                        max_frames,
                        &mut next_chunk,
                        &mut next_sample_buf,
                        &mut next_resampled_scratch,
                    );

                    let out_gain = target_active_gain;
                    let in_gain = compute_loudness_gain(
                        qn.loudness_db,
                        cfg.loudness_norm_enabled,
                        cfg.loudness_target_db,
                    );
                    mix_crossfade_stereo(
                        &active_chunk,
                        &next_chunk,
                        &mut active_gain,
                        out_gain,
                        in_gain,
                        smooth_coeff,
                        &mut crossfade_pos_frames,
                        crossfade_total_frames,
                        &mut mix_chunk,
                    );
                    active_frames_decoded = active_frames_decoded.saturating_add(a_frames as u64);
                    next_frames_decoded = next_frames_decoded.saturating_add(n_frames as u64);

                    if !mix_chunk.is_empty() {
                        let pushed = rb_prod.push_slice(&mix_chunk);
                        total_frames_pushed = total_frames_pushed.saturating_add((pushed / 2) as u64);
                    }

                    // Let the incoming track complete its full S-curve fade-in even if the
                    // outgoing track's actual decoded audio ended slightly before duration_ms.
                    let next_done = qn.fs.hit_eof || qn.fs.aborted;
                    if crossfade_pos_frames >= crossfade_total_frames || next_done {
                        if let Some(next_src) = queued_next.take() {
                            crossfade_active = false;
                            crossfade_pos_frames = 0;
                            crossfade_total_frames = 0;
                            let started_frames = next_frames_decoded;
                            next_frames_decoded = 0;
                            promote_queued_source(
                                &shared,
                                next_src,
                                &mut active_gain,
                                &mut active_frames_decoded,
                                &mut active_seek_base_ms,
                                &mut active_duration_ms,
                                &mut active_loudness_db,
                                &mut source,
                                started_frames,
                                current_epoch,
                                total_frames_pushed,
                                out_sample_rate,
                                &mut pending_trans_prod,
                            );
                        }
                    }
                    continue;
                }

                let (frames_read, err_opt) = fs.pull_stereo_frames(
                    max_frames,
                    &mut active_chunk,
                    &mut active_sample_buf,
                    &mut resampled_scratch,
                );
                if let Some(err) = err_opt {
                    if let Ok(mut guard) = shared.playback_error.lock() {
                        *guard = Some(err);
                    }
                }

                if frames_read > 0 {
                    // Apply smoothed per-track loudness normalization gain before pushing to ring buffer
                    let needs_gain =
                        (target_active_gain - 1.0).abs() > 1e-4 || (active_gain - 1.0).abs() > 1e-4;
                    if needs_gain {
                        for frame in active_chunk.chunks_exact_mut(2) {
                            active_gain += (target_active_gain - active_gain) * smooth_coeff;
                            frame[0] = (frame[0] * active_gain).clamp(-1.0, 1.0);
                            frame[1] = (frame[1] * active_gain).clamp(-1.0, 1.0);
                        }
                    } else {
                        active_gain = target_active_gain;
                    }
                    let pushed = rb_prod.push_slice(&active_chunk);
                    total_frames_pushed = total_frames_pushed.saturating_add((pushed / 2) as u64);
                    active_frames_decoded = active_frames_decoded.saturating_add(frames_read as u64);
                }

                if fs.aborted {
                    source = ActiveSource::None;
                    queued_next = None;
                } else if fs.hit_eof {
                    if (cfg.gapless_enabled || cfg.crossfade_enabled) && queued_next.is_some() {
                        if let Some(next_src) = queued_next.take() {
                            promote_queued_source(
                                &shared,
                                next_src,
                                &mut active_gain,
                                &mut active_frames_decoded,
                                &mut active_seek_base_ms,
                                &mut active_duration_ms,
                                &mut active_loudness_db,
                                &mut source,
                                0,
                                current_epoch,
                                total_frames_pushed,
                                out_sample_rate,
                                &mut pending_trans_prod,
                            );
                        }
                    } else {
                        shared.decoder_finished.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_honest_quality_labels_for_premium_and_standard_streams() {
        assert_eq!(
            format_quality_label("AAC", false, 44_100, None, Some(256), "youtube"),
            "AAC · 256 kbps / 44.1 kHz (YTM Premium)"
        );
        assert_eq!(
            format_quality_label("AAC", false, 44_100, None, Some(129), "youtube"),
            "AAC · 129 kbps / 44.1 kHz (YouTube Stream · Lossy)"
        );
        assert_eq!(
            format_quality_label("AAC", false, 44_100, None, Some(256), "spotify"),
            "AAC · 256 kbps / 44.1 kHz (Spotify Match · YTM Premium)"
        );
    }

    #[test]
    fn resampler_upsamples_mono_44100_to_stereo_48000() {
        let mut resampler = StereoResampler::new(44_100, 48_000);
        let input: Vec<f32> = (0..441).map(|i| (i as f32 / 441.0).sin()).collect();
        let mut out = Vec::new();
        resampler.process_interleaved_to_stereo(&input, 1, &mut out);
        // ~480 stereo frames = ~960 f32 samples
        let out_frames = out.len() / 2;
        assert!(
            (475..=485).contains(&out_frames),
            "Expected ~480 resampled frames, got {out_frames}"
        );
        // Mono -> identical L/R channels
        assert!((out[0] - out[1]).abs() < 1e-6);
    }

    #[test]
    fn symphonia_decodes_generated_wav_file() {
        let mut wav_path = std::env::temp_dir();
        wav_path.push("sonido_phase1_test_tone.wav");

        // Write a minimal 0.1s 440Hz mono PCM16 WAV file
        let sample_rate = 44_100_u32;
        let num_samples = 4410_u32;
        let data_size = num_samples * 2;
        let mut bytes = Vec::with_capacity(44 + data_size as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1_u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());
        for i in 0..num_samples {
            let s = ((2.0 * PI * 440.0 * i as f32 / sample_rate as f32).sin() * 12000.0) as i16;
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(&wav_path, &bytes).expect("write temp wav");

        let (mut state, dur_ms) = open_file_source(&wav_path, 48_000).expect("open wav");
        assert!((95..=105).contains(&dur_ms), "Expected ~100ms, got {dur_ms}");
        let packet = state.format.next_packet().expect("read wav packet");
        let decoded = state.decoder.decode(&packet).expect("decode wav packet");
        assert!(decoded.frames() > 0);

        let _ = std::fs::remove_file(&wav_path);
    }

    #[test]
    fn symphonia_probes_m4a_without_eof_seek_when_unseekable() {
        let test_path = std::env::temp_dir().join("sonido_test_blinding.m4a");
        if !test_path.exists() {
            return;
        }
        struct PrefixOnlyReader {
            data: Vec<u8>,
            pos: usize,
        }
        impl std::io::Read for PrefixOnlyReader {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let avail = self.data.len().saturating_sub(self.pos);
                let n = avail.min(buf.len());
                buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
                self.pos += n;
                Ok(n)
            }
        }
        impl std::io::Seek for PrefixOnlyReader {
            fn seek(&mut self, _: std::io::SeekFrom) -> std::io::Result<u64> {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "unseekable stream",
                ))
            }
        }
        impl symphonia::core::io::MediaSource for PrefixOnlyReader {
            fn is_seekable(&self) -> bool {
                false
            }
            fn byte_len(&self) -> Option<u64> {
                None
            }
        }

        // Only give the FIRST 256 KB of the 3.26 MB M4A file!
        let full = std::fs::read(&test_path).unwrap();
        let prefix = full[..262_144.min(full.len())].to_vec();
        let src = Box::new(PrefixOnlyReader { data: prefix, pos: 0 });
        let (mut fs, _dur) = open_media_source(src, None, Some("m4a"), None, 48_000)
            .expect("should probe M4A using only first 256KB!");
        let pkt = fs.format.next_packet().expect("should read first audio packet");
        let decoded = fs.decoder.decode(&pkt).expect("should decode first audio frame");
        assert!(decoded.frames() > 0);
    }

    #[test]
    fn progressive_stream_seeks_backward_after_probe_without_eof() {
        // Test dynamic seekability flip after probe (simulating ProgressiveMediaSource)
        let mut wav_bytes = Vec::<u8>::new();
        let sample_rate = 44_100u32;
        let frames = 44_100u32; // 1.0 second
        let data_bytes = frames * 4;
        wav_bytes.extend_from_slice(b"RIFF");
        wav_bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav_bytes.extend_from_slice(b"WAVEfmt ");
        wav_bytes.extend_from_slice(&16u32.to_le_bytes());
        wav_bytes.extend_from_slice(&1u16.to_le_bytes());
        wav_bytes.extend_from_slice(&2u16.to_le_bytes());
        wav_bytes.extend_from_slice(&sample_rate.to_le_bytes());
        wav_bytes.extend_from_slice(&(sample_rate * 4).to_le_bytes());
        wav_bytes.extend_from_slice(&4u16.to_le_bytes());
        wav_bytes.extend_from_slice(&16u16.to_le_bytes());
        wav_bytes.extend_from_slice(b"data");
        wav_bytes.extend_from_slice(&data_bytes.to_le_bytes());
        for _ in 0..(frames * 2) {
            wav_bytes.extend_from_slice(&1000i16.to_le_bytes());
        }

        struct ToggleSeekReader {
            cursor: std::io::Cursor<Vec<u8>>,
            seek_enabled: Arc<AtomicBool>,
        }
        impl std::io::Read for ToggleSeekReader {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.cursor.read(buf)
            }
        }
        impl std::io::Seek for ToggleSeekReader {
            fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
                self.cursor.seek(pos)
            }
        }
        impl symphonia::core::io::MediaSource for ToggleSeekReader {
            fn is_seekable(&self) -> bool {
                self.seek_enabled.load(Ordering::Acquire)
            }
            fn byte_len(&self) -> Option<u64> {
                if self.seek_enabled.load(Ordering::Acquire) {
                    Some(self.cursor.get_ref().len() as u64)
                } else {
                    None
                }
            }
        }

        let seek_flag = Arc::new(AtomicBool::new(false));
        let src = Box::new(ToggleSeekReader {
            cursor: std::io::Cursor::new(wav_bytes),
            seek_enabled: Arc::clone(&seek_flag),
        });
        let (mut fs, dur_ms) = open_media_source(src, None, Some("wav"), Some(&seek_flag), 48_000)
            .expect("open toggle-seekable wav");
        assert!(seek_flag.load(Ordering::Acquire), "probe should enable seeking after opening");
        assert!((980..=1020).contains(&dur_ms));

        // Read several packets forward, then seek backward and decode without error
        for _ in 0..4 {
            let pkt = fs.format.next_packet().expect("packet before seek");
            let _ = fs.decoder.decode(&pkt).expect("decode before seek");
        }
        fs.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::new(0, 0.1),
                    track_id: Some(fs.track_id),
                },
            )
            .expect("backward seek should succeed");
        fs.decoder.reset();
        let pkt_after = fs.format.next_packet().expect("packet after backward seek");
        let decoded_after = fs.decoder.decode(&pkt_after).expect("decode after backward seek");
        assert!(decoded_after.frames() > 0);
    }

    #[test]
    fn computes_clamped_loudness_gain() {
        // Disabled or missing loudness always yields unity gain
        assert!((compute_loudness_gain(Some(6.0), false, -14.0) - 1.0).abs() < 1e-6);
        assert!((compute_loudness_gain(None, true, -14.0) - 1.0).abs() < 1e-6);

        // Track at 0 dB (exact -14 LUFS) with -14 target -> 1.0
        assert!((compute_loudness_gain(Some(0.0), true, -14.0) - 1.0).abs() < 1e-5);

        // +6 dB louder than -14 LUFS -> attenuate by -6 dB (~0.501)
        let atten = compute_loudness_gain(Some(6.0), true, -14.0);
        assert!((atten - 10.0_f32.powf(-6.0 / 20.0)).abs() < 1e-5);

        // Quiet track -12 dB -> clamped to +6 dB max boost (~1.995)
        let max_boost = compute_loudness_gain(Some(-12.0), true, -14.0);
        assert!((max_boost - 10.0_f32.powf(6.0 / 20.0)).abs() < 1e-5);

        // Extremely loud track +25 dB -> clamped to -18 dB max cut
        let max_cut = compute_loudness_gain(Some(25.0), true, -14.0);
        assert!((max_cut - 10.0_f32.powf(-18.0 / 20.0)).abs() < 1e-5);

        // Target -16 dB ("Quiet") lowers a 0 dB track by 2 dB
        let quiet = compute_loudness_gain(Some(0.0), true, -16.0);
        assert!((quiet - 10.0_f32.powf(-2.0 / 20.0)).abs() < 1e-5);
    }

    #[test]
    fn equal_power_curve_preserves_energy() {
        for step in 0..=20 {
            let t = step as f32 / 20.0;
            let (out_g, in_g) = equal_power_gains(t);
            let power = out_g * out_g + in_g * in_g;
            assert!(
                (power - 1.0).abs() < 1e-5,
                "Expected unit energy at t={t}, got {power}"
            );
        }
        assert!((equal_power_gains(0.0).0 - 1.0).abs() < 1e-6);
        assert!(equal_power_gains(0.0).1.abs() < 1e-6);
        assert!(equal_power_gains(1.0).0.abs() < 1e-6);
        assert!((equal_power_gains(1.0).1 - 1.0).abs() < 1e-6);
        // S-curve warp eases gently near both ends (smaller delta at start than midpoint)
        let start_delta = equal_power_gains(0.05).1 - equal_power_gains(0.0).1;
        let mid_delta = equal_power_gains(0.55).1 - equal_power_gains(0.50).1;
        assert!(start_delta < mid_delta, "expected smooth ease-in slope at t=0");
        // Soft limiter stays transparent below threshold and rounds off overlap peaks
        assert!((soft_limit(0.5) - 0.5).abs() < 1e-6);
        assert!(soft_limit(1.5) < 1.0 && soft_limit(1.5) > 0.92);
    }

    #[test]
    fn dual_source_gapless_and_crossfade_transition() {
        fn write_const_wav(path: &PathBuf, value: i16, frames: u32) {
            let sr = 48_000_u32;
            let data_size = frames * 4;
            let mut bytes = Vec::with_capacity(44 + data_size as usize);
            bytes.extend_from_slice(b"RIFF");
            bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
            bytes.extend_from_slice(b"WAVEfmt ");
            bytes.extend_from_slice(&16_u32.to_le_bytes());
            bytes.extend_from_slice(&1_u16.to_le_bytes());
            bytes.extend_from_slice(&2_u16.to_le_bytes());
            bytes.extend_from_slice(&sr.to_le_bytes());
            bytes.extend_from_slice(&(sr * 4).to_le_bytes());
            bytes.extend_from_slice(&4_u16.to_le_bytes());
            bytes.extend_from_slice(&16_u16.to_le_bytes());
            bytes.extend_from_slice(b"data");
            bytes.extend_from_slice(&data_size.to_le_bytes());
            for _ in 0..(frames * 2) {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            std::fs::write(path, &bytes).expect("write test wav");
        }

        let dir = std::env::temp_dir();
        let wav_a = dir.join("sonido_dual_src_a.wav");
        let wav_b = dir.join("sonido_dual_src_b.wav");
        write_const_wav(&wav_a, 16_384, 512);
        write_const_wav(&wav_b, 8_192, 512);

        let (mut fs_a, _) = open_file_source(&wav_a, 48_000).expect("open wav a");
        let (mut fs_b, _) = open_file_source(&wav_b, 48_000).expect("open wav b");
        let mut buf_a = None;
        let mut buf_b = None;
        let mut scratch_a = Vec::new();
        let mut scratch_b = Vec::new();
        let mut chunk_a = Vec::new();
        let mut chunk_b = Vec::new();
        let mut mixed = Vec::new();

        let (na, _) = fs_a.pull_stereo_frames(512, &mut chunk_a, &mut buf_a, &mut scratch_a);
        let (nb, _) = fs_b.pull_stereo_frames(512, &mut chunk_b, &mut buf_b, &mut scratch_b);
        assert_eq!(na, 512);
        assert_eq!(nb, 512);

        // Verify equal-power crossfade starts near A (~0.5) and finishes near B (~0.25)
        let mut cf_pos = 0_u64;
        let mut cf_active_gain = 1.0_f32;
        mix_crossfade_stereo(
            &chunk_a,
            &chunk_b,
            &mut cf_active_gain,
            1.0,
            1.0,
            1.0,
            &mut cf_pos,
            512,
            &mut mixed,
        );
        assert_eq!(cf_pos, 512);
        assert_eq!(mixed.len(), 1024);
        assert!((mixed[0] - 0.5).abs() < 0.01, "start sample should match A: {}", mixed[0]);
        assert!((mixed[1022] - 0.25).abs() < 0.01, "end sample should match B: {}", mixed[1022]);

        // Verify gapless concatenation yields zero missing frames
        let (na_rest, _) = fs_a.pull_stereo_frames(64, &mut chunk_a, &mut buf_a, &mut scratch_a);
        assert_eq!(na_rest, 0);
        assert!(fs_a.hit_eof);

        // Short tracks (<10s) must never crossfade
        let cfg = PlaybackConfig {
            gapless_enabled: true,
            crossfade_enabled: true,
            crossfade_secs: 6.0,
            loudness_norm_enabled: false,
            loudness_target_db: -14.0,
            preferred_audio_quality: String::from("highest"),
        };
        assert_eq!(effective_crossfade_ms(5_000, &cfg), 0);
        assert_eq!(effective_crossfade_ms(16_000, &cfg), 4_000);
        assert_eq!(effective_crossfade_ms(180_000, &cfg), 6_000);

        let _ = std::fs::remove_file(&wav_a);
        let _ = std::fs::remove_file(&wav_b);
    }

    #[test]
    fn applies_sample_accurate_transition_clock_overshoot() {
        let shared = SharedAudioState {
            is_playing: AtomicBool::new(true),
            has_source: AtomicBool::new(true),
            volume_bits: AtomicU32::new(0.8_f32.to_bits()),
            frames_played: AtomicU64::new(480_000),
            seek_base_ms: AtomicU64::new(170_000),
            duration_ms: AtomicU64::new(180_000),
            ended_count: AtomicU64::new(0),
            decoder_finished: AtomicBool::new(false),
            sample_rate: AtomicU32::new(48_000),
            audio_quality: Mutex::new(None),
            current_track: Mutex::new(None),
            current_track_id: Mutex::new(None),
            track_seq: AtomicU64::new(0),
            rb_epoch: AtomicU64::new(1),
            ui_focused: AtomicBool::new(true),
            ui_visible: AtomicBool::new(true),
            playback_error: Mutex::new(None),
            stream_broken: AtomicBool::new(false),
            active_device_name: Mutex::new(String::new()),
            preferred_device_name: Mutex::new(None),
            eq_config: Mutex::new(EqConfig::default()),
            playback_config: Mutex::new(PlaybackConfig::default()),
        };

        // Simulate Track 2 starting at frame 500_000 and callback ending at frame 500_480 (10 ms overshoot)
        let tr = PendingTransition {
            epoch: 1,
            trigger_frame: 500_000,
            start_offset_ms: 0,
            track: crate::metadata::demo_track_info(),
            quality: String::from("FLAC"),
        };
        apply_transition_clock(&tr, 500_480, &shared);
        assert_eq!(shared.seek_base_ms.load(Ordering::Relaxed), 0);
        assert_eq!(shared.frames_played.load(Ordering::Relaxed), 480);
        assert_eq!(shared.position_ms(), 10);

        // Crossfade handoff starting 4000 ms into Track 2 with 240-frame overshoot (5 ms)
        let tr_cf = PendingTransition {
            epoch: 1,
            trigger_frame: 600_000,
            start_offset_ms: 4_000,
            track: crate::metadata::demo_track_info(),
            quality: String::from("FLAC"),
        };
        apply_transition_clock(&tr_cf, 600_240, &shared);
        assert_eq!(shared.position_ms(), 4_005);
    }

    #[test]
    #[ignore]
    fn live_audio_engine_advances_clock_over_cpal() {
        let engine = AudioEngine::new().expect("AudioEngine::new");
        let demo = crate::metadata::demo_track_info();
        engine.set_volume(0.15);
        let s0 = engine.play_demo(demo).expect("play_demo");
        std::thread::sleep(Duration::from_millis(1500));
        let s1 = engine.snapshot();
        println!("Start pos={}ms playing={} | After 1.5s pos={}ms playing={}", s0.position_ms, s0.is_playing, s1.position_ms, s1.is_playing);
        assert!(s1.is_playing, "Expected still playing");
        assert!(s1.position_ms >= 900, "Expected position_ms >= 900ms, got {}", s1.position_ms);
    }
}

fn send_audio_frame(
    channel_slot: Option<&Arc<Mutex<Option<Channel<AudioFrame>>>>>,
    glow_slot: &Arc<Mutex<Vec<(String, Channel<AudioFrame>)>>>,
    lyrics_slot: &Arc<Mutex<Option<Channel<AudioFrame>>>>,
    frame: &AudioFrame,
) {
    if let Some(slot) = channel_slot {
        if let Ok(guard) = slot.lock() {
            if let Some(ch) = guard.as_ref() {
                let _ = ch.send(frame.clone());
            }
        }
    }
    if let Ok(mut guard) = glow_slot.lock() {
        guard.retain(|(_, ch)| ch.send(frame.clone()).is_ok());
    }
    if let Ok(guard) = lyrics_slot.lock() {
        if let Some(ch) = guard.as_ref() {
            let _ = ch.send(frame.clone());
        }
    }
}

fn fft_broadcaster_loop(
    mut fft_cons: HeapCons<f32>,
    mut ready_trans_cons: HeapCons<PendingTransition>,
    shared: Arc<SharedAudioState>,
    channel_slot: Arc<Mutex<Option<Channel<AudioFrame>>>>,
    glow_slot: Arc<Mutex<Vec<(String, Channel<AudioFrame>)>>>,
    lyrics_slot: Arc<Mutex<Option<Channel<AudioFrame>>>>,
) {
    let mut analyzer = FftAnalyzer::new();
    let mut scratch = [0.0_f32; 2048];
    let mut was_playing = false;
    let mut cached_track_seq = u64::MAX;
    let mut cached_track_id: Option<String> = None;

    loop {
        let visible = shared.ui_visible.load(Ordering::Relaxed);
        let focused = shared.ui_focused.load(Ordering::Relaxed);
        let has_overlays = glow_slot.lock().ok().map(|g| !g.is_empty()).unwrap_or(false)
            || lyrics_slot.lock().ok().map(|g| g.is_some()).unwrap_or(false);
        let need_fft = (visible && focused) || has_overlays;

        let sleep_ms = if need_fft {
            16 // Full 60Hz only when main window is actively focused or an overlay is enabled
        } else if visible {
            250 // 4Hz position-only heartbeat when unfocused in the background
        } else {
            500 // 2Hz lightweight heartbeat when minimized/hidden without overlays
        };

        thread::sleep(Duration::from_millis(sleep_ms));

        // Emit any sample-accurate gapless/crossfade transitions triggered by the audio callback.
        let active_epoch = shared.rb_epoch.load(Ordering::Acquire);
        while let Some(tr) = ready_trans_cons.try_pop() {
            if tr.epoch != active_epoch {
                continue;
            }
            if let Ok(mut guard) = shared.audio_quality.lock() {
                *guard = Some(tr.quality);
            }
            shared.set_current_track_meta(Some(tr.track.clone()));
            if let Ok(mut guard) = shared.playback_error.lock() {
                *guard = None;
            }
            shared.has_source.store(true, Ordering::Relaxed);
            let snapshot = shared.snapshot();
            emit_track_transition(TrackTransitionEvent {
                track: tr.track,
                snapshot,
            });
        }

        let seq = shared.track_seq.load(Ordering::Acquire);
        if seq != cached_track_seq {
            cached_track_seq = seq;
            cached_track_id = shared.current_track_id.lock().ok().and_then(|g| g.clone());
        }

        let is_playing = shared.is_playing.load(Ordering::Relaxed);

        // Drain FFT ring buffer continuously so old audio never piles up
        let mut popped = 0_usize;
        loop {
            let n = fft_cons.pop_slice(&mut scratch);
            if n == 0 {
                break;
            }
            popped = n;
            if n < scratch.len() {
                break;
            }
        }

        // Skip FFT + heavy spectrum IPC whenever main UI is unfocused/hidden and no overlays are active
        if !need_fft {
            if is_playing || was_playing {
                was_playing = is_playing;
                let frame = AudioFrame {
                    track_id: cached_track_id.clone(),
                    position_ms: shared.position_ms(),
                    duration_ms: shared.duration_ms.load(Ordering::Relaxed),
                    is_playing,
                    sub_bass: 0.0,
                    bass: 0.0,
                    mid: 0.0,
                    high: 0.0,
                    energy: 0.0,
                    beat: 0.0,
                    spectrum: Vec::new(),
                };
                if let Ok(guard) = channel_slot.lock() {
                    if let Some(ch) = guard.as_ref() {
                        let _ = ch.send(frame);
                    }
                }
            }
            continue;
        }

        if is_playing && popped >= 2 {
            let even_len = popped - (popped % 2);
            let sr = shared.sample_rate.load(Ordering::Relaxed);
            analyzer.push_stereo_interleaved(&scratch[..even_len]);
            let metrics = analyzer.compute(sr);
            was_playing = true;

            let frame = AudioFrame {
                track_id: cached_track_id.clone(),
                position_ms: shared.position_ms(),
                duration_ms: shared.duration_ms.load(Ordering::Relaxed),
                is_playing: true,
                sub_bass: metrics.sub_bass,
                bass: metrics.bass,
                mid: metrics.mid,
                high: metrics.high,
                energy: metrics.energy,
                beat: metrics.beat,
                spectrum: metrics.spectrum,
            };
            send_audio_frame(
                if visible && focused {
                    Some(&channel_slot)
                } else {
                    None
                },
                &glow_slot,
                &lyrics_slot,
                &frame,
            );
        } else if !is_playing && was_playing {
            // Send a couple of decay frames then go completely idle (0 IPC overhead when paused)
            analyzer.decay();
            let metrics = analyzer.snapshot();
            if metrics.energy < 0.01 {
                was_playing = false;
            }
            let frame = AudioFrame {
                track_id: cached_track_id.clone(),
                position_ms: shared.position_ms(),
                duration_ms: shared.duration_ms.load(Ordering::Relaxed),
                is_playing: false,
                sub_bass: metrics.sub_bass,
                bass: metrics.bass,
                mid: metrics.mid,
                high: metrics.high,
                energy: metrics.energy,
                beat: metrics.beat,
                spectrum: metrics.spectrum,
            };
            send_audio_frame(
                if visible && focused {
                    Some(&channel_slot)
                } else {
                    None
                },
                &glow_slot,
                &lyrics_slot,
                &frame,
            );
        }
    }
}
