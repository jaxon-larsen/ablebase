//! Local embeddings for hybrid selection scoring.
//! Default: quantized all-MiniLM-L6-v2 (lazy-downloaded). See docs/scoring.md.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};
use serde::Serialize;

const BATCH: usize = 32;

/// Blessed default model id (quantized MiniLM via fastembed / Xenova).
pub const DEFAULT_MODEL_ID: &str = "all-MiniLM-L6-v2-q";

/// Allowlisted fastembed model ids users may select.
pub const ALLOWLISTED_MODELS: &[&str] =
    &[DEFAULT_MODEL_ID, "all-MiniLM-L6-v2", "all-MiniLM-L12-v2"];

/// SHA-256 of the pinned default model weights (`Xenova/all-MiniLM-L6-v2`, `onnx/model_quantized.onnx`).
pub const DEFAULT_MODEL_CHECKSUM: &str =
    "afdb6f1a0e45b715d0bb9b11772f032c399babd23bfc31fed1c170afc848bdb1";

#[derive(Debug, Clone, Serialize)]
pub struct EmbedderInfo {
    pub model_id: String,
    /// SHA-256 (hex) of the loaded ONNX weights, or `unknown` / empty when not loaded.
    pub checksum: String,
    pub cache_dir: String,
    /// Weights are present in the model cache (not necessarily loaded in this process).
    #[serde(default)]
    pub cached: bool,
    /// A SHA-256 pin applies to this model (built-in for the default, or user-set).
    #[serde(default)]
    pub pinned: bool,
    /// Model is loaded in this process and verified.
    pub ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub struct Embedder {
    model: Mutex<TextEmbedding>,
    model_id: String,
    checksum: String,
    cache_dir: PathBuf,
    pinned: bool,
}

impl Embedder {
    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    pub fn checksum(&self) -> &str {
        &self.checksum
    }

    pub fn info(&self) -> EmbedderInfo {
        EmbedderInfo {
            model_id: self.model_id.clone(),
            checksum: self.checksum.clone(),
            cache_dir: self.cache_dir.display().to_string(),
            cached: true,
            pinned: self.pinned,
            ready: true,
            error: None,
        }
    }

    pub fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        let mut model = self
            .model
            .lock()
            .map_err(|_| "embedding model lock poisoned".to_string())?;
        let mut out = Vec::with_capacity(texts.len());
        for chunk in texts.chunks(BATCH) {
            let refs: Vec<&str> = chunk.iter().map(|s| s.as_str()).collect();
            let emb = model
                .embed(refs, Some(BATCH))
                .map_err(|e| format!("embed failed: {e}"))?;
            out.extend(emb);
        }
        for v in &mut out {
            l2_normalize(v);
        }
        Ok(out)
    }
}

fn l2_normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-12 {
        for x in v {
            *x /= norm;
        }
    }
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0_f32;
    for i in 0..a.len() {
        dot += a[i] * b[i];
    }
    dot.clamp(0.0, 1.0)
}

pub fn cache_dir() -> PathBuf {
    if let Ok(p) = std::env::var("ABLEBASE_MODEL_CACHE") {
        return PathBuf::from(p);
    }
    if let Ok(p) = std::env::var("FASTEMBED_CACHE_DIR") {
        return PathBuf::from(p);
    }
    dirs_cache()
        .unwrap_or_else(|| PathBuf::from(".ablebase"))
        .join("models")
        .join("fastembed")
}

fn dirs_cache() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("ablebase"))
}

/// `ABLEBASE_LEXICAL_ONLY` accepts (trimmed, case-insensitive) `1`, `true`, `on`, `yes`.
pub fn lexical_only() -> bool {
    std::env::var("ABLEBASE_LEXICAL_ONLY")
        .map(|v| is_truthy_flag(&v))
        .unwrap_or(false)
}

fn is_truthy_flag(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "on" | "yes"
    )
}

#[derive(Debug, Clone, Default)]
pub struct EmbedLoadOptions {
    /// Allowlist id (`all-MiniLM-L6-v2-q`, …) or empty for default.
    pub model_id: Option<String>,
    /// Expected SHA-256 (hex) of the model weights.
    pub expect_checksum: Option<String>,
}

/// Build load options from library scoring settings.
///
/// Empty / whitespace-only `embedding_model` and `embedding_checksum` are treated as unset.
/// The default model falls back to the built-in pinned checksum.
pub fn load_opts_from_scoring(scoring: &crate::models::ScoringSettings) -> EmbedLoadOptions {
    fn non_empty(s: &str) -> Option<String> {
        let t = s.trim();
        (!t.is_empty()).then(|| t.to_string())
    }
    let model_id = non_empty(&scoring.embedding_model);
    let is_default = model_id.as_deref().is_none_or(|m| m == DEFAULT_MODEL_ID);
    EmbedLoadOptions {
        expect_checksum: scoring
            .embedding_checksum
            .as_deref()
            .and_then(non_empty)
            .or_else(|| is_default.then(|| DEFAULT_MODEL_CHECKSUM.to_string())),
        model_id,
    }
}

/// Minimal streaming SHA-256 (FIPS 180-4); avoids an extra crate dependency.
struct Sha256Hasher {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256Hasher {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: [u8; 64] = data[..64].try_into().expect("64-byte block");
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        let mut pad = vec![0x80u8];
        let rem = (self.buf_len + 1) % 64;
        let zeros = if rem <= 56 { 56 - rem } else { 120 - rem };
        pad.extend(std::iter::repeat_n(0u8, zeros));
        pad.extend_from_slice(&bit_len.to_be_bytes());
        // `update` would bump total_len; padding is not part of the message length.
        let saved = self.total_len;
        self.update(&pad);
        self.total_len = saved;
        debug_assert_eq!(self.buf_len, 0);
        self.state.iter().map(|w| format!("{w:08x}")).collect()
    }
}

/// Hex SHA-256 of a file's contents.
fn sha256_hex(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)
        .map_err(|e| format!("open model file {}: {e}", path.display()))?;
    let mut hasher = Sha256Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("read model file {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

/// HF cache folder (under the fastembed cache dir) and ONNX file for an allowlisted model.
///
/// Must mirror fastembed's `ModelInfo` (`model_code` / `model_file`) for the same models.
struct ModelCacheSpec {
    folder: &'static str,
    file: &'static str,
}

fn model_cache_spec(display_id: &str) -> Option<ModelCacheSpec> {
    match display_id {
        // Xenova/all-MiniLM-L6-v2, onnx/model_quantized.onnx
        DEFAULT_MODEL_ID => Some(ModelCacheSpec {
            folder: "models--Xenova--all-MiniLM-L6-v2",
            file: "onnx/model_quantized.onnx",
        }),
        // fastembed uses Qdrant/all-MiniLM-L6-v2-onnx (model.onnx) for the full-precision L6.
        "all-MiniLM-L6-v2" => Some(ModelCacheSpec {
            folder: "models--Qdrant--all-MiniLM-L6-v2-onnx",
            file: "model.onnx",
        }),
        // Xenova/all-MiniLM-L12-v2, onnx/model.onnx
        "all-MiniLM-L12-v2" => Some(ModelCacheSpec {
            folder: "models--Xenova--all-MiniLM-L12-v2",
            file: "onnx/model.onnx",
        }),
        _ => None,
    }
}

/// Locate the ONNX weights for `model_display_id` inside the HF-style cache
/// (`<cache>/<folder>/snapshots/<rev>/<file>`, usually a link into `blobs/`).
fn find_model_blob(cache: &Path, model_display_id: &str) -> Option<PathBuf> {
    let spec = model_cache_spec(model_display_id)?;
    let root = cache.join(spec.folder);
    let snapshots = root.join("snapshots");

    // Prefer the revision named by refs/main, then any snapshot containing the file.
    if let Ok(rev) = std::fs::read_to_string(root.join("refs").join("main")) {
        let p = snapshots.join(rev.trim()).join(spec.file);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut revs: Vec<PathBuf> = std::fs::read_dir(&snapshots)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    revs.sort();
    revs.into_iter()
        .map(|dir| dir.join(spec.file))
        .find(|p| p.is_file())
}

struct GlobalState {
    embedder: Option<Embedder>,
    loaded_key: String,
}

fn global_state() -> &'static RwLock<GlobalState> {
    static CELL: std::sync::OnceLock<RwLock<GlobalState>> = std::sync::OnceLock::new();
    CELL.get_or_init(|| {
        RwLock::new(GlobalState {
            embedder: None,
            loaded_key: String::new(),
        })
    })
}

fn load_key(opts: &EmbedLoadOptions) -> String {
    format!(
        "id:{}|sum:{}",
        opts.model_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_MODEL_ID),
        opts.expect_checksum
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default()
    )
}

/// Platform file names for the ONNX Runtime shared library.
#[cfg(windows)]
const ORT_LIB_NAMES: &[&str] = &["onnxruntime.dll"];
#[cfg(target_os = "linux")]
const ORT_LIB_NAMES: &[&str] = &["libonnxruntime.so", "onnxruntime.so"];
#[cfg(target_os = "macos")]
const ORT_LIB_NAMES: &[&str] = &["libonnxruntime.dylib", "onnxruntime.dylib"];
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
const ORT_LIB_NAMES: &[&str] = &[];

fn push_lib_candidates(out: &mut Vec<PathBuf>, dir: &Path) {
    for name in ORT_LIB_NAMES {
        out.push(dir.join(name));
    }
}

/// Directories (relative to the executable) where a Tauri / release bundle may place ORT.
fn exe_relative_dirs(exe_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![
        exe_dir.to_path_buf(),
        // Tauri `bundle.resources` mapped to `resources/` (Windows, AppImage, dev builds).
        exe_dir.join("resources"),
        // macOS .app: Contents/MacOS/<exe> -> Contents/Resources/...
        exe_dir.join("../Resources"),
        exe_dir.join("../Resources/resources"),
        // Linux .deb: /usr/bin/<exe> -> /usr/lib/<product>/resources
        exe_dir.join("../lib/Ablebase/resources"),
        exe_dir.join("../lib/Ablebase"),
    ];
    // Any other `<prefix>/lib/<app>/{,resources}` (productName / identifier variants).
    if let Ok(entries) = std::fs::read_dir(exe_dir.join("../lib")) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p.join("resources"));
                dirs.push(p);
            }
        }
    }
    dirs
}

fn find_ort_dylib() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    // Bundled next to / under the running executable (release packaging) wins first.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for d in exe_relative_dirs(dir) {
                push_lib_candidates(&mut candidates, &d);
            }
        }
    }

    // Path baked in by build.rs (may not exist on another machine; checked below).
    if let Some(p) = option_env!("ABLEBASE_ORT_DLL") {
        candidates.push(PathBuf::from(p));
    }

    // Per-user cache populated by build.rs.
    if let Some(base) = dirs_cache() {
        if let Ok(entries) = std::fs::read_dir(base.join("onnxruntime")) {
            let mut vers: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            vers.sort();
            vers.reverse();
            for dir in vers {
                push_lib_candidates(&mut candidates, &dir);
            }
        }
    }

    // Last resort: current working directory.
    push_lib_candidates(&mut candidates, Path::new("."));

    candidates.into_iter().find(|c| c.is_file())
}

/// Resolve ORT shared library path for the current platform.
///
/// `ORT_DYLIB_PATH` is mutated at most once per process (first successful resolution wins);
/// an explicit user-provided `ORT_DYLIB_PATH` is never overridden.
pub fn ensure_ort_dylib() {
    static ORT_RESOLVED: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

    if std::env::var_os("ORT_DYLIB_PATH").is_some() || ORT_RESOLVED.get().is_some() {
        return;
    }
    if let Some(path) = find_ort_dylib() {
        // Only the thread that wins the `set` race mutates the environment.
        if ORT_RESOLVED.set(path.clone()).is_ok() {
            set_ort_path(&path);
        }
    }
}

fn set_ort_path(path: &Path) {
    // ORT must see this before first session create; process-global by design.
    #[allow(unused_unsafe)]
    unsafe {
        std::env::set_var("ORT_DYLIB_PATH", path);
    }
}

fn map_model_id(id: &str) -> Result<EmbeddingModel, String> {
    match id.trim() {
        "" | DEFAULT_MODEL_ID | "minilm-q" | "all-minilm-l6-v2-q" => {
            Ok(EmbeddingModel::AllMiniLML6V2Q)
        }
        "all-MiniLM-L6-v2" | "all-minilm-l6-v2" | "minilm" => Ok(EmbeddingModel::AllMiniLML6V2),
        "all-MiniLM-L12-v2" | "all-minilm-l12-v2" => Ok(EmbeddingModel::AllMiniLML12V2),
        other => Err(format!(
            "unknown embedding model '{other}' (allowlist: {})",
            ALLOWLISTED_MODELS.join(", ")
        )),
    }
}

fn load_with_options(opts: &EmbedLoadOptions) -> Result<Embedder, String> {
    ensure_ort_dylib();
    let cache = cache_dir();
    std::fs::create_dir_all(&cache).map_err(|e| format!("create model cache: {e}"))?;

    let model_id = opts
        .model_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_MODEL_ID)
        .to_string();
    let emb_model = map_model_id(&model_id)?;
    let display_id = match emb_model {
        EmbeddingModel::AllMiniLML6V2Q => DEFAULT_MODEL_ID,
        EmbeddingModel::AllMiniLML6V2 => "all-MiniLM-L6-v2",
        EmbeddingModel::AllMiniLML12V2 => "all-MiniLM-L12-v2",
        _ => model_id.as_str(),
    }
    .to_string();

    let init = TextInitOptions::new(emb_model)
        .with_cache_dir(cache.clone())
        .with_show_download_progress(true)
        .with_intra_threads(2);
    let model = TextEmbedding::try_new(init).map_err(|e| e.to_string())?;

    let expect = opts
        .expect_checksum
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| (display_id == DEFAULT_MODEL_ID).then_some(DEFAULT_MODEL_CHECKSUM));

    // Always hash the file contents; never trust blob file names.
    let checksum = match find_model_blob(&cache, &display_id) {
        Some(path) => sha256_hex(&path)?,
        None => {
            if let Some(expected) = expect {
                return Err(format!(
                    "embedding model blob for '{display_id}' not found under {}; cannot verify checksum (expected {expected})",
                    cache.display()
                ));
            }
            "unknown".into()
        }
    };

    if let Some(expected) = expect {
        if !checksum.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "embedding model checksum mismatch: got {checksum}, expected {expected}"
            ));
        }
    }

    Ok(Embedder {
        model: Mutex::new(model),
        model_id: display_id,
        checksum,
        cache_dir: cache,
        pinned: expect.is_some(),
    })
}

/// Load (or reload) the global embedder. Retries after prior failures.
pub fn ensure_global(opts: &EmbedLoadOptions) -> Result<(), String> {
    if lexical_only() {
        return Err("ABLEBASE_LEXICAL_ONLY is set".into());
    }
    let key = load_key(opts);
    {
        let state = global_state()
            .read()
            .map_err(|_| "embedder state lock poisoned".to_string())?;
        if state.embedder.is_some() && state.loaded_key == key {
            return Ok(());
        }
    }
    match load_with_options(opts) {
        Ok(e) => {
            eprintln!(
                "ablebase: loaded {} embeddings from {}",
                e.model_id(),
                e.cache_dir.display()
            );
            let mut state = global_state()
                .write()
                .map_err(|_| "embedder state lock poisoned".to_string())?;
            state.loaded_key = key;
            state.embedder = Some(e);
            Ok(())
        }
        Err(err) => {
            let mut state = global_state()
                .write()
                .map_err(|_| "embedder state lock poisoned".to_string())?;
            state.loaded_key.clear();
            state.embedder = None;
            Err(err)
        }
    }
}

/// Current embedder if loaded. Does not attempt load.
pub fn peek_global() -> Option<EmbedderInfo> {
    let state = global_state().read().ok()?;
    state.embedder.as_ref().map(|e| e.info())
}

fn peek_global_for(opts: &EmbedLoadOptions) -> Option<EmbedderInfo> {
    let key = load_key(opts);
    let state = global_state().read().ok()?;
    if state.loaded_key == key {
        state.embedder.as_ref().map(|e| e.info())
    } else {
        None
    }
}

/// Load with default options if needed, then borrow the embedder via callback.
pub fn with_global<R>(
    opts: &EmbedLoadOptions,
    f: impl FnOnce(&Embedder) -> Result<R, String>,
) -> Result<R, String> {
    ensure_global(opts)?;
    let state = global_state()
        .read()
        .map_err(|_| "embedder state lock poisoned".to_string())?;
    let embedder = state
        .embedder
        .as_ref()
        .ok_or_else(|| "embedding model not loaded".to_string())?;
    f(embedder)
}

/// Preflight: ORT resolution + model load. Safe to call repeatedly.
pub fn preflight(opts: &EmbedLoadOptions) -> Result<EmbedderInfo, String> {
    ensure_ort_dylib();
    if lexical_only() {
        return Err("ABLEBASE_LEXICAL_ONLY disables embeddings (tests/CI only)".into());
    }
    ensure_global(opts)?;
    peek_global_for(opts).ok_or_else(|| "model loaded but info unavailable".into())
}

/// Canonical display id for the model these options refer to (falls back to the raw id).
fn display_model_id(opts: &EmbedLoadOptions) -> String {
    let raw = opts
        .model_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_MODEL_ID);
    match map_model_id(raw) {
        Ok(EmbeddingModel::AllMiniLML6V2Q) => DEFAULT_MODEL_ID.to_string(),
        Ok(EmbeddingModel::AllMiniLML6V2) => "all-MiniLM-L6-v2".to_string(),
        Ok(EmbeddingModel::AllMiniLML12V2) => "all-MiniLM-L12-v2".to_string(),
        _ => raw.to_string(),
    }
}

/// Report model readiness without downloading or loading anything.
///
/// Uses only the in-process loaded state (peek) and a filesystem check of the model cache.
/// Downloading / loading is the job of [`preflight`] (`embed.preflight`).
pub fn status(opts: &EmbedLoadOptions) -> EmbedderInfo {
    status_in_cache(opts, &cache_dir(), lexical_only())
}

fn status_in_cache(opts: &EmbedLoadOptions, cache: &Path, lexical: bool) -> EmbedderInfo {
    let model_id = display_model_id(opts);
    let base = |cached: bool, error: Option<String>| EmbedderInfo {
        model_id: model_id.clone(),
        checksum: opts.expect_checksum.clone().unwrap_or_default(),
        cache_dir: cache.display().to_string(),
        cached,
        pinned: opts
            .expect_checksum
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty()),
        ready: false,
        error,
    };
    if lexical {
        return base(false, Some("ABLEBASE_LEXICAL_ONLY is set".into()));
    }
    if let Some(info) = peek_global_for(opts) {
        return info;
    }
    if map_model_id(&model_id).is_err() {
        return base(
            false,
            Some(format!(
                "unknown embedding model '{model_id}' (allowlist: {})",
                ALLOWLISTED_MODELS.join(", ")
            )),
        );
    }
    let cached = find_model_blob(cache, &model_id).is_some();
    let message = if cached {
        "model cached but not loaded in this process; run embed.preflight"
    } else {
        "model not cached; run embed.preflight to download"
    };
    base(cached, Some(message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_identical_is_one() {
        let a = vec![0.0, 1.0, 0.0];
        assert!((cosine(&a, &a) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn allowlisted_models_resolve_cleanly() {
        for id in ALLOWLISTED_MODELS {
            assert!(map_model_id(id).is_ok(), "{id}");
        }
        assert!(map_model_id("not-a-model").is_err());
    }

    #[test]
    fn sha256_empty() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("empty.bin");
        std::fs::write(&f, b"").unwrap();
        assert_eq!(
            sha256_hex(&f).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn sha256_multi_block() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("abc.bin");
        std::fs::write(
            &f,
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
        )
        .unwrap();
        assert_eq!(
            sha256_hex(&f).unwrap(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn default_checksum_is_64_hex() {
        assert_eq!(DEFAULT_MODEL_CHECKSUM.len(), 64);
        assert!(DEFAULT_MODEL_CHECKSUM
            .chars()
            .all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn default_model_gets_pinned_checksum() {
        let s = crate::models::ScoringSettings::default();
        assert_eq!(
            load_opts_from_scoring(&s).expect_checksum.as_deref(),
            Some(DEFAULT_MODEL_CHECKSUM)
        );
    }

    #[test]
    fn every_allowlisted_model_has_cache_spec() {
        for id in ALLOWLISTED_MODELS {
            assert!(model_cache_spec(id).is_some(), "{id}");
        }
    }

    #[test]
    fn lexical_only_flag_accepts_case_insensitive_truthy_values() {
        for v in [
            "1", "true", "TRUE", "True", "on", "ON", "yes", "Yes", "  on  ", "\t1\n",
        ] {
            assert!(is_truthy_flag(v), "{v:?}");
        }
        for v in ["", "0", "false", "off", "no", "2", "onn"] {
            assert!(!is_truthy_flag(v), "{v:?}");
        }
    }

    #[test]
    fn status_reports_cache_and_pin_without_loading() {
        let dir = tempfile::tempdir().unwrap();
        let opts = load_opts_from_scoring(&crate::models::ScoringSettings::default());

        let cold = status_in_cache(&opts, dir.path(), false);
        assert!(!cold.ready);
        assert!(!cold.cached);
        assert!(cold.pinned);
        assert_eq!(cold.checksum, DEFAULT_MODEL_CHECKSUM);
        assert!(cold.error.as_deref().unwrap().contains("embed.preflight"));

        let spec = model_cache_spec(DEFAULT_MODEL_ID).unwrap();
        let file = dir
            .path()
            .join(spec.folder)
            .join("snapshots")
            .join("rev")
            .join(spec.file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"weights").unwrap();
        let warm = status_in_cache(&opts, dir.path(), false);
        // Cached but still not loaded: status never loads the model.
        assert!(warm.cached);
        assert!(!warm.ready);

        let lexical = status_in_cache(&opts, dir.path(), true);
        assert!(!lexical.ready);
        assert!(lexical.error.unwrap().contains("LEXICAL_ONLY"));
    }

    #[test]
    fn find_model_blob_uses_mapped_folder_and_file() {
        let dir = tempfile::tempdir().unwrap();
        let spec = model_cache_spec(DEFAULT_MODEL_ID).unwrap();
        let file = dir
            .path()
            .join(spec.folder)
            .join("snapshots")
            .join("abc")
            .join(spec.file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"hello").unwrap();
        assert_eq!(
            find_model_blob(dir.path(), DEFAULT_MODEL_ID),
            Some(file.clone())
        );
        assert_eq!(find_model_blob(dir.path(), "all-MiniLM-L12-v2"), None);
        assert_eq!(
            sha256_hex(&file).unwrap(),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
