use crate::voices::{load_voice_embedding, vocab_map};
#[cfg(not(windows))]
use anyhow::Context;
use anyhow::{anyhow, Result};
use hound::{SampleFormat, WavSpec, WavWriter};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Value;
use std::path::Path;
#[cfg(not(windows))]
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use std::time::Instant;

static ORT_ENVIRONMENT: OnceLock<std::result::Result<Environment, String>> = OnceLock::new();

fn onnx_environment() -> Result<&'static Environment> {
    ORT_ENVIRONMENT
        .get_or_init(|| {
            ort::init()
                .with_name("hakuen-studio")
                .build()
                .map_err(|err| err.to_string())
        })
        .as_ref()
        .map_err(|err| anyhow!("Gagal membuat environment ONNX: {err}"))
}

pub struct RenderJob {
    pub model_path: String,
    pub voices_path: String,
    pub output_path: String,
    pub text: String,
    pub voice_id: String,
    pub lang: String,
    pub speed: f32,
    pub pause_ms: u32,
}

pub enum RenderEvent {
    Progress {
        fraction: f32,
        detail: String,
    },
    Done {
        output_path: String,
        duration_sec: f32,
        elapsed_sec: f32,
    },
    Error(String),
}

struct TextChunk {
    text: String,
    punctuation: char,
    pause_after_ms: u32,
}

fn punctuation_pause_ms(punctuation: char, base_ms: u32) -> u32 {
    match punctuation {
        ',' => (base_ms / 3).max(80),
        ';' => base_ms.saturating_add((base_ms / 3).max(100)),
        ':' => base_ms.saturating_add((base_ms / 5).max(60)),
        '!' => base_ms.saturating_add((base_ms / 2).max(140)),
        '?' => base_ms.saturating_add((base_ms / 2).max(160)),
        _ => base_ms,
    }
}

fn push_chunk(
    chunks: &mut Vec<TextChunk>,
    buffer: &mut String,
    punctuation: Option<char>,
    base_pause_ms: u32,
) {
    let mut text = std::mem::take(buffer).trim().to_string();
    if !text.chars().any(char::is_alphanumeric) {
        return;
    }
    let punctuation = punctuation.unwrap_or_else(|| {
        if let Some(mark) = text.chars().last().filter(|mark| ".!?;:,".contains(*mark)) {
            mark
        } else {
            text.push('.');
            '.'
        }
    });
    chunks.push(TextChunk {
        text,
        punctuation,
        pause_after_ms: punctuation_pause_ms(punctuation, base_pause_ms),
    });
}

fn split_chunks(text: &str, base_pause_ms: u32) -> Vec<TextChunk> {
    let mut chunks = Vec::new();
    let mut buffer = String::new();
    for ch in text.chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            push_chunk(&mut chunks, &mut buffer, None, base_pause_ms);
            continue;
        }
        if ".!?;:,".contains(ch) {
            if buffer.trim().is_empty() {
                if let Some(last) = chunks.last_mut() {
                    last.text.push(ch);
                    last.punctuation = ch;
                    last.pause_after_ms = punctuation_pause_ms(ch, base_pause_ms);
                }
            } else {
                buffer.push(ch);
                push_chunk(&mut chunks, &mut buffer, Some(ch), base_pause_ms);
            }
        } else {
            buffer.push(ch);
        }
    }
    push_chunk(&mut chunks, &mut buffer, None, base_pause_ms);
    chunks
}

fn text_to_phonemes(text: &str, lang: &str) -> Result<String> {
    #[cfg(windows)]
    {
        return text_to_phonemes_with_library(text, lang);
    }

    #[cfg(not(windows))]
    {
        let output = Command::new("espeak-ng")
        .args(["-v", lang, "-q", "--ipa=3", text])
        .output()
        .context("Gagal memanggil espeak-ng. Pastikan espeak-ng.exe ada di PATH atau folder aplikasi.")?;

        if !output.status.success() {
            anyhow::bail!(
                "espeak-ng error: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

#[cfg(windows)]
pub fn espeak_runtime_available() -> bool {
    find_espeak_runtime().is_some()
}

#[cfg(not(windows))]
pub fn espeak_runtime_available() -> bool {
    Command::new("espeak-ng").arg("--version").output().is_ok()
}

#[cfg(windows)]
fn find_espeak_runtime() -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("KOKORO_ESPEAK_DIR") {
        candidates.push(std::path::PathBuf::from(path));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for base in dir.ancestors() {
                candidates.push(base.join("runtime").join("espeak-ng"));
                candidates.push(base.join("espeak-ng"));
            }
        }
    }
    if let Ok(dir) = std::env::current_dir() {
        candidates.push(dir.join("runtime").join("espeak-ng"));
        candidates.push(dir.join("espeak-ng"));
    }

    candidates.into_iter().find_map(|dir| {
        let dll = dir.join("espeak-ng.dll");
        let data = dir.join("espeak-ng-data");
        (dll.is_file() && data.is_dir()).then_some((dll, data))
    })
}

#[cfg(windows)]
struct EspeakApi {
    _library: libloading::Library,
    set_voice: unsafe extern "C" fn(*const std::ffi::c_char) -> i32,
    text_to_phonemes:
        unsafe extern "C" fn(*mut *const std::ffi::c_void, i32, i32) -> *const std::ffi::c_char,
}

#[cfg(windows)]
static ESPEAK_API: OnceLock<std::result::Result<EspeakApi, String>> = OnceLock::new();
#[cfg(windows)]
static ESPEAK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(windows)]
fn espeak_api() -> Result<&'static EspeakApi> {
    use std::ffi::{c_char, c_void, CString};

    type Initialize = unsafe extern "C" fn(i32, i32, *const c_char, i32) -> i32;
    type SetVoiceByName = unsafe extern "C" fn(*const c_char) -> i32;
    type TextToPhonemes = unsafe extern "C" fn(*mut *const c_void, i32, i32) -> *const c_char;

    ESPEAK_API
        .get_or_init(|| {
            let (dll_path, data_path) = find_espeak_runtime().ok_or_else(|| {
                "eSpeak NG DLL/data tidak ditemukan. Pastikan folder runtime/espeak-ng berisi espeak-ng.dll dan espeak-ng-data.".to_string()
            })?;
            let library = unsafe { libloading::Library::new(&dll_path) }
                .map_err(|e| format!("Gagal memuat {}: {e}", dll_path.display()))?;
            let initialize: Initialize = unsafe {
                *library
                    .get(b"espeak_Initialize\0")
                    .map_err(|e| e.to_string())?
            };
            let set_voice: SetVoiceByName = unsafe {
                *library
                    .get(b"espeak_SetVoiceByName\0")
                    .map_err(|e| e.to_string())?
            };
            let text_to_phonemes: TextToPhonemes = unsafe {
                *library
                    .get(b"espeak_TextToPhonemes\0")
                    .map_err(|e| e.to_string())?
            };

            let data_parent = data_path
                .parent()
                .ok_or_else(|| "Path data eSpeak NG tidak valid.".to_string())?;
            let data_parent = CString::new(data_parent.to_string_lossy().as_bytes())
                .map_err(|e| e.to_string())?;
            let sample_rate = unsafe { initialize(2, 0, data_parent.as_ptr(), 0) };
            if sample_rate < 0 {
                return Err(format!(
                    "eSpeak NG gagal diinisialisasi dari {}.",
                    data_path.display()
                ));
            }

            Ok(EspeakApi {
                _library: library,
                set_voice,
                text_to_phonemes,
            })
        })
        .as_ref()
        .map_err(|err| anyhow!("{err}"))
}

#[cfg(windows)]
fn text_to_phonemes_with_library(text: &str, lang: &str) -> Result<String> {
    use std::ffi::{c_void, CStr, CString};

    let _guard = ESPEAK_LOCK
        .lock()
        .map_err(|_| anyhow!("Kunci eSpeak NG gagal diperoleh."))?;
    let api = espeak_api()?;

    let voice_candidates: &[&str] = if lang.eq_ignore_ascii_case("en-gb") {
        &["en-gb", "en-gb-x-rp"]
    } else {
        &[lang]
    };
    let mut selected_voice = false;
    for candidate in voice_candidates {
        let voice = CString::new(*candidate)?;
        if unsafe { (api.set_voice)(voice.as_ptr()) } == 0 {
            selected_voice = true;
            break;
        }
    }
    if !selected_voice {
        anyhow::bail!("Voice eSpeak NG tidak ditemukan: {lang}");
    }

    let input = CString::new(text)?;
    let mut input_ptr = input.as_ptr().cast::<c_void>();
    let phoneme_mode = 2 | (i32::from(b'_') << 8);
    let mut phonemes = String::new();
    while !input_ptr.is_null() {
        let previous_ptr = input_ptr;
        let output = unsafe { (api.text_to_phonemes)(&mut input_ptr, 1, phoneme_mode) };
        if !output.is_null() {
            phonemes.push_str(&String::from_utf8_lossy(
                unsafe { CStr::from_ptr(output) }.to_bytes(),
            ));
        }
        if input_ptr == previous_ptr {
            anyhow::bail!("eSpeak NG tidak memajukan input saat membuat fonem.");
        }
    }
    if phonemes.trim().is_empty() {
        anyhow::bail!("eSpeak NG menghasilkan fonem kosong untuk voice {lang}.");
    }
    Ok(phonemes.trim().to_string())
}

pub fn run_render_job(job: RenderJob, tx: Sender<RenderEvent>) {
    if let Err(e) = execute(job, &tx) {
        let _ = tx.send(RenderEvent::Error(format!("{:#}", e)));
    }
}

fn execute(job: RenderJob, tx: &Sender<RenderEvent>) -> Result<()> {
    let start_all = Instant::now();
    let chunks = split_chunks(&job.text, job.pause_ms);
    if chunks.is_empty() {
        anyhow::bail!("Naskah kosong.");
    }

    let _ = tx.send(RenderEvent::Progress {
        fraction: 0.02,
        detail: "Memuat model ONNX & voice embedding...".to_string(),
    });

    let env = onnx_environment()?;

    let mut session = Session::builder(&env)
        .map_err(|e| anyhow!("Gagal membuat SessionBuilder: {e}"))?
        .with_intra_threads(4)
        .map_err(|e| anyhow!("Gagal mengatur thread: {e}"))?
        .commit_from_file(&job.model_path)
        .map_err(|e| anyhow!("Gagal memuat model {}: {e}", job.model_path))?;

    let voice_data = load_voice_embedding(&job.voices_path, &job.voice_id)?;
    let vocab = vocab_map();
    let sample_rate = 24000u32;
    let mut all_samples: Vec<f32> = Vec::new();

    for (idx, chunk) in chunks.iter().enumerate() {
        let step_num = idx + 1;
        let _ = tx.send(RenderEvent::Progress {
            fraction: (idx as f32) / (chunks.len() as f32),
            detail: format!(
                "Memproses [{}/{}]: {}...",
                step_num,
                chunks.len(),
                chunk.text.chars().take(42).collect::<String>()
            ),
        });

        let phonemes = text_to_phonemes(&chunk.text, &job.lang)?;
        let mut tokens: Vec<i64> = Vec::with_capacity(phonemes.len() + 2);
        tokens.push(0);
        let mut mapped_phonemes = 0usize;
        for ch in phonemes.chars() {
            if let Some(&id) = vocab.get(&ch) {
                tokens.push(id);
                mapped_phonemes += 1;
            }
        }
        if let Some(&punctuation_token) = vocab.get(&chunk.punctuation) {
            if tokens.last().copied() != Some(punctuation_token) {
                tokens.push(punctuation_token);
            }
        }
        if mapped_phonemes == 0 {
            anyhow::bail!("Fonem tidak cocok dengan vocab Kokoro: {phonemes}");
        }
        tokens.push(0);

        let token_len = tokens.len().min(510);
        tokens.truncate(token_len);

        let style_dim = 256usize;
        let style_offset = (token_len.saturating_sub(1)) * style_dim;
        let style_slice = if style_offset + style_dim <= voice_data.len() {
            &voice_data[style_offset..style_offset + style_dim]
        } else {
            &voice_data[0..style_dim]
        };

        let tokens_len = tokens.len();
        let tokens_val = Value::from_array(([1usize, tokens_len], tokens))
            .map_err(|e| anyhow!("Gagal membuat tensor tokens: {e}"))?;
        let style_val = Value::from_array(([1usize, style_dim], style_slice.to_vec()))
            .map_err(|e| anyhow!("Gagal membuat tensor style: {e}"))?;
        let speed_val = Value::from_array(([1usize], vec![job.speed]))
            .map_err(|e| anyhow!("Gagal membuat tensor speed: {e}"))?;

        let outputs = session
            .run(ort::inputs![
                "tokens" => tokens_val,
                "style" => style_val,
                "speed" => speed_val,
            ])
            .map_err(|e| anyhow!("Gagal inferensi ONNX: {e}"))?;

        let (_, audio_slice) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("Gagal membaca output audio: {e}"))?;
        all_samples.extend_from_slice(audio_slice);
        if step_num < chunks.len() {
            let silence_samples =
                ((sample_rate as f32) * (chunk.pause_after_ms as f32 / 1000.0)) as usize;
            all_samples.resize(all_samples.len() + silence_samples, 0.0);
        }
    }

    let mut peak = 0.0f32;
    for sample in &all_samples {
        if !sample.is_finite() {
            anyhow::bail!("Model ONNX menghasilkan sampel audio tidak valid.");
        }
        peak = peak.max(sample.abs());
    }
    if peak < 1.0e-6 {
        anyhow::bail!("Model ONNX menghasilkan audio senyap. Coba voice atau naskah lain.");
    }

    if let Some(parent) = Path::new(&job.output_path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(&job.output_path, spec)?;
    for &s in &all_samples {
        let clamped = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        writer.write_sample(clamped)?;
    }
    writer.finalize()?;

    let duration_sec = all_samples.len() as f32 / sample_rate as f32;
    let elapsed_sec = start_all.elapsed().as_secs_f32();
    let _ = tx.send(RenderEvent::Done {
        output_path: job.output_path,
        duration_sec,
        elapsed_sec,
    });
    Ok(())
}
