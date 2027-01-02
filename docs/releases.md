# Release checklist

Run commands from the repository root. The [desktop release workflow](../.github/workflows/release-desktop.yml) runs in `jaxon-larsen/ablebase`. Installers, CLI archives and updater metadata live in [ablebase-releases](https://github.com/jaxon-larsen/ablebase-releases/releases). Publishing there makes the update available to users.

## Verification record

Coordinate with anyone editing this checkout before staging or committing. Agree who will update the branch and keep it stable during testing. After installing Desktop dependencies, record the starting commit and working tree. Run the last command again after the checks below.

```powershell
$tested = git rev-parse HEAD
git status --short
npm --prefix apps/desktop run check:tracked
# After the test round, in the same shell
node scripts/check-docs.mjs --verify --expect-head $tested
```

`check:tracked` checks strict local documentation links, API parity, staged whitespace and local imports in tracked JavaScript, TypeScript and Svelte scripts. It checks literal relative and `$lib/` imports in both the working tree and the index. Review computed paths, assets and new files separately. If HEAD moves, compare the changes and repeat affected checks. Record uncommitted changes alongside the SHA. Recheck the exact candidate in CI before publishing.

For Desktop reviews, lead with the task a person tried and the visible outcome. For example, record whether the last page was readable and whether saving kept the selected line in view. Report optional Library timings separately, with the fixture and build used.

Record the SHA, platform, versions and fixture for each candidate. Keep four entries in the report.

| Status | Evidence to include |
| --- | --- |
| Implemented | Changed behavior and scope |
| Automatically verified | Commands or run links, suites executed and results |
| Manually verified | Steps exercised, platform and observed results |
| Outstanding | Failed, skipped or untested paths, reasons and next checks |

## Before tagging

- [ ] Pick an unused version. If the manifests still need a bump, run `node apps/desktop/scripts/version-check.mjs --set X.Y.Z` once. Check free space first on Windows. Run `cargo check -p ablebase-core` to refresh workspace entries in `Cargo.lock` if needed. Confirm all five version files are updated and staged (`Cargo.toml`, `Cargo.lock`, `apps/desktop/package.json`, `apps/desktop/package-lock.json`, `apps/desktop/src-tauri/tauri.conf.json`), check `git status -s`, review the diff and run `node apps/desktop/scripts/version-check.mjs --tag vX.Y.Z`.
- [ ] Install frontend dependencies once with `npm --prefix apps/desktop ci`. Run `npm --prefix apps/desktop run test:release`, `npm --prefix apps/desktop run check` and `npm --prefix apps/desktop run build`. The release regression tests use a simulated GitHub client without secrets.
- [ ] Run `cargo clippy --locked --workspace --all-features --all-targets -- -D warnings` and then `cargo test --locked --workspace --all-features`. Record any skipped tests. Run `git diff --check` and [verify the tracked files](#verification-record).
- [ ] Exercise the Windows builder as described below. Export a PDF and DOCX from demo evidence. Check the page target, edited dates, explicit line breaks and working public links. Internal `block:` links belong only in the interactive preview. Check DOCX pagination in Word separately, including a header too long to share a line with its date. On Windows with Word, LibreOffice and Poppler, run [`scripts/check-docx-pages.ps1 <export-dir>`](../scripts/check-docx-pages.ps1) to compare page counts. CI validates sample PDFs with [pinned veraPDF](../.github/scripts/check-pdf-profiles.sh). That covers only machine-checkable rules, so check reading order, headings and links with a screen reader.
- [ ] Confirm CI passed for the exact commit, including the `ablebase-cli-Windows` and `ablebase-cli-Linux` artifacts. Check the updater public key, release repository token and signing secrets. Review [release notes](../.github/release-notes.md) for the version being published. Keep secrets out of logs. With release approval, push an annotated `vX.Y.Z` tag on the tested commit. A tag push starts the workflow, so avoid a second manual dispatch.

**Reuse build results.** Check `Get-PSDrive C` before Cargo work on Windows. Use one checkout and target directory for each round, and run Cargo commands sequentially to avoid waiting on the same lock. If space is low, set `CARGO_PROFILE_DEV_DEBUG` and `CARGO_PROFILE_TEST_DEBUG` to `line-tables-only`, as CI does. The target directory may be outside the repo. Find it with `cargo metadata --no-deps --format-version 1`. Reuse passing checks for unchanged inputs. For CLI-only checks on SpaghettiSteed, prefer the matching CI artifact and verify its `COMMIT`. Build the debug binaries together once for the Windows smoke test. A frontend-only change needs no Rust rebuild.

## Windows desktop smoke test

Use Windows with WebView2, Node 22 and the Tauri build prerequisites. Ensure port 1420 is available. After installing dependencies, run each command only after the previous one succeeds.

```powershell
Get-PSDrive C
cargo build --locked -p ablebase-desktop -p ablebase-cli
npm --prefix apps/desktop run check
npm --prefix apps/desktop run build
npm --prefix apps/desktop run smoke:windows
```

Keep `check` and `build` out of the smoke run. Both can regenerate files that make Vite reload the WebView mid-click. If a timeout follows a Vite page reload, let the other commands finish and rerun the affected workflow alone. If it fails again, inspect the failure screenshot and error log. Run the full suite before release.

To rerun one workflow, append `editor`, `layout`, `recovery`, `portfolio` or `preview` to the smoke command. For example, `npm --prefix apps/desktop run smoke:windows recovery` starts with a fresh demo database. Run one at a time. The command without a name runs the full suite and is the release check.

Run `npm --prefix apps/desktop run smoke:windows loading` separately to measure the Library. This opt-in benchmark uses the demo and then adds 1,000 synthetic projects with two bullets and one skill link each. It reports median and 95th percentile times over 20 runs after a warm-up. Open starts at the connecting banner on reload, return starts at the Library navigation click, and save starts at the profile save click. Each ends on the frame following detection of the first entry or the revised profile. Compare like builds on the same machine. WebView startup and fixture creation fall outside these timings.

In both themes, the full suite checks the Library and saved Résumés at 390, 900 and 1280 pixels wide. It checks horizontal overflow and uses the search shortcut and Tab to verify accessible names, focus visibility and clearance below the header. It checks rendered text contrast at 4.5:1 and borders and focus rings at 3:1 on the sampled controls. Check increased text size, reduced motion and the remaining keyboard paths manually.

For a visual comparison, set `$env:ABLEBASE_SMOKE_CAPTURE = "1"` before running the smoke test. The test prints its unique `dogfood/desktop-captures-*` directory. It covers both themes, the file menu, compact and full Library views, custom types, linked skills, search, sorting, discard guards and returning from other routes. It compares entries and shared revisions before and after browsing.

The Library editing pass adds synthetic records for all nine built-in types, checks unrelated edits against the original values, and exercises duplicate labels, ambiguous aliases, batch paste, independent exclusions, link validation and explicit unlinking. The test checks related-entry rows at 390 and 1,280 pixels, searching by bullet text, keyboard selection and closing a form after typing only a query. It opens **Change history** directly and checks that creations have no **Review revert** action. It also exercises custom page targets, duplicate link labels and narrow layout previews. Run the `library_` cases in [cutover](../crates/ablebase-cli/tests/cutover.rs) for rollback, ZIP restore and field publication checks.

The [saved résumé checks](../apps/desktop/scripts/saved-resumes.mjs) exercise twelve fictional drafts, search, sorting, rename, duplication, editing a copy, download cancellation and deletion. The test supplies paths in place of the native save dialog, runs the real PDF and Word exporters and verifies file hashes against receipts. With Poppler installed, it compares the text of PDFs downloaded from the list and editor. Check **Open in default app** with a word processor separately.

The creation pass exercises manual and automatic proposals, selection across searches, ordering, style changes, independent template sections and page targets, posting changes and ambiguous skills. Selecting a line opens the first-save prompt. The test compares saved IDs before preview and after Cancel, then checks that confirmation adds exactly the ID opened for editing. It verifies focus on the selected line. The creation checks verify that the picker opens on request, preview and apply a selection, reorder unsaved items with Undo and Redo and verify expanded sections survive the first save. The saved outline also checks section movement, focus and Undo.

Run `npm --prefix apps/desktop run smoke:windows preview` to isolate the [multi-page A4 check](../apps/desktop/scripts/layout.mjs). It also runs in the full suite. The fixture adds 30 roles and uses an unlimited page target. At 390, 900 and 1,280 pixels wide, the check measures each sheet in **Fit page** and **Fit width**, scrolls to the last margin and checks that saving preserves the last page and zoom choice.

Run the [generation tests](../crates/ablebase-cli/tests/generation.rs) for stale reviews, exact confirmation, manual protection, zero limits and strict overflow. On memory-constrained Windows machines use `cargo test --locked --workspace --all-features -j 1` to link one target at a time.

The [editor checks](../apps/desktop/scripts/editor.mjs) exercise a repeated wrapped bullet, caret position, drag and keyboard ordering, hidden recovery, undo and redo, scoped selection, new shared evidence, alternatives and a profile conflict. Run the [dispatcher tests](../crates/ablebase-cli/tests/editing.rs) for stale preview rejection, contact visibility, source identity and atomic writes.

The [layout checks](../apps/desktop/scripts/layout.mjs) cover style isolation, preview cancellation, strict PDF routing from both menus, Word availability, fitting, undo and opt-out. The Rust test `every_style_preserves_labeled_fields_and_group_links_on_letter_and_a4` checks five styles on both paper sizes, including public link destinations, hidden data and internal preview links. Linux CI requires Poppler's `pdftotext` and `pdfinfo -url`. Record any missing local tool as a skipped check. Open the DOCX files in Word to check editing and pagination.

The recovery pass in [editor.mjs](../apps/desktop/scripts/editor.mjs) checks stale revert and suggestion previews, explicit conflict override, mixed-case contact links and focus after comparison. The portfolio pass opens the preview from the Library and Settings. It compares the graph with the file, checks cancellation and a concurrent edit, refreshes the preview and checks keyboard focus and narrow scrolling. Use a disposable destination for a separate check of the native JSON file picker.

The [smoke test](../apps/desktop/scripts/smoke-windows.mjs) starts its own Vite server and debug desktop process. It seeds `fixtures/demo/seed.jsonl` under a fresh `dogfood/desktop-smoke-*` directory and checks the active database before editing. It exercises search and sizing, manual, general and tailored drafts, posting changes, unsaved navigation, edits, undo and redo, explicit shared changes, overlapping library requests, failed exports, section limits and PDF and Word hashes through the native bridge. Check native save dialogs separately. It closes its processes and removes the temporary profile on success. On failure, inspect the reported directory for the demo database and screenshot. Fix the cause before running the test again.

### Hosted Windows evidence

The Windows smoke job is informational. Promote it by removing `continue-on-error` in [CI](../.github/workflows/ci.yml) after three consecutive successful full runs on hosted Windows for the current suite. Keep the failure diagnostics. Record the three run URLs and SHAs. Inspect the actual step in each distinct run, since a green workflow can include a skipped or failed smoke test.

```sh
gh run list --workflow ci.yml --branch master --limit 15 --json databaseId,headSha,url
gh run view RUN_ID --json jobs --jq '.jobs[] | select(.name == "windows desktop smoke") | {job: .conclusion, smoke: (.steps[] | select(.name == "Run Windows Desktop smoke test") | .conclusion)}'
```

Count a run only when the job and step both succeeded. Ignore successful path-filter skips. Start over after a failure, cancellation or runner setup error. Local and focused runs do not count.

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
