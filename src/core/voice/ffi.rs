// sherpa-onnx's C API (v1.13.8 c-api.h), loaded at run time from the downloaded runtime: Nemotron 3.5 ASR Streaming's
// online recognizer and one stream. Not the sherpa-onnx crate: it links the DLLs at build time, into what ships.
use std::{
    ffi::{c_char, c_void, CStr, CString},
    os::windows::ffi::OsStrExt,
    path::Path,
};

use windows::{
    core::{PCSTR, PCWSTR},
    Win32::{
        Foundation::HMODULE,
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
};

use super::pure::{LOAD_FAILED, MODEL_MISSING, RATE};

const DLL: &str = "sherpa-onnx-c-api.dll";
const RUNTIME_FILES: [&str; 3] = [DLL, "onnxruntime.dll", "onnxruntime_providers_shared.dll"];
const MODEL_FILES: [&str; 4] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];

// The config structs, field for field as c-api.h has them
type P = *const c_char;
#[repr(C)]
struct FeatureConfig {
    sample_rate: i32,
    feature_dim: i32,
}
#[repr(C)]
struct TransducerConfig {
    encoder: P,
    decoder: P,
    joiner: P,
}
#[repr(C)]
struct ParaformerConfig {
    encoder: P,
    decoder: P,
}
#[repr(C)]
struct OneModel {
    model: P,
}
#[repr(C)]
struct ModelConfig {
    transducer: TransducerConfig,
    paraformer: ParaformerConfig,
    zipformer2_ctc: OneModel,
    tokens: P,
    num_threads: i32,
    provider: P,
    debug: i32,
    model_type: P,
    modeling_unit: P,
    bpe_vocab: P,
    tokens_buf: P,
    tokens_buf_size: i32,
    nemo_ctc: OneModel,
    t_one_ctc: OneModel,
}
#[repr(C)]
struct CtcFstConfig {
    graph: P,
    max_active: i32,
}
#[repr(C)]
struct HrConfig {
    dict_dir: P,
    lexicon: P,
    rule_fsts: P,
}
#[repr(C)]
struct RecognizerConfig {
    feat_config: FeatureConfig,
    model_config: ModelConfig,
    decoding_method: P,
    max_active_paths: i32,
    enable_endpoint: i32,
    rule1_min_trailing_silence: f32,
    rule2_min_trailing_silence: f32,
    rule3_min_utterance_length: f32,
    hotwords_file: P,
    hotwords_score: f32,
    ctc_fst_decoder_config: CtcFstConfig,
    rule_fsts: P,
    rule_fars: P,
    blank_penalty: f32,
    hotwords_buf: P,
    hotwords_buf_size: i32,
    hr: HrConfig,
}
// Zeroed like the C example (never a Default of our own), with a zeroed tail: a later DLL whose struct is longer than
// ours reads zeros, never stack garbage
#[repr(C)]
struct PaddedConfig {
    c: RecognizerConfig,
    _tail: [u8; 512],
}

type Rec = c_void;
type Stream = c_void;

struct Api {
    create_rec: unsafe extern "C" fn(*const RecognizerConfig) -> *const Rec,
    destroy_rec: unsafe extern "C" fn(*const Rec),
    create_stream: unsafe extern "C" fn(*const Rec) -> *const Stream,
    destroy_stream: unsafe extern "C" fn(*const Stream),
    accept: unsafe extern "C" fn(*const Stream, i32, *const f32, i32),
    ready: unsafe extern "C" fn(*const Rec, *const Stream) -> i32,
    decode: unsafe extern "C" fn(*const Rec, *const Stream),
    // The result struct's first field is its text
    result: unsafe extern "C" fn(*const Rec, *const Stream) -> *const P,
    destroy_result: unsafe extern "C" fn(*const P),
    reset: unsafe extern "C" fn(*const Rec, *const Stream),
    finished: unsafe extern "C" fn(*const Stream),
    is_endpoint: unsafe extern "C" fn(*const Rec, *const Stream) -> i32,
    set_option: unsafe extern "C" fn(*const Stream, P, P),
}

unsafe fn sym<T>(m: HMODULE, name: &CStr) -> Option<T> {
    let f = GetProcAddress(m, PCSTR(name.as_ptr().cast()))?;
    Some(std::mem::transmute_copy(&f))
}

impl Api {
    // By full path, its dependencies from the same folder (DLL_LOAD_DIR) or System32: never Windows' own, older
    // onnxruntime.dll in System32, which loads instead when anything asks for onnxruntime.dll by name first (N91)
    unsafe fn load(runtime: &Path) -> Option<Api> {
        // A full path with backslashes: LoadLibraryExW takes no forward slashes, DLL_LOAD_DIR no relative path
        let path: Vec<u16> = std::path::absolute(runtime.join(DLL)).ok()?.as_os_str().encode_wide().chain(Some(0)).collect();
        let m = LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        Some(Api {
            create_rec: sym(m, c"SherpaOnnxCreateOnlineRecognizer")?,
            destroy_rec: sym(m, c"SherpaOnnxDestroyOnlineRecognizer")?,
            create_stream: sym(m, c"SherpaOnnxCreateOnlineStream")?,
            destroy_stream: sym(m, c"SherpaOnnxDestroyOnlineStream")?,
            accept: sym(m, c"SherpaOnnxOnlineStreamAcceptWaveform")?,
            ready: sym(m, c"SherpaOnnxIsOnlineStreamReady")?,
            decode: sym(m, c"SherpaOnnxDecodeOnlineStream")?,
            result: sym(m, c"SherpaOnnxGetOnlineStreamResult")?,
            destroy_result: sym(m, c"SherpaOnnxDestroyOnlineRecognizerResult")?,
            reset: sym(m, c"SherpaOnnxOnlineStreamReset")?,
            finished: sym(m, c"SherpaOnnxOnlineStreamInputFinished")?,
            is_endpoint: sym(m, c"SherpaOnnxOnlineStreamIsEndpoint")?,
            set_option: sym(m, c"SherpaOnnxOnlineStreamSetOption")?,
        })
    }
}

// The recognizer and its one stream; used from one thread at a time
pub struct Engine {
    api: Api,
    rec: *const Rec,
    stream: *const Stream,
    lang: Option<CString>,
}

// Made on the loading thread, then used only by the helper's loop
unsafe impl Send for Engine {}

impl Engine {
    // model-missing: a runtime or model file isn't there; load-failed: the DLL or the recognizer didn't load
    pub fn load(runtime: &Path, model: &Path, lang: &str) -> Result<Engine, &'static str> {
        if RUNTIME_FILES.iter().map(|f| runtime.join(f)).chain(MODEL_FILES.iter().map(|f| model.join(f))).any(|p| !p.is_file()) {
            return Err(MODEL_MISSING);
        }
        let api = unsafe { Api::load(runtime) }.ok_or(LOAD_FAILED)?;
        let path = |f: &str| CString::new(model.join(f).to_string_lossy().into_owned()).map_err(|_| LOAD_FAILED);
        let (enc, dec, joi, tok) = (path(MODEL_FILES[0])?, path(MODEL_FILES[1])?, path(MODEL_FILES[2])?, path(MODEL_FILES[3])?);
        let mut pc: PaddedConfig = unsafe { std::mem::zeroed() };
        let c = &mut pc.c;
        c.feat_config = FeatureConfig { sample_rate: RATE as i32, feature_dim: 80 };
        c.model_config.transducer = TransducerConfig { encoder: enc.as_ptr(), decoder: dec.as_ptr(), joiner: joi.as_ptr() };
        c.model_config.tokens = tok.as_ptr();
        c.model_config.num_threads = threads();
        c.model_config.provider = c"cpu".as_ptr();
        c.decoding_method = c"greedy_search".as_ptr();
        c.enable_endpoint = 1;
        // Rule 1 (trailing silence with nothing decoded yet) fired before a slow first word showed and reset it away
        // ("Мадагаскар" → "Кар"), so it's out of reach; rule 2 ends an utterance after 1.2 s of silence
        c.rule1_min_trailing_silence = 1000.0;
        c.rule2_min_trailing_silence = 1.2;
        c.rule3_min_utterance_length = 300.0;
        let rec = unsafe { (api.create_rec)(&pc.c) };
        if rec.is_null() {
            return Err(LOAD_FAILED);
        }
        let lang = Some(lang).filter(|l| !l.is_empty()).and_then(|l| CString::new(l).ok());
        let mut e = Engine { api, rec, stream: std::ptr::null(), lang };
        if !e.restart() {
            return Err(LOAD_FAILED);
        }
        Ok(e)
    }

    // One 16 kHz block in, decoded as far as it goes
    pub fn accept(&mut self, block: &[f32]) {
        unsafe {
            (self.api.accept)(self.stream, RATE as i32, block.as_ptr(), block.len() as i32);
            self.decode();
        }
    }

    unsafe fn decode(&self) {
        while (self.api.ready)(self.rec, self.stream) != 0 {
            (self.api.decode)(self.rec, self.stream);
        }
    }

    // The utterance so far
    pub fn text(&self) -> String {
        unsafe {
            let r = (self.api.result)(self.rec, self.stream);
            if r.is_null() {
                return String::new();
            }
            let text = if (*r).is_null() { String::new() } else { CStr::from_ptr(*r).to_string_lossy().trim().to_string() };
            (self.api.destroy_result)(r);
            text
        }
    }

    pub fn endpoint(&self) -> bool {
        unsafe { (self.api.is_endpoint)(self.rec, self.stream) != 0 }
    }

    // After an endpoint: the next utterance on the same stream, which keeps its language (checked on 1.13.8: "ru-RU"
    // set before a reset still turned English speech Cyrillic after it)
    pub fn reset(&mut self) {
        unsafe { (self.api.reset)(self.rec, self.stream) }
    }

    // Stop: the last blocks, end of input, decoded to the end
    pub fn finish(&mut self, blocks: &[Vec<f32>]) {
        unsafe {
            for b in blocks {
                (self.api.accept)(self.stream, RATE as i32, b.as_ptr(), b.len() as i32);
            }
            (self.api.finished)(self.stream);
            self.decode();
        }
    }

    // A fresh stream, after a stop (a reset doesn't undo its end of input) or a cancel. False: none could be made
    pub fn restart(&mut self) -> bool {
        unsafe {
            if !self.stream.is_null() {
                (self.api.destroy_stream)(self.stream);
            }
            self.stream = (self.api.create_stream)(self.rec);
            if self.stream.is_null() {
                return false;
            }
            self.set_language();
        }
        true
    }

    unsafe fn set_language(&self) {
        if let Some(lang) = &self.lang {
            (self.api.set_option)(self.stream, c"language".as_ptr(), lang.as_ptr());
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            if !self.stream.is_null() {
                (self.api.destroy_stream)(self.stream);
            }
            (self.api.destroy_rec)(self.rec);
        }
    }
}

// Half the physical cores, at most 2 and at least 1: 4 threads on a 4-core PC fell 10 s behind
fn threads() -> i32 {
    let cores = crate::core::builtin::physical_cores().unwrap_or_else(|| std::thread::available_parallelism().map_or(2, |n| n.get()) / 2);
    (cores / 2).clamp(1, 2) as i32
}
