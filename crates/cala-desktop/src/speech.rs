//! Audio capture and recognition run off the UI thread. Only a finished
//! transcript enters a composer. No audio file or model is loaded on startup.
use super::*;
use anyhow::{Context as _, Result, ensure};
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
};

pub(crate) struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub feature: &'static str,
    pub bytes: u64,
    digest: &'static str,
}
pub(crate) const APPLE: Model = Model {
    id: "apple",
    name: "Apple Speech",
    feature: "speechSystem",
    bytes: 0,
    digest: "",
};
// The four multilingual models in VoiceModels.tsx in whisper.cpp's q8 format.
// Identifiers and SHA-256 from the Hugging Face tree (ggml-{id}-q8_0.bin).
pub(crate) const MODELS: [Model; 4] = [
    Model {
        id: "tiny",
        name: "Whisper Tiny",
        feature: "speechLight",
        bytes: 43_537_433,
        digest: "c2085835d3f50733e2ff6e4b41ae8a2b8d8110461e18821b09a15c40c42d1cca",
    },
    Model {
        id: "base",
        name: "Whisper Base",
        feature: "speechBalanced",
        bytes: 81_768_585,
        digest: "c577b9a86e7e048a0b7eada054f4dd79a56bbfa911fbdacf900ac5b567cbb7d9",
    },
    Model {
        id: "small",
        name: "Whisper Small",
        feature: "speechAccurate",
        bytes: 264_464_607,
        digest: "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f",
    },
    Model {
        id: "large-v3-turbo",
        name: "Whisper Large v3 Turbo",
        feature: "speechQuality",
        bytes: 874_188_075,
        digest: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
    },
];
impl Model {
    fn path(&self) -> PathBuf {
        data_dir()
            .join("speech")
            .join(format!("ggml-{}-q8_0.bin", self.id))
    }
    pub fn installed(&self) -> bool {
        fs::metadata(self.path()).is_ok_and(|m| m.len() == self.bytes)
    }
    pub fn install(&self, stop: &AtomicBool, progress: &AtomicU32) -> Result<()> {
        let dest = self.path();
        fs::create_dir_all(dest.parent().unwrap())?;
        let part = dest.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
        let fetch = || -> Result<()> {
            let mut stream = reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(20))
                .timeout(Duration::from_secs(3600))
                .build()?
                .get(format!(
                    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-{}-q8_0.bin",
                    self.id
                ))
                .send()?
                .error_for_status()?;
            let mut file = fs::File::create(&part)?;
            let mut total = 0;
            let mut bytes = vec![0; 256 * 1024];
            let mut digest = Sha256::new();
            loop {
                ensure!(!stop.load(Relaxed), "cancelled");
                let n = stream.read(&mut bytes)?;
                if n == 0 {
                    break;
                }
                file.write_all(&bytes[..n])?;
                digest.update(&bytes[..n]);
                total += n as u64;
                progress.store(total as u32, Relaxed);
            }
            ensure!(
                self.bytes == total && format!("{:x}", digest.finalize()) == self.digest,
                "incomplete model"
            );
            file.sync_all()?;
            drop(file);
            fs::rename(&part, &dest)?;
            Ok(())
        };
        let result = fetch();
        if result.is_err() {
            let _ = fs::remove_file(part);
        }
        result
    }
}
fn helper() -> PathBuf {
    let local = std::env::current_exe()
        .unwrap_or_default()
        .with_file_name("cala-speech");
    if local.is_file() {
        local
    } else {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../desktop/dist/cala-speech"
        ))
    }
}
pub(crate) fn installed_locales() -> Vec<String> {
    if !cfg!(target_os = "macos") {
        return vec![];
    }
    Command::new(helper())
        .output()
        .ok()
        .and_then(|r| serde_json::from_slice(&r.stdout).ok())
        .unwrap_or_default()
}
pub(crate) fn devices() -> Result<Vec<(String, String)>> {
    Ok(cpal::default_host()
        .input_devices()?
        .filter_map(|d| {
            Some((
                d.id().ok()?.to_string(),
                d.description().ok()?.name().to_owned(),
            ))
        })
        .collect())
}
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn cala_audio_allowed(prompt: bool) -> bool;
    fn cala_locale_name(
        id: *const std::ffi::c_char,
        language: *const std::ffi::c_char,
    ) -> *mut std::ffi::c_char;
    fn cala_release_string(p: *mut std::ffi::c_char);
}
pub(crate) fn locale_name(id: &str, _language: &str) -> String {
    #[cfg(target_os = "macos")]
    if let (Ok(code), Ok(lang)) = (
        std::ffi::CString::new(id),
        std::ffi::CString::new(_language),
    ) {
        unsafe {
            let ptr = cala_locale_name(code.as_ptr(), lang.as_ptr());
            let display = std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned();
            cala_release_string(ptr);
            if !display.is_empty() {
                return display;
            }
        }
    }
    id.into()
}
pub(crate) fn permission(prompt: bool) -> bool {
    #[cfg(target_os = "macos")]
    unsafe {
        cala_audio_allowed(prompt)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = prompt;
        true
    }
}
pub(crate) enum Event {
    Recording,
    Level(f32),
    Processing,
    Audio(Arc<Vec<i16>>),
    Done(String),
    Failed(&'static str),
}
#[derive(Clone, Default)]
pub(crate) struct Control {
    pub stop: Arc<AtomicBool>,
    pub hands_free: bool,
    pub cancel: Arc<AtomicBool>,
}
impl Control {
    pub fn skip(&self) -> bool {
        self.cancel.load(Relaxed)
    }
    fn done(&self) -> bool {
        self.stop.load(Relaxed) || self.skip()
    }
}
#[derive(Default)]
struct Recording {
    samples: Vec<i16>,
    sum: f32,
    count: f32,
    phase: u32,
    level: f32,
}
impl Recording {
    // Integrate the input over 1/16000 s windows, accounting for fractional
    // sample boundaries at 44.1 kHz. Kept across device buffer boundaries.
    fn push<T: Sample>(&mut self, buffer: &[T], channels: usize, rate: u32)
    where
        f32: FromSample<T>,
    {
        let mut peak = 0f32;
        for frame in buffer.chunks_exact(channels) {
            let sample = frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32;
            peak = peak.max(sample.abs());
            let mut left = 16_000;
            while left > 0 {
                let step = left.min(rate - self.phase);
                self.sum += sample * step as f32;
                self.count += step as f32;
                self.phase += step;
                left -= step;
                if self.phase == rate {
                    self.samples
                        .push((self.sum / self.count * 32767.).round() as i16);
                    self.phase = 0;
                    self.sum = 0.;
                    self.count = 0.;
                }
            }
        }
        self.level = (self.level * 0.75).max((peak * 4.).min(1.));
    }
}
fn microphone<T: SizedSample>(
    dev: &cpal::Device,
    config: &cpal::StreamConfig,
    audio: Arc<Mutex<Recording>>,
    failed: Arc<AtomicBool>,
) -> Result<cpal::Stream>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let rate = config.sample_rate;
    Ok(dev.build_input_stream(
        config,
        move |buffer: &[T], _| {
            if let Ok(mut state) = audio.lock() {
                state.push(buffer, channels, rate)
            }
        },
        move |_| failed.store(true, Relaxed),
        None,
    )?)
}
// The shortcut listens for speech, then submits after 750 ms of silence.
// Measure 16 ms windows of the same mono PCM the recognizer receives.
#[derive(Default)]
struct Endpoint {
    read: usize,
    last: Option<usize>,
}
impl Endpoint {
    fn check(&mut self, audio: &[i16]) -> Option<bool> {
        for samples in audio[self.read..].as_chunks::<256>().0 {
            self.read += samples.len();
            let power =
                samples.iter().map(|x| (*x as f32).powi(2)).sum::<f32>() / samples.len() as f32;
            if power > (32768.0_f32 * 35. / 128. * 0.08).powi(2) {
                self.last = Some(self.read)
            }
            if let Some(last) = self.last {
                if self.read - last >= 12000 {
                    return Some(true);
                }
            } else if self.read >= 96000 {
                return Some(false);
            }
        }
        None
    }
}
fn capture(device: &str, control: &Control, tx: &async_channel::Sender<Event>) -> Result<Vec<i16>> {
    let host = cpal::default_host();
    let dev = if device.is_empty() {
        host.default_input_device()
    } else {
        host.input_devices()?
            .find(|d| d.id().is_ok_and(|x| x.to_string() == device))
    }
    .context("microphone")?;
    let conf = dev.default_input_config()?;
    let audio = Arc::new(Mutex::new(Recording::default()));
    let failed = Arc::new(AtomicBool::new(false));
    macro_rules! input {
        ($t:ty) => {
            microphone::<$t>(&dev, &conf.config(), audio.clone(), failed.clone())?
        };
    }
    let stream = match conf.sample_format() {
        SampleFormat::F32 => input!(f32),
        SampleFormat::F64 => input!(f64),
        SampleFormat::I16 => input!(i16),
        SampleFormat::I32 => input!(i32),
        SampleFormat::U16 => input!(u16),
        SampleFormat::U8 => input!(u8),
        _ => anyhow::bail!("sample format"),
    };
    if control.done() {
        return Ok(Vec::new());
    }
    stream.play()?;
    tx.send_blocking(Event::Recording).ok();
    let mut endpoint = Endpoint::default();
    while !control.done() && !tx.is_closed() {
        std::thread::sleep(Duration::from_millis(55));
        ensure!(!failed.load(Relaxed), "audio input");
        if let Ok(audio) = audio.lock() {
            let _ = tx.try_send(Event::Level(audio.level));
            if control.hands_free
                && let Some(heard) = endpoint.check(&audio.samples)
            {
                if !heard {
                    return Ok(Vec::new());
                }
                break;
            }
        }
    }
    drop(stream);
    let mut recording = audio.lock().unwrap();
    Ok(std::mem::take(&mut recording.samples))
}
fn output<T: SizedSample + FromSample<f32>>(
    dev: &cpal::Device,
    config: &cpal::StreamConfig,
    pcm: Arc<Vec<i16>>,
    done: Arc<AtomicBool>,
) -> Result<cpal::Stream> {
    let channels = config.channels as usize;
    let rate = config.sample_rate as u64;
    let mut index = 0u64;
    let failed = done.clone();
    Ok(dev.build_output_stream(
        config,
        move |buffer: &mut [T], _| {
            for frame in buffer.chunks_exact_mut(channels) {
                let offset = (index * 16_000 / rate) as usize;
                let x = pcm.get(offset).copied().unwrap_or(0) as f32 / 32768.;
                frame.fill(T::from_sample(x));
                index += 1;
            }
            if index * 16_000 / rate >= pcm.len() as u64 + 1600 {
                done.store(true, Relaxed)
            }
        },
        move |_| failed.store(true, Relaxed),
        None,
    )?)
}
pub(crate) fn playback(pcm: Arc<Vec<i16>>, done: Arc<AtomicBool>) -> Result<()> {
    let dev = cpal::default_host()
        .default_output_device()
        .context("output")?;
    let conf = dev.default_output_config()?;
    macro_rules! out {
        ($t:ty) => {
            output::<$t>(&dev, &conf.config(), pcm, done.clone())?
        };
    }
    let stream = match conf.sample_format() {
        SampleFormat::F32 => out!(f32),
        SampleFormat::F64 => out!(f64),
        SampleFormat::I16 => out!(i16),
        SampleFormat::I32 => out!(i32),
        SampleFormat::U16 => out!(u16),
        _ => anyhow::bail!("audio output"),
    };
    stream.play()?;
    while !done.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(40))
    }
    Ok(())
}
fn recognize(pcm: &[i16], model: &str, language: &str) -> Result<String> {
    if model == "apple" {
        let mut cmd = Command::new(helper())
            .arg(language)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut input = cmd.stdin.take().context("speech stdin")?;
        for block in pcm.chunks(32768) {
            input.write_all(
                &block
                    .iter()
                    .flat_map(|s| s.to_le_bytes())
                    .collect::<Vec<_>>(),
            )?;
        }
        drop(input);
        let output = cmd.wait_with_output()?;
        ensure!(output.status.success(), "Apple Speech");
        return Ok(String::from_utf8(output.stdout)?.trim().to_owned());
    }
    let file = MODELS
        .iter()
        .find(|m| m.id == model)
        .context("model")?
        .path();
    whisper_rs::install_logging_hooks();
    let engine = whisper_rs::WhisperContext::new_with_params(
        file,
        whisper_rs::WhisperContextParameters::default(),
    )?;
    let mut params =
        whisper_rs::FullParams::new(whisper_rs::SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(if matches!(language, "auto" | "") {
        None
    } else {
        Some(language)
    });
    params.set_translate(false);
    params.set_print_realtime(false);
    params.set_print_progress(false);
    params.set_print_timestamps(false);
    params.set_print_special(false);
    params.set_no_timestamps(true);
    let mut state = engine.create_state()?;
    let audio = pcm.iter().map(|s| *s as f32 / 32768.).collect::<Vec<_>>();
    state.full(params, &audio)?;
    let mut out = String::new();
    for segment in state.as_iter() {
        out.push_str(&segment.to_str_lossy()?)
    }
    Ok(out.trim().to_owned())
}
pub(crate) fn dictate(
    model: String,
    language: String,
    device: String,
    test: bool,
    prompt: bool,
    control: Control,
) -> async_channel::Receiver<Event> {
    let (tx, rx) = async_channel::unbounded();
    std::thread::spawn(move || {
        let run = || -> std::result::Result<(), &'static str> {
            if !permission(prompt) {
                return Err("allowMicrophoneAccessInSystemOrBrowser");
            }
            if control.done() {
                return Ok(());
            }
            let audio = Arc::new(
                capture(&device, &control, &tx).map_err(|_| "couldNotReadMicrophoneDevices")?,
            );
            if control.skip() || tx.is_closed() {
                return Ok(());
            }
            if control.hands_free && audio.is_empty() {
                let _ = tx.send_blocking(Event::Done(String::new()));
                return Ok(());
            }
            if test {
                let _ = tx.send_blocking(Event::Audio(audio.clone()));
            }
            let _ = tx.send_blocking(Event::Processing);
            let value = if audio.len() < 3200 {
                String::new()
            } else {
                recognize(&audio, &model, &language).map_err(|_| "speechUnavailable")?
            };
            let _ = tx.send_blocking(Event::Done(value));
            Ok(())
        };
        if let Err(key) = run() {
            let _ = tx.send_blocking(Event::Failed(key));
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::{MODELS, Recording};
    #[test]
    fn shortcut_cancels_silence_and_waits_for_the_end_of_speech() {
        let mut quiet = super::Endpoint::default();
        let samples = vec![120; 96000];
        assert!(quiet.check(&samples[..95000]).is_none());
        assert_eq!(quiet.check(&samples), Some(false));
        let mut listener = super::Endpoint::default();
        let mut speech = vec![1600; 16000];
        speech.resize(27200, 0);
        assert_eq!(listener.check(&speech), None);
        speech.extend([1200; 512]);
        assert_eq!(listener.check(&speech), None);
        speech.extend([0; 12500]);
        assert_eq!(listener.check(&speech), Some(true));
    }
    #[test]
    fn continuous_resample() {
        for rate in [8000, 16000, 44100, 48000] {
            let mut out = Recording::default();
            let input = [0.2f32, 0.8].repeat(rate as usize);
            for buffer in input.chunks(414) {
                out.push(buffer, 2, rate)
            }
            assert_eq!(out.samples.len(), 16000);
            assert!(out.samples.iter().all(|s| (*s - 16384).abs() < 2));
        }
    }
    #[test]
    #[ignore = "Requires a local synthetic speech sample and an installed model"]
    fn local_transcription() {
        let bytes = std::fs::read(std::env::var_os("CALA_TEST_PCM").unwrap()).unwrap();
        let pcm = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(i16::from_le_bytes)
            .collect::<Vec<_>>();
        let model = std::env::var("CALA_TEST_SPEECH").unwrap();
        let text =
            super::recognize(&pcm, &model, if model == "apple" { "zh_CN" } else { "zh" }).unwrap();
        eprintln!("{} · {}", model, text);
        assert!(text.contains("中文") || text.contains("你好"))
    }
    #[test]
    #[ignore = "Downloads the public multilingual Tiny model into the test directory"]
    fn install_tiny() {
        assert!(std::env::var_os("CALA_DATA_DIR").is_some());
        MODELS[0]
            .install(&Default::default(), &Default::default())
            .unwrap();
        assert!(MODELS[0].installed());
    }
}
