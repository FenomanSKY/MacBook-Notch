//! Streaming subset of the official sherpa-onnx v2.0.3 C ABI.
use super::{model::Model, VoiceError};
use libloading::os::windows::Library;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::Path,
    ptr::NonNull,
};
use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
};

#[repr(C)]
struct ModelConfig {
    transducer: [*const c_char; 3],
    paraformer: [*const c_char; 2],
    zipformer2_ctc: *const c_char,
    tokens: *const c_char,
    threads: i32,
    provider: *const c_char,
    debug: i32,
    model_type: *const c_char,
    modeling_unit: *const c_char,
    bpe_vocab: *const c_char,
    tokens_buf: *const c_char,
    tokens_buf_size: i32,
    nemo_ctc: *const c_char,
    tone_ctc: *const c_char,
}

#[repr(C)]
struct Config {
    features: [i32; 2],
    model: ModelConfig,
    decoding: *const c_char,
    max_active_paths: i32,
    endpoint: i32,
    endpoint_rules: [f32; 3],
    hotwords_file: *const c_char,
    hotwords_score: f32,
    fst_graph: *const c_char,
    fst_max_active: i32,
    rule_fsts: *const c_char,
    rule_fars: *const c_char,
    blank_penalty: f32,
    hotwords: *const c_char,
    hotwords_size: i32,
    hr: [*const c_char; 3],
}

type Handle = *mut c_void;
type StreamOp = unsafe extern "C" fn(Handle, Handle);
type StreamCheck = unsafe extern "C" fn(Handle, Handle) -> i32;

struct Api {
    _dll: Library,
    destroy: unsafe extern "C" fn(Handle),
    stream: unsafe extern "C" fn(Handle) -> Handle,
    destroy_stream: unsafe extern "C" fn(Handle),
    accept: unsafe extern "C" fn(Handle, i32, *const f32, i32),
    finish: unsafe extern "C" fn(Handle),
    decode: StreamOp,
    ready: StreamCheck,
    endpoint: StreamCheck,
    reset: StreamOp,
    result: unsafe extern "C" fn(Handle, Handle) -> *mut *const c_char,
    destroy_result: unsafe extern "C" fn(*mut *const c_char),
}

pub struct Recognizer {
    api: Api,
    handle: NonNull<c_void>,
}

impl Recognizer {
    pub fn load(runtime: &Path, models: &Path, manifest: &Model) -> Result<Self, VoiceError> {
        manifest.verify(models)?;
        let absolute = runtime.join("sherpa-onnx-c-api.dll");
        let absolute = absolute.canonicalize().map_err(|_| VoiceError::Runtime)?;
        let dll = unsafe {
            Library::load_with_flags(
                &absolute,
                (LOAD_LIBRARY_SEARCH_DEFAULT_DIRS | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR).0,
            )
        }
        .map_err(|_| VoiceError::Runtime)?;
        macro_rules! symbol {
            ($name:literal) => {
                *unsafe { dll.get(concat!("SherpaOnnx", $name, "\0").as_bytes()) }
                    .map_err(|_| VoiceError::Runtime)?
            };
        }
        let version: unsafe extern "C" fn() -> *const c_char = symbol!("GetVersionStr");
        if unsafe { CStr::from_ptr(version()) }.to_bytes() != b"2.0.3" {
            return Err(VoiceError::Runtime);
        }
        let create: unsafe extern "C" fn(*const Config) -> Handle =
            symbol!("CreateOnlineRecognizer");
        let api = Api {
            destroy: symbol!("DestroyOnlineRecognizer"),
            stream: symbol!("CreateOnlineStream"),
            destroy_stream: symbol!("DestroyOnlineStream"),
            accept: symbol!("OnlineStreamAcceptWaveform"),
            finish: symbol!("OnlineStreamInputFinished"),
            decode: symbol!("DecodeOnlineStream"),
            ready: symbol!("IsOnlineStreamReady"),
            endpoint: symbol!("OnlineStreamIsEndpoint"),
            reset: symbol!("OnlineStreamReset"),
            result: symbol!("GetOnlineStreamResult"),
            destroy_result: symbol!("DestroyOnlineRecognizerResult"),
            _dll: dll,
        };
        let [encoder, decoder, joiner, tokens] = manifest
            .assets
            .each_ref()
            .map(|asset| CString::new(models.join(asset.name).to_string_lossy().as_bytes()));
        let (Ok(encoder), Ok(decoder), Ok(joiner), Ok(tokens)) = (encoder, decoder, joiner, tokens)
        else {
            return Err(VoiceError::Storage);
        };
        let mut config: Config = unsafe { std::mem::zeroed() };
        config.features = [16000, 80];
        config.model.transducer = [encoder.as_ptr(), decoder.as_ptr(), joiner.as_ptr()];
        config.model.tokens = tokens.as_ptr();
        config.model.provider = c"cpu".as_ptr();
        config.model.threads = 2;
        config.decoding = c"greedy_search".as_ptr();
        config.max_active_paths = 4;
        config.endpoint = 1;
        config.endpoint_rules = [1.6, 0.55, 14.0];
        let handle = NonNull::new(unsafe { create(&config) }).ok_or(VoiceError::Runtime)?;
        Ok(Self { api, handle })
    }

    pub fn stream(&self) -> Result<Stream<'_>, VoiceError> {
        let handle = unsafe { (self.api.stream)(self.handle.as_ptr()) };
        Ok(Stream {
            owner: self,
            handle: NonNull::new(handle).ok_or(VoiceError::Runtime)?,
        })
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        unsafe { (self.api.destroy)(self.handle.as_ptr()) };
    }
}

pub struct Stream<'a> {
    owner: &'a Recognizer,
    handle: NonNull<c_void>,
}

impl Stream<'_> {
    pub fn decode(&mut self, samples: &[f32], finish: bool) -> (String, bool) {
        let api = &self.owner.api;
        let owner = self.owner.handle.as_ptr();
        let stream = self.handle.as_ptr();
        unsafe {
            (api.accept)(stream, 16000, samples.as_ptr(), samples.len() as i32);
            if finish {
                (api.accept)(stream, 16000, [0.0; 11200].as_ptr(), 11200);
                (api.finish)(stream);
            }
            while (api.ready)(owner, stream) != 0 {
                (api.decode)(owner, stream);
            }
            let result = (api.result)(owner, stream);
            let text = if result.is_null() {
                String::new()
            } else {
                let text = if (*result).is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(*result).to_string_lossy().into_owned()
                };
                (api.destroy_result)(result);
                text
            };
            let endpoint = !finish && (api.endpoint)(owner, stream) != 0;
            if endpoint {
                (api.reset)(owner, stream);
            }
            (text, endpoint)
        }
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        unsafe { (self.owner.api.destroy_stream)(self.handle.as_ptr()) };
    }
}
