# Release checklist

Run commands from the repository root. See the [CI and release improvement plan](release-ci-plan.md) for timing evidence, implemented workflow changes, and the remaining release verification. The [desktop release workflow](../.github/workflows/release-desktop.yml) runs in `jaxon-larsen/ablebase`. Installers, CLI archives and updater metadata live in [ablebase-releases](https://github.com/jaxon-larsen/ablebase-releases/releases). Publishing there makes the update available to users.

## Before tagging

- [ ] Pick an unused version. If the manifests still need a bump, run `node apps/desktop/scripts/version-check.mjs --set X.Y.Z` once. Check free space first on Windows. Run `cargo check -p ablebase-core` to refresh workspace entries in `Cargo.lock` if needed. Confirm all five version files are updated and staged (`Cargo.toml`, `Cargo.lock`, `apps/desktop/package.json`, `apps/desktop/package-lock.json`, `apps/desktop/src-tauri/tauri.conf.json`), check `git status -s`, review the diff and run `node apps/desktop/scripts/version-check.mjs --tag vX.Y.Z`.
- [ ] Install frontend dependencies once with `npm --prefix apps/desktop ci`. Run `npm --prefix apps/desktop run test:release`, `npm --prefix apps/desktop run check` and `npm --prefix apps/desktop run build`. The release regression tests use a simulated GitHub client without secrets.
- [ ] Run `cargo clippy --locked --workspace --all-features --all-targets -- -D warnings` and then `cargo test --locked --workspace --all-features`. Record any skipped tests. Check `git diff --check` and review new files.
- [ ] Exercise the Windows builder as described below. Export a PDF and DOCX from demo evidence. Check the page target, edited dates, explicit line breaks and working public links. Internal `block:` links belong only in the interactive preview. Check DOCX pagination in Word separately.
- [ ] Confirm CI passed for the exact commit, including the `ablebase-cli-Windows` and `ablebase-cli-Linux` artifacts. Check the updater public key, release repository token and signing secrets. Review [release notes](../.github/release-notes.md) for the version being published. Keep secrets out of logs. With release approval, push an annotated `vX.Y.Z` tag on the tested commit. A tag push starts the workflow, so avoid a second manual dispatch.

**Reuse build results.** Check `Get-PSDrive C` before Cargo work on Windows. Use one checkout and target directory for each round, and run Cargo commands sequentially to avoid waiting on the same lock. Reuse passing checks for unchanged inputs. For CLI-only checks on SpaghettiSteed, prefer the matching CI artifact and verify its `COMMIT`. Build the debug binaries together once for the Windows smoke test. A frontend-only change needs no Rust rebuild.

## Windows desktop smoke test

Use Windows with WebView2, Node 22 and the Tauri build prerequisites. Ensure port 1420 is available. After installing dependencies, run each command only after the previous one succeeds.

```powershell
Get-PSDrive C
cargo build --locked -p ablebase-desktop -p ablebase-cli
npm --prefix apps/desktop run smoke:windows
```

For a visual comparison, set `$env:ABLEBASE_SMOKE_CAPTURE = "1"` before running the smoke test. The test prints its unique `dogfood/desktop-captures-*` directory. It covers both themes, the file menu, compact and full Library views, custom types, linked skills, search, sorting, discard guards and returning from other routes. It compares entries and shared revisions before and after browsing.

The Library editing pass adds synthetic records for all nine built-in types, checks unrelated edits against the original values, and exercises duplicate labels, ambiguous aliases, batch paste, independent exclusions, link validation and explicit unlinking. The smoke test also checks adding text to an existing entry, the revert dialog, custom page targets, duplicate link labels and narrow layout previews. Run the `library_` cases in [cutover](../crates/ablebase-cli/tests/cutover.rs) for rollback, ZIP restore and field publication checks.

The [saved résumé checks](../apps/desktop/scripts/saved-resumes.mjs) exercise twelve fictional drafts, search, sorting, rename, duplication, editing a copy, download cancellation and deletion. The test supplies paths in place of the native save dialog, runs the real PDF and Word exporters and verifies file hashes against receipts. With Poppler installed, it compares the text of PDFs downloaded from the list and editor. Check **Open in default app** with a word processor separately.

The creation pass checks manual and automatic proposals, selection across searches, ordering, review after changing style, canceling before creation, explicit section recommendations, posting changes and ambiguous skills. Run the [generation tests](../crates/ablebase-cli/tests/generation.rs) for stale reviews, exact confirmation, manual protection, zero limits and strict overflow. On memory-constrained Windows machines use `cargo test --locked --workspace --all-features -j 1` to link one target at a time.

The [editor checks](../apps/desktop/scripts/editor.mjs) exercise a repeated wrapped bullet, caret position, drag and keyboard ordering, hidden recovery, undo and redo, scoped selection, new shared evidence, alternatives and a profile conflict. Run the [dispatcher tests](../crates/ablebase-cli/tests/editing.rs) for stale preview rejection, contact visibility, source identity and atomic writes.

The [layout checks](../apps/desktop/scripts/layout.mjs) cover style isolation, preview cancellation, strict PDF routing from both menus, Word availability, fitting, undo and opt-out. Check all five styles on Letter and A4 with synthetic data. Compare PDF text, links and page count, verify both file hashes against receipts, and open the DOCX files in Word to check editing.

The portfolio pass opens the preview from the Library and Settings. It compares the graph with the file, checks cancellation and a concurrent edit, refreshes the preview and checks keyboard focus and narrow scrolling. Use a disposable destination for a separate check of the native JSON file picker.

The [smoke test](../apps/desktop/scripts/smoke-windows.mjs) starts its own Vite server and debug desktop process. It seeds `fixtures/demo/seed.jsonl` under a fresh `dogfood/desktop-smoke-*` directory and checks the active database before editing. It exercises search and sizing, manual, general and tailored drafts, posting changes, unsaved navigation, edits, undo and redo, explicit shared changes, overlapping library requests, failed exports, section limits and PDF and Word hashes through the native bridge. Check native save dialogs separately. It closes its processes and removes the temporary profile on success. On failure, inspect the reported directory for the demo database and screenshot. Fix the cause before running the test again.

## Monitor and verify

- [ ] Find the tag run with `gh run list --workflow release-desktop.yml --branch vX.Y.Z`. Check its commit and monitor `gh run watch RUN_ID --exit-status`. A new release builds desktop packages on three platforms and reuses the matching default-branch CI CLI artifacts for Windows and Linux when they are present. macOS CLI packaging still builds from source. If a CI artifact is missing or expired, that platform falls back to a locked source build. A digest, `COMMIT`, or version mismatch fails the job. A fresh run for an already public tag skips both matrices and verifies the live files.
- [ ] Run `node apps/desktop/scripts/release.mjs verify vX.Y.Z` with an authenticated GitHub CLI. This read-only check compares the manifest version, platform URLs and signatures against release assets, verifies each updater signature against the configured public key, and compares the combined CLI checksums against individual checksum files and GitHub archive digests.
- [ ] Check `gh release view vX.Y.Z -R jaxon-larsen/ablebase-releases --json isDraft,url,assets` for all expected installers, archives and metadata. For a stable release, confirm `gh api repos/jaxon-larsen/ablebase-releases/releases/latest --jq .tag_name` reports the intended tag. Test a signed update from a previous version on a disposable installation.

## Troubleshoot before retrying

1. Find the failing job with `gh run view RUN_ID --json jobs`. Read `gh run view --job JOB_ID --log` and identify the exact operation, repository, tag and resource ID. For an asset ID, inspect `gh api repos/jaxon-larsen/ablebase-releases/releases/assets/ASSET_ID --jq .name`.
2. Read remote state before another write. A publication request can return HTTP 500 after GitHub makes the release public. If it is public, run the read-only verification above. Report the workflow outcome and the public release state separately. Stop when the files verify. If they differ, identify the specific discrepancy and plan a correction without overwriting live assets or moving a published tag.
3. For a draft, check which uploads succeeded. For an unknown state, resolve the access or API failure first. Record the cause you suspect, the evidence supporting it and why the next operation is safe. Retry only the affected job after the cause is addressed. A repeated failure requires a new hypothesis and a discriminating check.
4. A rerun uses the workflow from the original commit. A fix pushed to the default branch cannot repair the old run. Inspect that version's upload steps before any rerun, especially older jobs using `--clobber`. Keep an already verified public release intact.

## Migration capability review

For any major architectural change or breaking migration, compare the candidate directly against the previous stable release before tagging. Classify every user-facing capability as **Preserved**, **Replaced**, or **Intentionally retired** with supporting verification, and review default output quality alongside feature availability.

| Previous capability | Disposition | Verification |
| --- | --- | --- |
| Interactive preview | Preserved | Native smoke test |
| Word preview | Replaced | Open exported DOCX |
| Legacy reader | Intentionally retired | Migration decision |

## Draft visibility and updater files

If preparation reports `Release missing after preparation`, inspect `gh release list -R jaxon-larsen/ablebase-releases` and the release API. The publisher retries draft lookup after creation. Once a single matching draft is visible, run `node apps/desktop/scripts/release.mjs guard vX.Y.Z` to confirm its state. Retry only the failed preparation job on the same tag. If the lookup is still inconclusive, resolve it before creating anything.

Only the publisher writes `latest.json` and `SHA256SUMS.txt`. Desktop jobs set `includeUpdaterJson: false` and fetch the pinned ONNX Runtime without a preliminary `ablebase-core` build. On Windows, `verify-ort-bundles.mjs` checks the MSI via the Windows Installer `File` table cross-checked against `7z l` CAB keys because `7z l` shows opaque WiX keys instead of `onnxruntime.dll`. Verify the public manifest includes `windows-x86_64`, `linux-x86_64` and `darwin-aarch64`. Verify each updater payload with the configured public key. Test `ablebase update --check` and `ablebase update` on a disposable copy of the previous standalone CLI, then check `ablebase --version`. Use `workflow_dispatch` with `dry_run` to run the release safeguards without publishing. Public CLI archives stay flat and omit the internal `COMMIT` marker.
