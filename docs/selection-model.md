# Selection model options (ranking evidence for a JD)

Goal: pick the right bullets/skills for a job description, **without inventing claims**, in a desktop app that should **work on any normal computer** (CPU-only, offline-capable, reasonable install size).

“Model” here means any decision procedure — not necessarily an LLM.

## Options compared

| Approach | Pick quality | Bundle / any PC | Offline | Notes |
|---|---|---|---|---|
| **A. Lexical / BM25 + aliases** (current baseline) | Weak–OK on keyword hits; fails on paraphrase and soft/irrelevant roles | Excellent (~0 MB) | Yes | Fast, deterministic. Already in-tree. |
| **B. Classical ML** (TF‑IDF / logistic on hand labels) | Needs labeled data you don’t have yet | Excellent | Yes | Good later if we collect “accepted selections.” |
| **C. Small embedding model** (e.g. `all-MiniLM-L6-v2` INT8 ONNX, ~23 MB) | Strong semantic match for short JD↔bullet text; still won’t invent | Good: +~25–50 MB assets + ONNX Runtime; CPU; no GPU | Yes if assets shipped with install | Best balance for this product. |
| **D. Larger embeddings** (bge-base, e5-base, …) | Marginally better | Heavier RAM/disk; slower laptops struggle | Yes if shipped | Diminishing returns for resume snippets. |
| **E. Tiny LLM** (Phi‑3 mini, Gemma 2B, …) | Can “reason” about fit; risk of rewriting/hallucinating | Poor for “any PC”: multi‑GB, slow CPU, RAM spikes | Awkward | Wrong tool for ranking a few hundred bullets. |
| **F. Cloud LLM API** | High quality if prompted carefully | Needs network + keys; not local-first | No | Against product stance; OK only as optional later. |

## Recommendation

**Ship a hybrid scorer:**

1. **Always-on lexical/BM25 layer** (no extra deps) — aliases, section weights, tech priors.  
2. **Bundled small embedding model** — quantized **`all-MiniLM-L6-v2`** (Apache-2.0) via ONNX Runtime (`ort` / `fastembed` in Rust).  
3. **Blend** scores (e.g. `0.4 * lexical + 0.6 * cosine(JD, bullet)`), then pack as today.  
4. **Fallback:** if the ONNX model fails to load, lexical-only (app still works).

### Why MiniLM, not an LLM

- Ranking ~100–300 short bullets against one JD is a **similarity** problem, not a generation problem.  
- ~23 MB INT8 ONNX + CPU inference is realistic on ordinary Windows/Mac/Linux laptops.  
- Same engine as many local RAG apps; mature Rust bindings.  
- Keeps the hard rule: **only score existing evidence**.

### Packaging

- Prefer **shipping model files with the app** (or first-run install into app data) so offline works after install.  
- Do not require HuggingFace at resume-build time on every machine.  
- Keep model id + version in the score result (`engine: "hybrid-minilm-…"`) for reproducibility.

### Explicitly not V1

- In-process chat LLM for rewriting resumes.  
- GPU-only models.  
- Cloud-required scoring.

## Implementation status

1. ~~Strengthen lexical layer (tech/soft role priors)~~ — done.  
2. ~~Hybrid MiniLM via `fastembed` + dynamic ONNX Runtime~~ — done (`crates/skillsbase-core/src/embed.rs`).  
3. ~~Packer unchanged (consumes scores only)~~ — done.  
4. **In progress:** dogfood on real JDs; soft-skill dampening on tech JDs; tune blend weights in [scoring.md](scoring.md).

### Runtime knobs

| Env | Effect |
|---|---|
| `SKILLSBASE_LEXICAL_ONLY=1` | Skip embeddings; `engine: local-heuristic` |
| `ORT_DYLIB_PATH` | Path to `onnxruntime.dll` / shared lib (Windows build also auto-caches 1.24.x) |
| `SKILLSBASE_MODEL_CACHE` | Override MiniLM download/cache directory |
