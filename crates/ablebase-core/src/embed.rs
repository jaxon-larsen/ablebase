//! Local embeddings for hybrid selection scoring.
//! Opt-in MiniLM ranking. Only explicit preflight may download model files.

use std::fs::{self, File, Metadata, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use fastembed::{
    EmbeddingModel, InitOptionsUserDefined, ModelInfo, TextEmbedding, TokenizerFiles,
    UserDefinedEmbeddingModel,
};
use serde::Serialize;

use crate::config::{app_state_path, HostState};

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
    /// All files for the selected model are present, but have not necessarily been verified.
    #[serde(default)]
    pub cached: bool,
    /// A SHA-256 pin applies to this model (built-in for the default, or user-set).
    #[serde(default)]
    pub pinned: bool,
    /// Model is loaded in this process and verified.
    pub ready: bool,
    pub saved_enabled: bool,
    pub enabled: bool,
    pub override_reason: Option<&'static str>,
    pub model_bytes: u64,
    pub can_delete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub struct Embedder {
    model: Mutex<TextEmbedding>,
    model_id: String,
    checksum: String,
}

impl Embedder {
    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    pub fn checksum(&self) -> &str {
        &self.checksum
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
    cache_override().unwrap_or_else(|| {
        dirs_cache()
            .unwrap_or_else(|| PathBuf::from(".ablebase"))
            .join("models")
            .join("fastembed")
    })
}

fn cache_override() -> Option<PathBuf> {
    ["HF_HOME", "ABLEBASE_MODEL_CACHE", "FASTEMBED_CACHE_DIR"]
        .into_iter()
        .find_map(std::env::var_os)
        .map(PathBuf::from)
}

fn dirs_cache() -> Option<PathBuf> {
    cache_base().map(|base| base.join("ablebase"))
}

fn cache_base() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
}

/// `ABLEBASE_LEXICAL_ONLY` accepts (trimmed, case-insensitive) `1`, `true`, `on`, `yes`.
fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|v| is_truthy_flag(&v))
        .unwrap_or(false)
}

fn is_truthy_flag(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "on" | "yes"
    )
}

#[derive(Clone, Copy)]
struct Policy {
    saved_enabled: bool,
    enabled: bool,
    override_reason: Option<&'static str>,
    generation: u64,
}

impl Policy {
    fn new(host: HostState, lexical_only: bool, semantic_override: bool) -> Self {
        Self {
            saved_enabled: host.semantic_ranking,
            enabled: !lexical_only && (semantic_override || host.semantic_ranking),
            override_reason: if lexical_only {
                Some("ABLEBASE_LEXICAL_ONLY")
            } else if semantic_override {
                Some("ABLEBASE_SEMANTIC")
            } else {
                None
            },
            generation: host.semantic_generation,
        }
    }
}

fn policy() -> Policy {
    let host = HostState::load_from(&app_state_path());
    let mut policy = Policy::new(
        host,
        env_flag("ABLEBASE_LEXICAL_ONLY"),
        env_flag("ABLEBASE_SEMANTIC"),
    );
    // Integration tests in other crates can opt in without writing real host state.
    if let Some(enabled) = crate::test_env::embedding_override() {
        policy.enabled = enabled;
        policy.override_reason = None;
    }
    policy
}

pub fn embeddings_allowed() -> bool {
    policy().enabled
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
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*chunk);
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

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256Hasher::new();
    hasher.update(bytes);
    hasher.finalize_hex()
}

const TOKENIZER_FILES: [&str; 4] = [
    "tokenizer.json",
    "config.json",
    "special_tokens_map.json",
    "tokenizer_config.json",
];

fn cache_folder(info: &ModelInfo<EmbeddingModel>) -> String {
    format!("models--{}", info.model_code.replace('/', "--"))
}

fn model_files(info: &ModelInfo<EmbeddingModel>) -> impl Iterator<Item = &str> {
    std::iter::once(info.model_file.as_str())
        .chain(TOKENIZER_FILES)
        .chain(info.additional_files.iter().map(String::as_str))
}

/// Find a single complete Hub snapshot, including the tokenizer and any ONNX sidecar files.
fn cached_snapshot(cache: &Path, info: &ModelInfo<EmbeddingModel>) -> Option<PathBuf> {
    let root = cache.join(cache_folder(info));
    let snapshots = root.join("snapshots");
    let complete = |dir: &Path| model_files(info).all(|file| dir.join(file).is_file());
    if let Ok(revision) = fs::read_to_string(root.join("refs/main")) {
        let mut parts = Path::new(revision.trim()).components();
        if let (Some(std::path::Component::Normal(name)), None) = (parts.next(), parts.next()) {
            let dir = snapshots.join(name);
            if complete(&dir) {
                return Some(dir);
            }
        }
    }
    let mut dirs: Vec<_> = fs::read_dir(snapshots)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    dirs.sort_unstable();
    dirs.into_iter().rev().find(|dir| complete(dir))
}

/// Writers lock the cache during preparation and deletion. Scoring only reads it.
fn lock_cache(cache: &Path) -> Result<File, String> {
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join(".ablebase.lock"))
        .map_err(|e| format!("open model cache lock: {e}"))?;
    fs2::FileExt::try_lock_exclusive(&lock).map_err(|e| {
        if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() {
            "Model download or preparation in progress. Try again when it finishes.".into()
        } else {
            format!("lock model cache: {e}")
        }
    })?;
    Ok(lock)
}

fn is_redirect(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

fn is_managed_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_redirect(&m))
}

fn managed_model_dirs(cache: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    ALLOWLISTED_MODELS
        .iter()
        .filter_map(|id| {
            let model = map_model_id(id).ok()?;
            let info = TextEmbedding::get_model_info(&model).ok()?;
            Some(cache.join(cache_folder(info)))
        })
        .filter(|dir| is_managed_directory(dir))
}

fn directory_bytes(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| fs::symlink_metadata(entry.path()).ok().map(|m| (entry, m)))
        .filter(|(_, metadata)| !is_redirect(metadata))
        .map(|(entry, metadata)| {
            if metadata.is_dir() {
                directory_bytes(&entry.path())
            } else {
                metadata.len()
            }
        })
        .sum()
}

#[derive(Default)]
struct GlobalState {
    embedder: Option<Arc<Embedder>>,
    loaded_key: String,
    generation: u64,
}

fn global_state() -> &'static RwLock<GlobalState> {
    static CELL: std::sync::OnceLock<RwLock<GlobalState>> = std::sync::OnceLock::new();
    CELL.get_or_init(|| RwLock::new(GlobalState::default()))
}

fn expected_checksum<'a>(opts: &'a EmbedLoadOptions, display_id: &str) -> Option<&'a str> {
    opts.expect_checksum
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| (display_id == DEFAULT_MODEL_ID).then_some(DEFAULT_MODEL_CHECKSUM))
}

fn load_key(opts: &EmbedLoadOptions, cache: &Path) -> String {
    let id = display_model_id(opts);
    let checksum = expected_checksum(opts, &id)
        .unwrap_or_default()
        .to_ascii_lowercase();
    format!("id:{id}|sum:{checksum}|cache:{}", cache.display())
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
    if let Some(base) = cache_base() {
        let roots: &[&str] = if cfg!(windows) {
            &["ablebase-build-cache", "ablebase"]
        } else {
            &["ablebase"]
        };
        for root in roots {
            if let Ok(entries) = fs::read_dir(base.join(root).join("onnxruntime")) {
                let mut versions: Vec<_> = entries.flatten().map(|e| e.path()).collect();
                versions.sort_unstable();
                for dir in versions.iter().rev() {
                    push_lib_candidates(&mut candidates, dir);
                }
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

fn download_files(cache: &Path, info: &ModelInfo<EmbeddingModel>) -> Result<(), String> {
    let mut builder =
        hf_hub::api::sync::ApiBuilder::from_cache(hf_hub::Cache::new(cache.to_owned()))
            .with_progress(false);
    if let Ok(endpoint) = std::env::var("HF_ENDPOINT") {
        builder = builder.with_endpoint(endpoint);
    }
    if let Ok(token) = std::env::var("HF_TOKEN") {
        let token = token.trim();
        if !token.is_empty() {
            builder = builder.with_token(Some(token.to_owned()));
        }
    }
    let repo = builder
        .build()
        .map_err(|e| e.to_string())?
        .model(info.model_code.clone());
    for file in model_files(info) {
        repo.get(file)
            .map_err(|e| format!("download {file}: {e}"))?;
    }
    Ok(())
}

fn load_snapshot(
    snapshot: &Path,
    opts: &EmbedLoadOptions,
    model_info: &ModelInfo<EmbeddingModel>,
) -> Result<Embedder, String> {
    let read = |name: &str| {
        fs::read(snapshot.join(name)).map_err(|e| format!("read model file {name}: {e}"))
    };
    let weights = read(&model_info.model_file)?;
    let checksum = sha256_hex(&weights);
    let model_id = display_model_id(opts);
    if let Some(expected) = expected_checksum(opts, &model_id) {
        if !checksum.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "embedding model checksum mismatch: got {checksum}, expected {expected}"
            ));
        }
    }
    let [tokenizer, config, special_tokens, tokenizer_config] = TOKENIZER_FILES;
    let tokenizer_files = TokenizerFiles {
        tokenizer_file: read(tokenizer)?,
        config_file: read(config)?,
        special_tokens_map_file: read(special_tokens)?,
        tokenizer_config_file: read(tokenizer_config)?,
    };
    let mut model = UserDefinedEmbeddingModel::new(weights, tokenizer_files)
        .with_quantization(TextEmbedding::get_quantization_mode(&model_info.model));
    model.pooling = TextEmbedding::get_default_pooling_method(&model_info.model);
    model.output_key = model_info.output_key.clone();
    for file in &model_info.additional_files {
        model = model.with_external_initializer(file.clone(), read(file)?);
    }
    ensure_ort_dylib();
    let model = TextEmbedding::try_new_from_user_defined(
        model,
        InitOptionsUserDefined::new().with_intra_threads(2),
    )
    .map_err(|e| e.to_string())?;
    Ok(Embedder {
        model: Mutex::new(model),
        model_id,
        checksum,
    })
}

fn loaded_model(key: &str, generation: u64) -> Option<Arc<Embedder>> {
    let state = global_state().read().ok()?;
    if state.loaded_key == key && state.generation == generation {
        state.embedder.clone()
    } else {
        None
    }
}

fn check_policy(admitted: Policy, current: Policy) -> Result<(), String> {
    if admitted.generation != current.generation {
        Err("Semantic ranking was disabled during model preparation.".into())
    } else if !admitted.enabled || !current.enabled {
        Err(match current.override_reason {
            Some(flag) => format!("{flag} disables semantic ranking."),
            None => "Semantic ranking is disabled. Enable it before preparing a model.".into(),
        })
    } else {
        Ok(())
    }
}

fn prepare_snapshot(
    cache: &Path,
    opts: &EmbedLoadOptions,
    info: &ModelInfo<EmbeddingModel>,
    admitted: Policy,
    cached_error: Option<String>,
) -> Result<Embedder, String> {
    if let Some(reason) = &cached_error {
        if cache_override().is_some() {
            return Err(format!(
                "{reason}. Replace the model files in the custom cache, or use Ablebase's default cache to repair them."
            ));
        }
        let repo = cache.join(cache_folder(info));
        if !is_managed_directory(cache) || !is_managed_directory(&repo) {
            return Err(format!(
                "{reason}. The model cache points outside an Ablebase-managed directory."
            ));
        }
    }

    fs::create_dir_all(cache).map_err(|e| format!("create model cache: {e}"))?;
    let _lock = lock_cache(cache)?;
    check_policy(admitted, policy())?;
    // Another process may have finished preparing the model before we acquired the lock.
    let cached_error = if let Some(snapshot) = cached_snapshot(cache, info) {
        match load_snapshot(&snapshot, opts, info) {
            Ok(model) => return Ok(model),
            Err(reason) => Some(reason),
        }
    } else {
        cached_error
    };

    if let Some(reason) = cached_error {
        return repair_snapshot(cache, opts, info, admitted).map_err(|error| {
            format!("Cached model could not load: {reason}. Repair failed: {error}")
        });
    }
    let download = download_files(cache, info);
    check_policy(admitted, policy())?;
    download?;
    let snapshot = cached_snapshot(cache, info)
        .ok_or_else(|| "The download did not produce a complete model snapshot.".to_owned())?;
    load_snapshot(&snapshot, opts, info)
}

fn repair_snapshot(
    cache: &Path,
    opts: &EmbedLoadOptions,
    info: &ModelInfo<EmbeddingModel>,
    admitted: Policy,
) -> Result<Embedder, String> {
    let folder = cache_folder(info);
    let repo = cache.join(&folder);
    if cache_override().is_some() || !is_managed_directory(cache) || !is_managed_directory(&repo) {
        return Err("Repair requires the Ablebase-managed cache.".into());
    }

    // Validate a fresh download before replacing the existing Hub repository.
    let staging = tempfile::tempdir_in(cache).map_err(|e| format!("stage model repair: {e}"))?;
    let download = download_files(staging.path(), info);
    check_policy(admitted, policy())?;
    download?;
    let snapshot = cached_snapshot(staging.path(), info)
        .ok_or_else(|| "The download did not produce a complete model snapshot.".to_owned())?;
    let model = load_snapshot(&snapshot, opts, info)?;
    check_policy(admitted, policy())?;

    let previous = staging.path().join("previous");
    fs::rename(&repo, &previous).map_err(|e| format!("move the old model aside: {e}"))?;
    if let Err(error) = fs::rename(staging.path().join(folder), &repo) {
        if let Err(restore) = fs::rename(&previous, &repo) {
            let kept = staging.keep();
            return Err(format!("replace the cached model: {error}. Restoring it failed: {restore}. The old files are in {}.", kept.display()));
        }
        return Err(format!("replace the cached model: {error}"));
    }
    Ok(model)
}

fn ensure_global(
    opts: &EmbedLoadOptions,
    admitted: Policy,
    allow_download: bool,
) -> Result<Arc<Embedder>, String> {
    check_policy(admitted, policy())?;
    let cache = cache_dir();
    let key = load_key(opts, &cache);
    if let Some(model) = loaded_model(&key, admitted.generation) {
        return Ok(model);
    }

    let model = map_model_id(opts.model_id.as_deref().unwrap_or_default())?;
    let info = TextEmbedding::get_model_info(&model).map_err(|e| e.to_string())?;
    let missing = || {
        format!(
            "Model {} is not completely cached. Download it in Settings or run embed.preflight.",
            display_model_id(opts)
        )
    };
    let cached = cached_snapshot(&cache, info);
    let model = Arc::new(match cached {
        Some(snapshot) => match load_snapshot(&snapshot, opts, info) {
            Err(error) if allow_download => {
                prepare_snapshot(&cache, opts, info, admitted, Some(error))?
            }
            result => result?,
        },
        None if allow_download => prepare_snapshot(&cache, opts, info, admitted, None)?,
        None => return Err(missing()),
    });
    let mut state = global_state()
        .write()
        .map_err(|_| "embedder state lock poisoned".to_string())?;
    check_policy(admitted, policy())?;
    state.loaded_key = key;
    state.generation = admitted.generation;
    state.embedder = Some(model.clone());
    Ok(model)
}

/// Borrow the cached model for scoring. This path cannot fetch files from the Hub.
pub fn with_global<R>(
    opts: &EmbedLoadOptions,
    f: impl FnOnce(&Embedder) -> Result<R, String>,
) -> Result<R, String> {
    let model = ensure_global(opts, policy(), false)?;
    f(&model)
}

/// Capture the preference before handing explicit preparation to a background worker.
pub struct Preflight {
    opts: EmbedLoadOptions,
    admitted: Policy,
}

impl Preflight {
    pub fn new(opts: EmbedLoadOptions) -> Self {
        Self {
            opts,
            admitted: policy(),
        }
    }

    pub fn run(self) -> crate::Result<serde_json::Value> {
        ensure_global(&self.opts, self.admitted, true)
            .map_err(|e| crate::Error::InvalidParams(format!("embedding preflight failed: {e}")))?;
        serde_json::to_value(status(&self.opts)).map_err(|e| crate::Error::Internal(e.to_string()))
    }
}

pub(crate) fn set_enabled(enabled: bool) -> crate::Result<()> {
    let mut state = global_state()
        .write()
        .map_err(|_| crate::Error::Internal("embedder state lock poisoned".into()))?;
    HostState::save_semantic_ranking(enabled)?;
    if !enabled {
        *state = GlobalState::default();
    }
    Ok(())
}

pub(crate) fn delete_cached_models() -> Result<(), String> {
    if embeddings_allowed() {
        return Err("Disable semantic ranking before deleting downloaded models.".into());
    }
    if cache_override().is_some() {
        return Err("Ablebase cannot delete files from a custom model cache.".into());
    }
    let cache = cache_dir();
    if !is_managed_directory(&cache) {
        return Ok(());
    }
    let _lock = lock_cache(&cache)?;
    if embeddings_allowed() {
        return Err("Disable semantic ranking before deleting downloaded models.".into());
    }
    for dir in managed_model_dirs(&cache) {
        fs::remove_dir_all(&dir)
            .map_err(|e| format!("delete model cache {}: {e}", dir.display()))?;
    }
    Ok(())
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
pub fn status(opts: &EmbedLoadOptions) -> EmbedderInfo {
    status_in_cache(opts, &cache_dir(), policy(), cache_override().is_none())
}

fn status_in_cache(
    opts: &EmbedLoadOptions,
    cache: &Path,
    policy: Policy,
    managed: bool,
) -> EmbedderInfo {
    let model_id = display_model_id(opts);
    let cache_status = map_model_id(&model_id).and_then(|model| {
        let info = TextEmbedding::get_model_info(&model).map_err(|e| e.to_string())?;
        Ok(cached_snapshot(cache, info).is_some())
    });
    let cached = matches!(cache_status, Ok(true));
    let loaded = (policy.enabled && cached)
        .then(|| loaded_model(&load_key(opts, cache), policy.generation))
        .flatten();
    let expected = expected_checksum(opts, &model_id);
    let model_bytes = if managed && is_managed_directory(cache) {
        managed_model_dirs(cache)
            .map(|dir| directory_bytes(&dir))
            .sum()
    } else {
        0
    };
    EmbedderInfo {
        checksum: loaded.as_ref().map_or_else(
            || expected.unwrap_or_default().to_owned(),
            |model| model.checksum.clone(),
        ),
        pinned: expected.is_some(),
        ready: loaded.is_some(),
        model_id,
        cache_dir: cache.display().to_string(),
        cached,
        saved_enabled: policy.saved_enabled,
        enabled: policy.enabled,
        override_reason: policy.override_reason,
        model_bytes,
        can_delete: managed && !policy.enabled,
        error: cache_status.err(),
    }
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
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn sha256_multi_block() {
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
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
    fn status_reports_complete_cache_even_when_off() {
        let dir = tempfile::tempdir().unwrap();
        let opts = load_opts_from_scoring(&crate::models::ScoringSettings::default());
        let off = Policy::new(HostState::default(), false, false);
        let cold = status_in_cache(&opts, dir.path(), off, true);
        assert!(!cold.ready);
        assert!(!cold.enabled);
        assert!(!cold.cached);
        assert!(cold.pinned);
        assert_eq!(cold.checksum, DEFAULT_MODEL_CHECKSUM);

        let info = TextEmbedding::get_model_info(&EmbeddingModel::AllMiniLML6V2Q).unwrap();
        let snapshot = dir.path().join(cache_folder(info)).join("snapshots/rev");
        let weights = snapshot.join(&info.model_file);
        fs::create_dir_all(weights.parent().unwrap()).unwrap();
        fs::write(weights, b"weights").unwrap();
        assert!(!status_in_cache(&opts, dir.path(), off, true).cached);
        for file in TOKENIZER_FILES {
            fs::write(snapshot.join(file), b"{}").unwrap();
        }
        let warm = status_in_cache(&opts, dir.path(), off, true);
        assert!(warm.cached);
        assert!(!warm.ready);
        assert!(warm.model_bytes > 0);
        assert!(warm.can_delete);
        assert!(!status_in_cache(&opts, dir.path(), off, false).can_delete);
    }

    #[test]
    fn disabling_invalidates_preparation_even_after_enabling_again() {
        let mut host = HostState::default();
        assert!(!Policy::new(host.clone(), false, false).enabled);
        assert!(Policy::new(host.clone(), false, true).enabled);
        assert!(!Policy::new(host.clone(), true, true).enabled);
        host.semantic_ranking = true;
        let started = Policy::new(host.clone(), false, false);
        assert!(check_policy(started, started).is_ok());
        let off = Policy::new(HostState::default(), false, false);
        assert!(check_policy(off, started).is_err());
        host.semantic_generation += 1;
        assert!(check_policy(started, Policy::new(host, false, false)).is_err());
    }

    #[test]
    fn cache_lock_reports_busy_without_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let loading = lock_cache(dir.path()).unwrap();
        assert!(lock_cache(dir.path()).unwrap_err().contains("in progress"));
        drop(loading);
        assert!(lock_cache(dir.path()).is_ok());
    }
}
