# Bundled resources

`scripts/stage-ort.mjs` copies the ONNX Runtime shared library (`onnxruntime.dll`,
`libonnxruntime.so`, or `libonnxruntime.dylib`) here before `tauri build`. Everything in this
folder is listed under `bundle.resources` in `tauri.conf.json`. The ORT binaries themselves are
git-ignored; this README keeps the folder (and the `resources/*` glob) non-empty.

`ablebase-core` looks for ORT in `resources/` beside the executable (and in the macOS
`Contents/Resources` / Linux `lib/<app>/resources` equivalents).

The pinned version and platform map live in `crates/ablebase-core/ort-runtime.json`.
`scripts/fetch-ort.mjs` reuses that cache or downloads the NuGet package. Windows stages the
DLL from `%LOCALAPPDATA%\ablebase-build-cache\onnxruntime\<version>\`, the same pinned
library in the legacy `%LOCALAPPDATA%\ablebase\onnxruntime\<version>\` cache, or from an
explicit `ORT_DYLIB_PATH`. Once the installed app verifies its bundled runtime, it can remove
legacy ONNX Runtime DLLs through version 1.24.4 from its old build cache.
