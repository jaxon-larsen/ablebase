# Ablebase release and CI improvement plan

This plan records the CI and release work against [CI](../.github/workflows/ci.yml), [release packaging](../.github/workflows/release-desktop.yml) and the [publisher](../apps/desktop/scripts/release.mjs). The workflow changes in sections 1–4 are implemented in the current workflows. Follow the [release checklist](releases.md) to publish. Warm CI timing is recorded below. Remaining acceptance is the next approved release.

Keep the annotated tag trigger, all supported platforms, signed updates, strict publication checks and existing CLI artifact names. Keep release credentials out of CI and pull requests.

## What the runs show

[CI on 9729ec4](https://github.com/jaxon-larsen/ablebase/actions/runs/50454582339) took 7m 10s. The ten runs ending with this commit had a median of 7m 09s. [Release on the same commit](https://github.com/jaxon-larsen/ablebase/actions/runs/50455328318) took 43m 44s including the draft retry. All six release jobs missed their Rust cache. Windows Desktop finished last at 42m 02s. Jobs overlap. Improving the longest job reduces elapsed time, and avoiding redundant jobs also saves runner minutes.

| Measurement | Observed | Implication |
| --- | --- | --- |
| Linux CLI compile | 1m 15s in CI, 11m 15s in release | Reuse the tested artifact. |
| Windows CLI compile | 2m 21s in CI, 27m 19s in release | Reuse the tested artifact here too. |
| Linux Desktop | 4m 27s core build, 16m 18s Tauri compilation | 131 identical crate names and versions appear in both compiles. Some may have different features. Measure the net savings. |
| Windows Desktop | 8m 44s preliminary build, 30m 03s Tauri step, 2m 20s cache save | Get ONNX Runtime without a preliminary application build. |
| Linux CI cleanup | 2m 42s for CLI, 1m 38s for tests | Reclaim disk only when needed. The test job used about 19 GB after cleanup. |
| Rust test job | 1m 34s cache restore, 20s Clippy, 2m 50s workspace tests | Measure restore and linking as well as compilation. Preserve coverage. |
| Cache occupancy | 18 caches totaling 11.25 GB during release | Check retention before adding caches. Confirm the configured limit and measure evictions. |

The first preparation job created a draft, then its immediate list query missed it. The retry found it. The default-branch CI caches had different job keys from the release jobs. GitHub also isolates caches across tags. A shared key needs a compatible default-branch cache to work.

## Warm measurements on b53a061

The landing [push CI](https://github.com/jaxon-larsen/ablebase/actions/runs/50526089194) on `b53a061` took 29m 03s while it filled a cold Windows Desktop cache. The three later dispatches below are the warm comparable set.

Comparable warm CI is the ordinary path: cargo test, desktop checks, and the Windows and Linux CLI artifacts. Manual `workflow_dispatch` always warms the Windows Desktop cache, so dispatch whole-run duration includes that extra job. Release reuse still looks only at a successful default-branch push run.

Three sequential warm dispatches on `b53a061` all hit the Rust caches and passed Clippy, workspace tests, frontend checks, and CLI `--version` smokes as `ablebase 0.2.2`. Linux CI installed Poppler `pdftotext` 26.01.0. The cargo test job still started near 14 GiB free, removed `/usr/share/dotnet`, and finished near 9.0 GiB free. Linux CLI disk cleanup skipped at 13 GiB free.

| Run | Ordinary path | cargo test | Windows CLI | Linux CLI | Desktop checks | Dispatch total | Warm-up |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [50529566911](https://github.com/jaxon-larsen/ablebase/actions/runs/50529566911) | 3m 47s | 2m 53s | 3m 47s | 1m 37s | 31s | 7m 20s | 7m 14s |
| [50530441347](https://github.com/jaxon-larsen/ablebase/actions/runs/50530441347) | 4m 44s | 4m 44s | 3m 33s | 1m 53s | 20s | 7m 20s | 7m 16s |
| [50531380400](https://github.com/jaxon-larsen/ablebase/actions/runs/50531380400) | 4m 54s | 4m 54s | 2m 51s | 1m 32s | 22s | 6m 05s | 5m 59s |

Ordinary-path times above are the longest ordinary job. Median ordinary warm CI is 4m 44s, under the five-minute goal. The later cargo test jobs spent about 1m 07s to 1m 09s restoring a 1.17 GiB cache and 1m 33s to 1m 38s compiling tests, so runner variance still moves that job. Warm-up stayed near 6m to 7m after a cache hit and compiled Desktop in 4m 36s to 5m 39s. Each dispatch used about 16 to 18 runner minutes. Warm-up is already limited to Windows.

[Release dry-run 50529563985](https://github.com/jaxon-larsen/ablebase/actions/runs/50529563985) passed the 25 release safeguards and actionlint in 19s, with publication jobs skipped. `v0.2.2` remains the published release. A dry run cannot prove the fifteen-minute warm three-platform release goal. Measure that on the next approved unused version. Do not move `v0.2.2` or replace its public assets to test the workflow.

At measurement time the repository held 16 Actions caches totaling 10.33 GB, including leftover `v0.2.2` tag caches and older Linux test caches. No eviction was observed across these warm runs.

## 1. Make publication reliable

- [x] In `.github/workflows/release-desktop.yml`, change `uploadUpdaterJson: false` to `includeUpdaterJson: false`. Drop the action's redundant format preference. Preserve NSIS preference in `apps/desktop/scripts/release.mjs`. The [action used by this run](https://github.com/tauri-apps/tauri-action/blob/84b9d35b5fc46c1e45415bdb6144030364f7ebc5/action.yml) defaults to uploading a manifest. Each of the three Desktop jobs wrote one. Only the final publisher should write `latest.json` and `SHA256SUMS.txt`.
- [x] In `release.mjs`, create a missing draft once. Use the returned ID when available and retry reads with bounded backoff when GitHub has not exposed the draft yet. Recover a lost create response by reading state. Reject duplicate drafts, permission failures, changed tags, and unknown state. Never repeat creation blindly. Keep verification of a public tag read-only.
- [x] Before publishing, compare the complete expected asset list with the draft, check CLI archive digests, verify updater signatures against the configured public key, and read back the uploaded combined manifest. Fail on missing platforms or duplicate names. After publishing, verify again, including the stable latest endpoint. Keep the existing recovery for an ambiguous publication response.
- [x] Review and upgrade checkout, setup-node, and upload-artifact to supported Node 24 action revisions in both workflows. Check transitive actions for the `punycode` and `url.parse` notices. Changing the application's Node version alone will not fix an action's embedded runtime. Pin tested action revisions and run actionlint with input validation. Keep warnings visible. Track action deprecations separately from application warnings.
- [x] Extend `apps/desktop/scripts/release.test.mjs` with delayed visibility, lost response, duplicate draft, missing platform, bad signature, bad checksum, and public rerun cases. Check workflow inputs separately against the pinned action metadata. Confirm one draft, one manifest writer, and zero writes on a public rerun.

## 2. Stop recompiling the same CLI

- [x] In `.github/workflows/ci.yml`, keep producing `ablebase-cli-Windows` and `ablebase-cli-Linux` with the executable, ONNX library, and `COMMIT`. Use locked builds and check `--version` and `--help`. Record the artifact ID and digest. Keep existing automation compatible.
- [x] In the release workflow, resolve the tag to its commit. Find the successful trusted push run of this repository's CI on the default branch for that exact SHA. For each matching platform, fetch the artifact by ID with read-only permissions. Reject pull-request artifacts. Verify the archive digest before extraction, then check `COMMIT`, architecture, runtime, executable version, and expected filenames. Restore Unix executable permissions. Keep the public archives flat and omit the internal `COMMIT` marker.
- [x] If an artifact expired or was never built, use the same locked build and packaging path from source. A digest, provenance, or content mismatch should fail the release. Keep macOS on its existing source build initially. Avoid making Desktop wait on an entire CLI build.
- [x] Test missing, expired, incorrect, and tampered artifacts. [GitHub documents artifact digest validation](https://docs.github.com/en/actions/tutorials/store-and-share-data#validating-artifacts). Explicitly enforce failure on mismatches.

## 3. Shorten the Desktop build

- [x] Use one version and platform mapping for runtime acquisition and staging. Reuse the verified same-platform ONNX library when available. Otherwise fetch just the pinned runtime, verify its checksum and architecture, and cache it by version and platform. Use a single local source for the pinned version shared with `crates/ablebase-core/build.rs`.
- [x] Set `ORT_DYLIB_PATH` to a file outside the staging directory. Run `stage-ort.mjs` once through the existing Tauri prebuild hook. Remove the preliminary `cargo build --release -p ablebase-core` and duplicate staging step after proving clean builds. Require the correct runtime inside every distributed archive and bundle. Keep local development fallback behavior.
- [x] Use the same Rust toolchain, target, features, profile, and dependency key for Desktop release dependencies on trusted `master` builds and tag runs. Use a per-platform [rust-cache shared key](https://github.com/Swatinem/rust-cache) and restrict cache writes to trusted default-branch builds. [GitHub cache scope](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching#restrictions-for-accessing-a-cache) prevents reuse across different tags. Avoid version-only invalidation where possible.
- [x] First benchmark a Windows cache warm-up on dependency, feature, or toolchain changes and by manual request. Keep it out of the ordinary CI critical path. Extend to Linux and macOS only when the saved time justifies storage and runner minutes. Avoid redundant target directories and cold tag-only writes. The Windows tag cache save alone delayed publication by 2m 20s. Track cache bytes, hit rate, age, and eviction. Measure the effect on runner costs before increasing capacity.

## 4. Trim routine CI and measure it

- [x] Measure free space before cleanup and after each heavy step on cold and warm runners. Replace unconditional removal of large SDKs with job-specific thresholds and a safety margin. Stop reclaiming space once the target is met. Test low-space handling.
- [x] Benchmark reduced debug information for CI test binaries and a smaller dependency cache. Keep release compilation settings, locked dependency resolution, Clippy with warnings denied, workspace tests, frontend checks, smoke tests and signing checks. Cancel superseded pull-request runs only. Preserve tag runs and trusted CI runs needed for promotion.
- [x] Report durations, cache hits, download and restore times, asset sizes, and source-build fallback reasons in the Actions summary. Measure total runner minutes separately from time to publication.

## Rollout and acceptance

Sections 1–4 are implemented in the current workflows. Keep the original rollout order below as the acceptance record. Warm CI measurement is recorded above. Remaining work is the next approved release.

1. Land release correctness and simulated regressions first. Add a dry run that cannot publish or access production signing credentials. Use test keys and local staging for signing checks.
2. Land CLI reuse, then runtime staging and Desktop caching, then CI cleanup in separate changes. Retain a manual clean-build path. Test a warm run, a forced cold run, an expired artifact, and refusal of a wrong SHA.
3. Compare at least three comparable runs before drawing conclusions. The warm CI goal was median ordinary-path CI below five minutes. Measured median is 4m 44s. The warm three-platform release goal remains below fifteen minutes and is still unmeasured. Report actual timings and costs. If warm-up costs more overall, narrow it to selected platforms. Warm-up is already Windows-only.
4. On the next approved release, verify every package, updater metadata, a disposable upgrade from the prior release, and public rerun safety. Never move a published tag or replace verified public assets to test workflow changes.
