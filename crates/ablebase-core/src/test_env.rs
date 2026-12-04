//! Test-only helpers for the process-wide `ABLEBASE_LEXICAL_ONLY` flag.
//!
//! Environment variables are shared by every thread of a test binary, so any test that sets or
//! clears the flag must hold the guard for its whole body. The guard restores the previous
//! value on drop. Public (but hidden) so integration tests in other crates share one lock.

use std::ffi::OsString;
use std::sync::{Mutex, MutexGuard, OnceLock};

const VAR: &str = "ABLEBASE_LEXICAL_ONLY";

fn env_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Holds the env lock; restores `ABLEBASE_LEXICAL_ONLY` to its prior value on drop.
pub struct LexicalEnvGuard {
    prev: Option<OsString>,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for LexicalEnvGuard {
    fn drop(&mut self) {
        match self.prev.take() {
            Some(v) => std::env::set_var(VAR, v),
            None => std::env::remove_var(VAR),
        }
    }
}

/// Lock and force lexical-only scoring (no ONNX Runtime / model download).
pub fn lexical_only_guard() -> LexicalEnvGuard {
    let lock = env_lock();
    let prev = std::env::var_os(VAR);
    std::env::set_var(VAR, "1");
    LexicalEnvGuard { prev, _lock: lock }
}

/// Lock and clear the flag so tailored scoring must load embeddings.
pub fn hybrid_embeddings_guard() -> LexicalEnvGuard {
    let lock = env_lock();
    let prev = std::env::var_os(VAR);
    std::env::remove_var(VAR);
    LexicalEnvGuard { prev, _lock: lock }
}
