//! Local cross-encoder reranking for hybrid selection scoring.
//! Opt-in host-tiered ML ranking. Only explicit preflight may download model files.

use std::fs::{self, File, Metadata, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use fastembed::{
    RerankInitOptionsUserDefined, TextRerank, TokenizerFiles, UserDefinedRerankingModel,
};
use serde::Serialize;

use crate::config::{app_state_path, HostState, MlTier};

const BATCH: usize = 32;

/// Pinned Lightweight model id (`jinaai/jina-reranker-v1-turbo-en`, uint8 ONNX).
pub const LIGHTWEIGHT_MODEL_ID: &str = "jina-reranker-v1-turbo-en-q";
pub const LIGHTWEIGHT_REPO: &str = "jinaai/jina-reranker-v1-turbo-en";
pub const LIGHTWEIGHT_ONNX_FILE: &str = "onnx/model_uint8.onnx";
pub const LIGHTWEIGHT_CHECKSUM: &str =
    "4f6edff0634c97c4ede6724da19d1c536e95fc5844a8b4597e027c3531cdbf71";
const LIGHTWEIGHT_MAX_LENGTH: usize = 8192;
const LIGHTWEIGHT_ESTIMATED_MB: u32 = 40;

const MANAGED_MODEL_FOLDERS: &[&str] = &[
    "models--jinaai--jina-reranker-v1-turbo-en",
    "models--Xenova--all-MiniLM-L6-v2",
    "models--Xenova--all-MiniLM-L12-v2",
    "models--Qdrant--all-MiniLM-L6-v2-onnx",
];

#[derive(Debug, Clone, Serialize)]
pub struct TierDescriptor {
    pub tier: MlTier,
    pub label: &'static str,
    pub model_id: &'static str,
    pub estimated_mb: u32,
    pub available: bool,
    pub description: &'static str,
}

pub fn available_tiers() -> Vec<TierDescriptor> {
    vec![
        TierDescriptor {
            tier: MlTier::Off,
            label: "Off (Lexical + BM25 only)",
            model_id: "local-heuristic",
            estimated_mb: 0,
            available: true,
            description: "Zero-download passage-weighted skill matching and BM25 overlap.",
        },
        TierDescriptor {
            tier: MlTier::Lightweight,
            label: "Lightweight (~40 MB)",
            model_id: LIGHTWEIGHT_MODEL_ID,
            estimated_mb: LIGHTWEIGHT_ESTIMATED_MB,
            available: true,
            description: "Quantized English cross-encoder reranker over bullets and entries.",
        },
        TierDescriptor {
            tier: MlTier::Medium,
            label: "Medium (Phase B)",
            model_id: "bge-small-en-v1.5-q + jina-reranker-v1-turbo-en-q",
            estimated_mb: 105,
            available: false,
            description: "Deferred pending Phase B dogfood quality evaluation (MaxSim + MMR recall into Lightweight reranker).",
        },
        TierDescriptor {
            tier: MlTier::Heavy,
            label: "Heavy (Phase B)",
            model_id: "nomic-embed-text-v1.5-q + bge-reranker-base-q",
            estimated_mb: 414,
            available: false,
            description: "Deferred pending Phase B dogfood quality evaluation (long-context bi-encoder + bge-reranker-base).",
        },
    ]
}

#[derive(Debug, Clone, Serialize)]
pub struct EmbedderInfo {
    pub tier: MlTier,
    pub saved_tier: MlTier,
    pub available_tiers: Vec<TierDescriptor>,
    pub model_id: String,
    /// SHA-256 (hex) of the loaded ONNX weights, or pinned checksum when not loaded.
    pub checksum: String,
    pub cache_dir: String,
    /// All files for the active tier's model are present, but have not necessarily been verified.
    #[serde(default)]
    pub cached: bool,
    /// A built-in SHA-256 pin applies to this model.
    #[serde(default)]
    pub pinned: bool,
    /// Model is loaded in this process and verified.
    pub ready: bool,
    pub saved_enabled: bool,
    pub enabled: bool,
    pub override_reason: Option<&'static str>,
    pub model_bytes: u64,
    pub can_delete: bool,
}

pub struct Reranker {
    model: Mutex<TextRerank>,
    model_id: String,
    checksum: String,
}

impl Reranker {
    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    pub fn checksum(&self) -> &str {
        &self.checksum
    }

    /// Return raw cross-encoder logits aligned 1:1 with `documents`.
    pub fn rerank(&self, query: &str, documents: &[String]) -> Result<Vec<f32>, String> {
        if documents.is_empty() {
            return Ok(vec![]);
        }
        let mut model = self
            .model
            .lock()
            .map_err(|_| "reranker model lock poisoned".to_string())?;
        let doc_refs: Vec<&str> = documents.iter().map(String::as_str).collect();
        let results = model
            .rerank(query, doc_refs, false, Some(BATCH))
            .map_err(|e| format!("rerank failed: {e}"))?;
        if results.len() != documents.len() {
            return Err(format!(
                "rerank count mismatch: got {} results for {} documents",
                results.len(),
                documents.len()
            ));
        }
        let mut slots = vec![None; documents.len()];
        for r in results {
            let slot = slots.get_mut(r.index).ok_or_else(|| {
                format!(
                    "rerank returned out-of-bounds index {} for {} documents",
                    r.index,
                    documents.len()
                )
            })?;
            if slot.is_some() {
                return Err(format!("rerank returned duplicate index {}", r.index));
            }
            *slot = Some(r.score);
        }
        slots
            .into_iter()
            .enumerate()
            .map(|(idx, s)| s.ok_or_else(|| format!("rerank omitted result for index {idx}")))
            .collect()
    }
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
        .find_map(|key| {
            std::env::var_os(key).and_then(|v| {
                let s = v.to_string_lossy();
                (!s.trim().is_empty()).then_some(PathBuf::from(v))
            })
        })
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
    saved_tier: MlTier,
    tier: MlTier,
    override_reason: Option<&'static str>,
    generation: u64,
}

impl Policy {
    fn new(host: HostState, lexical_only: bool, semantic_override: bool) -> Self {
        let saved_tier = host.ml_tier;
        let tier = if lexical_only {
            MlTier::Off
        } else if saved_tier != MlTier::Off {
            saved_tier
        } else if semantic_override {
            MlTier::Lightweight
        } else {
            MlTier::Off
        };
        let override_reason = if lexical_only {
            Some("ABLEBASE_LEXICAL_ONLY")
        } else if semantic_override && saved_tier == MlTier::Off {
            Some("ABLEBASE_SEMANTIC")
        } else {
            None
        };
        Self {
            saved_tier,
            tier,
            override_reason,
            generation: host.generation,
        }
    }

    fn saved_enabled(self) -> bool {
        self.saved_tier != MlTier::Off
    }

    fn enabled(self) -> bool {
        self.tier != MlTier::Off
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
        policy.tier = if enabled {
            MlTier::Lightweight
        } else {
            MlTier::Off
        };
        policy.override_reason = None;
    }
    policy
}

pub fn active_tier() -> MlTier {
    policy().tier
}

pub fn embeddings_allowed() -> bool {
    policy().enabled()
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

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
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

struct RerankSpec {
    model_id: &'static str,
    repo: &'static str,
    onnx_file: &'static str,
    checksum: &'static str,
    max_length: usize,
}

const LIGHTWEIGHT_SPEC: RerankSpec = RerankSpec {
    model_id: LIGHTWEIGHT_MODEL_ID,
    repo: LIGHTWEIGHT_REPO,
    onnx_file: LIGHTWEIGHT_ONNX_FILE,
    checksum: LIGHTWEIGHT_CHECKSUM,
    max_length: LIGHTWEIGHT_MAX_LENGTH,
};

fn spec_for_tier(tier: MlTier) -> Result<&'static RerankSpec, String> {
    match tier {
        MlTier::Off => Err("ML ranking tier is Off.".into()),
        MlTier::Lightweight => Ok(&LIGHTWEIGHT_SPEC),
        MlTier::Medium | MlTier::Heavy => Err(format!(
            "ML tier '{}' is not yet available (pending Phase B quality evaluation).",
            tier.as_str()
        )),
    }
}

fn cache_folder(spec: &RerankSpec) -> String {
    format!("models--{}", spec.repo.replace('/', "--"))
}

fn model_files(spec: &RerankSpec) -> impl Iterator<Item = &str> {
    std::iter::once(spec.onnx_file).chain(TOKENIZER_FILES)
}

/// Find a single complete Hub snapshot, including the tokenizer and ONNX weights.
fn cached_snapshot(cache: &Path, spec: &RerankSpec) -> Option<PathBuf> {
    let root = cache.join(cache_folder(spec));
    let snapshots = root.join("snapshots");
    let complete = |dir: &Path| model_files(spec).all(|file| dir.join(file).is_file());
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
    MANAGED_MODEL_FOLDERS
        .iter()
        .map(|folder| cache.join(folder))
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
    reranker: Option<Arc<Reranker>>,
    loaded_key: String,
    generation: u64,
}

fn global_state() -> &'static RwLock<GlobalState> {
    static CELL: std::sync::OnceLock<RwLock<GlobalState>> = std::sync::OnceLock::new();
    CELL.get_or_init(|| RwLock::new(GlobalState::default()))
}

fn load_key(spec: &RerankSpec, cache: &Path) -> String {
    format!(
        "id:{}|sum:{}|cache:{}",
        spec.model_id,
        spec.checksum,
        cache.display()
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
    static ORT_RESOLVED: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

    if std::env::var_os("ORT_DYLIB_PATH").is_some() {
        return;
    }
    ORT_RESOLVED.get_or_init(|| {
        let path = find_ort_dylib()?;
        set_ort_path(&path);
        Some(path)
    });
}

fn set_ort_path(path: &Path) {
    // ORT must see this before first session create; process-global by design.
    #[allow(unused_unsafe)]
    unsafe {
        std::env::set_var("ORT_DYLIB_PATH", path);
    }
}

fn download_files(cache: &Path, spec: &RerankSpec) -> Result<(), String> {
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
        .model(spec.repo.to_string());
    for file in model_files(spec) {
        repo.get(file)
            .map_err(|e| format!("download {file}: {e}"))?;
    }
    Ok(())
}

fn load_snapshot(snapshot: &Path, spec: &RerankSpec) -> Result<Reranker, String> {
    let read = |name: &str| {
        fs::read(snapshot.join(name)).map_err(|e| format!("read model file {name}: {e}"))
    };
    let weights_path = snapshot.join(spec.onnx_file);
    let weights =
        fs::read(&weights_path).map_err(|e| format!("read model file {}: {e}", spec.onnx_file))?;
    let checksum = sha256_hex(&weights);
    if !checksum.eq_ignore_ascii_case(spec.checksum) {
        return Err(format!(
            "ML model checksum mismatch: got {checksum}, expected {}",
            spec.checksum
        ));
    }
    let [tokenizer, config, special_tokens, tokenizer_config] = TOKENIZER_FILES;
    let tokenizer_files = TokenizerFiles {
        tokenizer_file: read(tokenizer)?,
        config_file: read(config)?,
        special_tokens_map_file: read(special_tokens)?,
        tokenizer_config_file: read(tokenizer_config)?,
    };
    let model = UserDefinedRerankingModel::new(weights, tokenizer_files);
    ensure_ort_dylib();
    let model = TextRerank::try_new_from_user_defined(
        model,
        RerankInitOptionsUserDefined::new()
            .with_max_length(spec.max_length)
            .with_intra_threads(2),
    )
    .map_err(|e| e.to_string())?;
    Ok(Reranker {
        model: Mutex::new(model),
        model_id: spec.model_id.to_string(),
        checksum,
    })
}

fn loaded_model(key: &str, generation: u64) -> Option<Arc<Reranker>> {
    let state = global_state().read().ok()?;
    if state.loaded_key == key && state.generation == generation {
        state.reranker.clone()
    } else {
        None
    }
}

fn check_policy(admitted: Policy, current: Policy, allow_explicit: bool) -> Result<(), String> {
    if current.override_reason == Some("ABLEBASE_LEXICAL_ONLY") {
        Err("ABLEBASE_LEXICAL_ONLY disables ML ranking.".into())
    } else if admitted.generation != current.generation {
        Err("ML ranking was disabled or changed during model preparation.".into())
    } else if !admitted.enabled() || (!allow_explicit && !current.enabled()) {
        Err("ML ranking is disabled. Choose Lightweight before preparing a model.".into())
    } else {
        Ok(())
    }
}

fn prepare_snapshot(
    cache: &Path,
    spec: &RerankSpec,
    admitted: Policy,
    allow_explicit: bool,
    cached_error: Option<String>,
) -> Result<Reranker, String> {
    if let Some(reason) = &cached_error {
        if cache_override().is_some() {
            return Err(format!(
                "{reason}. Replace the model files in the custom cache, or use Ablebase's default cache to repair them."
            ));
        }
        let repo = cache.join(cache_folder(spec));
        if !is_managed_directory(cache) || !is_managed_directory(&repo) {
            return Err(format!(
                "{reason}. The model cache points outside an Ablebase-managed directory."
            ));
        }
    }

    fs::create_dir_all(cache).map_err(|e| format!("create model cache: {e}"))?;
    let _lock = lock_cache(cache)?;
    check_policy(admitted, policy(), allow_explicit)?;
    // Another process may have finished preparing the model before we acquired the lock.
    let cached_error = if let Some(snapshot) = cached_snapshot(cache, spec) {
        match load_snapshot(&snapshot, spec) {
            Ok(model) => return Ok(model),
            Err(reason) => Some(reason),
        }
    } else {
        cached_error
    };

    if let Some(reason) = cached_error {
        return repair_snapshot(cache, spec, admitted, allow_explicit).map_err(|error| {
            format!("Cached model could not load: {reason}. Repair failed: {error}")
        });
    }
    let download = download_files(cache, spec);
    check_policy(admitted, policy(), allow_explicit)?;
    download?;
    let snapshot = cached_snapshot(cache, spec)
        .ok_or_else(|| "The download did not produce a complete model snapshot.".to_owned())?;
    load_snapshot(&snapshot, spec)
}

fn repair_snapshot(
    cache: &Path,
    spec: &RerankSpec,
    admitted: Policy,
    allow_explicit: bool,
) -> Result<Reranker, String> {
    let folder = cache_folder(spec);
    let repo = cache.join(&folder);
    if cache_override().is_some() || !is_managed_directory(cache) || !is_managed_directory(&repo) {
        return Err("Repair requires the Ablebase-managed cache.".into());
    }

    // Validate a fresh download before replacing the existing Hub repository.
    let staging = tempfile::tempdir_in(cache).map_err(|e| format!("stage model repair: {e}"))?;
    let download = download_files(staging.path(), spec);
    check_policy(admitted, policy(), allow_explicit)?;
    download?;
    let snapshot = cached_snapshot(staging.path(), spec)
        .ok_or_else(|| "The download did not produce a complete model snapshot.".to_owned())?;
    let model = load_snapshot(&snapshot, spec)?;
    check_policy(admitted, policy(), allow_explicit)?;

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
    tier: MlTier,
    admitted: Policy,
    allow_download: bool,
    allow_explicit: bool,
) -> Result<Arc<Reranker>, String> {
    check_policy(admitted, policy(), allow_explicit)?;
    let spec = spec_for_tier(tier)?;
    let cache = cache_dir();
    let key = load_key(spec, &cache);
    if let Some(model) = loaded_model(&key, admitted.generation) {
        return Ok(model);
    }

    let missing = || {
        format!(
            "Model {} is not completely cached. Download it in Settings or run embed.preflight.",
            spec.model_id
        )
    };
    let cached = cached_snapshot(&cache, spec);
    let model = Arc::new(match cached {
        Some(snapshot) => match load_snapshot(&snapshot, spec) {
            Err(error) if allow_download => {
                prepare_snapshot(&cache, spec, admitted, allow_explicit, Some(error))?
            }
            result => result?,
        },
        None if allow_download => prepare_snapshot(&cache, spec, admitted, allow_explicit, None)?,
        None => return Err(missing()),
    });
    let mut state = global_state()
        .write()
        .map_err(|_| "reranker state lock poisoned".to_string())?;
    check_policy(admitted, policy(), allow_explicit)?;
    state.loaded_key = key;
    state.generation = admitted.generation;
    state.reranker = Some(model.clone());
    Ok(model)
}

/// Borrow the cached reranker for scoring. This path cannot fetch files from the Hub.
pub fn with_global<R>(
    tier: MlTier,
    f: impl FnOnce(&Reranker) -> Result<R, String>,
) -> Result<R, String> {
    let model = ensure_global(tier, policy(), false, false)?;
    f(&model)
}

/// Capture the preference before handing explicit preparation to a background worker.
pub struct Preflight {
    tier: MlTier,
    admitted: Policy,
    explicit_tier: bool,
}

impl Preflight {
    pub fn new(tier_override: Option<MlTier>) -> crate::Result<Self> {
        let mut admitted = policy();
        let explicit_tier = tier_override.is_some();
        if let Some(t) = tier_override {
            spec_for_tier(t).map_err(crate::Error::InvalidParams)?;
            if admitted.override_reason == Some("ABLEBASE_LEXICAL_ONLY") {
                return Err(crate::Error::InvalidParams(
                    "ABLEBASE_LEXICAL_ONLY disables ML ranking.".into(),
                ));
            }
            admitted.tier = t;
        }
        Ok(Self {
            tier: admitted.tier,
            admitted,
            explicit_tier,
        })
    }

    pub fn run(self) -> crate::Result<serde_json::Value> {
        ensure_global(self.tier, self.admitted, true, self.explicit_tier)
            .map_err(|e| crate::Error::InvalidParams(format!("ML preflight failed: {e}")))?;
        serde_json::to_value(status()).map_err(|e| crate::Error::Internal(e.to_string()))
    }
}

pub(crate) fn set_tier(tier: MlTier) -> crate::Result<()> {
    if tier != MlTier::Off {
        spec_for_tier(tier).map_err(crate::Error::InvalidParams)?;
    }
    let mut state = global_state()
        .write()
        .map_err(|_| crate::Error::Internal("reranker state lock poisoned".into()))?;
    HostState::save_ml_tier(tier)?;
    *state = GlobalState::default();
    Ok(())
}

pub(crate) fn delete_cached_models() -> Result<(), String> {
    if embeddings_allowed() {
        return Err("Switch ML tier to Off before deleting downloaded models.".into());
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
        return Err("Switch ML tier to Off before deleting downloaded models.".into());
    }
    for dir in managed_model_dirs(&cache) {
        fs::remove_dir_all(&dir)
            .map_err(|e| format!("delete model cache {}: {e}", dir.display()))?;
    }
    Ok(())
}

/// Report model readiness without downloading or loading anything.
pub fn status() -> EmbedderInfo {
    status_in_cache(&cache_dir(), policy(), cache_override().is_none())
}

fn status_in_cache(cache: &Path, policy: Policy, managed: bool) -> EmbedderInfo {
    let spec = &LIGHTWEIGHT_SPEC;
    let cached = cached_snapshot(cache, spec).is_some();
    let loaded = (policy.enabled() && cached)
        .then(|| loaded_model(&load_key(spec, cache), policy.generation))
        .flatten();
    let model_bytes = if managed && is_managed_directory(cache) {
        managed_model_dirs(cache)
            .map(|dir| directory_bytes(&dir))
            .sum()
    } else {
        0
    };
    EmbedderInfo {
        tier: policy.tier,
        saved_tier: policy.saved_tier,
        available_tiers: available_tiers(),
        checksum: loaded
            .as_ref()
            .map_or_else(|| spec.checksum.to_owned(), |m| m.checksum.clone()),
        pinned: true,
        ready: loaded.is_some(),
        model_id: spec.model_id.to_owned(),
        cache_dir: cache.display().to_string(),
        cached,
        saved_enabled: policy.saved_enabled(),
        enabled: policy.enabled(),
        override_reason: policy.override_reason,
        model_bytes,
        can_delete: managed && !policy.enabled(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_a_allows_off_and_lightweight_and_rejects_phase_b_tiers() {
        assert!(spec_for_tier(MlTier::Lightweight).is_ok());
        assert!(spec_for_tier(MlTier::Off).is_err());
        assert!(spec_for_tier(MlTier::Medium).is_err());
        assert!(spec_for_tier(MlTier::Heavy).is_err());
        assert!(set_tier(MlTier::Medium).is_err());
        assert!(set_tier(MlTier::Heavy).is_err());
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
    fn lightweight_checksum_is_64_hex() {
        assert_eq!(LIGHTWEIGHT_CHECKSUM.len(), 64);
        assert!(LIGHTWEIGHT_CHECKSUM.chars().all(|c| c.is_ascii_hexdigit()));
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
        let off = Policy::new(HostState::default(), false, false);
        let cold = status_in_cache(dir.path(), off, true);
        assert!(!cold.ready);
        assert!(!cold.enabled);
        assert!(!cold.cached);
        assert!(cold.pinned);
        assert_eq!(cold.tier, MlTier::Off);
        assert_eq!(cold.checksum, LIGHTWEIGHT_CHECKSUM);

        let snapshot = dir
            .path()
            .join(cache_folder(&LIGHTWEIGHT_SPEC))
            .join("snapshots/rev");
        let weights = snapshot.join(LIGHTWEIGHT_SPEC.onnx_file);
        fs::create_dir_all(weights.parent().unwrap()).unwrap();
        fs::write(weights, b"weights").unwrap();
        assert!(!status_in_cache(dir.path(), off, true).cached);
        for file in TOKENIZER_FILES {
            fs::write(snapshot.join(file), b"{}").unwrap();
        }
        let warm = status_in_cache(dir.path(), off, true);
        assert!(warm.cached);
        assert!(!warm.ready);
        assert!(warm.model_bytes > 0);
        assert!(warm.can_delete);
        assert!(!status_in_cache(dir.path(), off, false).can_delete);
    }

    #[test]
    fn managed_dirs_includes_legacy_minilm_for_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("models--Xenova--all-MiniLM-L6-v2");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("stub.bin"), b"12345").unwrap();
        let dirs: Vec<_> = managed_model_dirs(dir.path()).collect();
        assert_eq!(dirs, vec![old]);
    }

    #[test]
    fn disabling_invalidates_preparation_even_after_enabling_again() {
        let mut host = HostState::default();
        assert!(!Policy::new(host.clone(), false, false).enabled());
        assert!(Policy::new(host.clone(), false, true).enabled());
        assert!(!Policy::new(host.clone(), true, true).enabled());
        host.ml_tier = MlTier::Lightweight;
        let started = Policy::new(host.clone(), false, false);
        assert!(check_policy(started, started, false).is_ok());
        let off = Policy::new(HostState::default(), false, false);
        assert!(check_policy(off, started, false).is_err());
        assert!(check_policy(started, off, true).is_ok());
        host.generation += 1;
        assert!(check_policy(started, Policy::new(host, false, false), false).is_err());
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
