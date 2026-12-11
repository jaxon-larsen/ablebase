//! Thread-local scoring overrides shared by tests across crates.

pub struct LexicalEnvGuard {
    prev: Option<bool>,
    _thread: std::marker::PhantomData<*const ()>,
}

impl Drop for LexicalEnvGuard {
    fn drop(&mut self) {
        EMBEDDING_OVERRIDE.set(self.prev);
    }
}

fn override_embeddings(enabled: bool) -> LexicalEnvGuard {
    LexicalEnvGuard {
        prev: EMBEDDING_OVERRIDE.replace(Some(enabled)),
        _thread: std::marker::PhantomData,
    }
}

/// Force lexical-only scoring on this thread.
pub fn lexical_only_guard() -> LexicalEnvGuard {
    override_embeddings(false)
}

/// Opt into embeddings on this thread.
pub fn hybrid_embeddings_guard() -> LexicalEnvGuard {
    override_embeddings(true)
}

pub(crate) fn embedding_override() -> Option<bool> {
    EMBEDDING_OVERRIDE.get()
}

thread_local! {
    static EMBEDDING_OVERRIDE: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
    static FORCED_EMBEDDING_FAILURE: std::cell::Cell<Option<&'static str>> =
        const { std::cell::Cell::new(None) };
}

/// Failure reason set by [`fail_embeddings_guard`] on this thread, if any. Scoring reads it so
/// tests in any crate can exercise the lexical fallback without touching ONNX Runtime.
#[doc(hidden)]
pub fn forced_embedding_failure() -> Option<&'static str> {
    FORCED_EMBEDDING_FAILURE.with(std::cell::Cell::get)
}

/// Clears the forced embedding failure on drop.
pub struct EmbeddingFailureGuard;

impl Drop for EmbeddingFailureGuard {
    fn drop(&mut self) {
        FORCED_EMBEDDING_FAILURE.with(|f| f.set(None));
    }
}

/// Make loading embeddings fail with `reason` on the current thread until the guard drops.
/// Pair it with [`hybrid_embeddings_guard`]: lexical-only mode never tries embeddings.
pub fn fail_embeddings_guard(reason: &'static str) -> EmbeddingFailureGuard {
    FORCED_EMBEDDING_FAILURE.with(|f| f.set(Some(reason)));
    EmbeddingFailureGuard
}
