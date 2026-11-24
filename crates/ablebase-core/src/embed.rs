//! Local MiniLM embeddings for hybrid selection scoring.
//! See docs/selection-model.md.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};

const BATCH: usize = 32;

pub struct Embedder {
    model: Mutex<TextEmbedding>,
}

impl Embedder {
    pub fn model_id(&self) -> &'static str {
        "all-MiniLM-L6-v2"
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

fn cache_dir() -> PathBuf {
    if let Ok(p) = std::env::var("ABLEBASE_MODEL_CACHE").or_else(|_| std::env::var("SKILLSBASE_MODEL_CACHE")) {
        return PathBuf::from(p);
    }
    if let Ok(p) = std::env::var("FASTEMBED_CACHE_DIR") {
        return PathBuf::from(p);
    }
    // Prefer app-ish local cache over cwd pollution.
    dirs_cache()
        .unwrap_or_else(|| PathBuf::from(".ablebase"))
        .join("models")
        .join("fastembed")
}

fn dirs_cache() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))
        })?;
    let ablebase_path = base.join("ablebase");
    if ablebase_path.exists() {
        return Some(ablebase_path);
    }
    let skillsbase_path = base.join("skillsbase");
    if skillsbase_path.exists() {
        return Some(skillsbase_path);
    }
    Some(ablebase_path)
}

fn lexical_only() -> bool {
    let var = std::env::var("ABLEBASE_LEXICAL_ONLY")
        .or_else(|_| std::env::var("SKILLSBASE_LEXICAL_ONLY"));
    matches!(
        var.as_deref(),
        Ok("1") | Ok("true") | Ok("TRUE") | Ok("yes")
    )
}

/// Lazy global embedder. Returns `None` if disabled or load fails (caller falls back to lexical).
pub fn try_global() -> Option<&'static Embedder> {
    if lexical_only() {
        return None;
    }
    static CELL: OnceLock<Option<Embedder>> = OnceLock::new();
    CELL.get_or_init(|| match load() {
        Ok(e) => {
            eprintln!(
                "ablebase: loaded {} embeddings from {}",
                e.model_id(),
                cache_dir().display()
            );
            Some(e)
        }
        Err(e) => {
            eprintln!("ablebase: embedding model unavailable ({e}); using lexical scores only");
            None
        }
    })
    .as_ref()
}

fn ensure_ort_dylib() {
    // Prefer build-script path, then common cargo target locations.
    if std::env::var_os("ORT_DYLIB_PATH").is_some() {
        return;
    }
    if let Some(p) = option_env!("ABLEBASE_ORT_DLL").or(option_env!("SKILLSBASE_ORT_DLL")) {
        if PathBuf::from(p).is_file() {
            std::env::set_var("ORT_DYLIB_PATH", p);
            return;
        }
    }
    // Prefer build-script path; also scan LOCALAPPDATA/.../onnxruntime/<ver>/ for any version.
    let mut candidates = vec![PathBuf::from("onnxruntime.dll")];
    if let Some(base) = dirs_cache() {
        let ort_root = base.join("onnxruntime");
        if let Ok(entries) = std::fs::read_dir(&ort_root) {
            let mut vers: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            vers.sort();
            vers.reverse(); // newest-looking first
            for dir in vers {
                let dll = dir.join("onnxruntime.dll");
                if dll.is_file() {
                    candidates.push(dll);
                }
            }
        }
    }
    for c in candidates {
        if c.is_file() {
            std::env::set_var("ORT_DYLIB_PATH", &c);
            return;
        }
    }
}

fn load() -> Result<Embedder, String> {
    ensure_ort_dylib();
    let cache = cache_dir();
    std::fs::create_dir_all(&cache).map_err(|e| format!("create model cache: {e}"))?;
    // Prefer quantized MiniLM when available; fall back to full.
    let opts = TextInitOptions::new(EmbeddingModel::AllMiniLML6V2Q)
        .with_cache_dir(cache.clone())
        .with_show_download_progress(true)
        .with_intra_threads(2);
    let model = TextEmbedding::try_new(opts).or_else(|e_q| {
        eprintln!("ablebase: quantized MiniLM failed ({e_q}); trying full MiniLM");
        TextEmbedding::try_new(
            TextInitOptions::new(EmbeddingModel::AllMiniLML6V2)
                .with_cache_dir(cache)
                .with_show_download_progress(true)
                .with_intra_threads(2),
        )
    })
    .map_err(|e| e.to_string())?;
    Ok(Embedder {
        model: Mutex::new(model),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosine_identical_is_one() {
        let a = vec![0.0, 1.0, 0.0];
        assert!((cosine(&a, &a) - 1.0).abs() < 1e-5);
    }
}
