## What's new in 0.3.1 (schema 10 / API 3 / backup 3)

This release switches Desktop and CLI to one document model and API 3. Your saved résumés keep their own wording after library edits, and every built-in template starts with unset section limits.

### Upgrading an existing library

Existing libraries are **never migrated in place**. Conversion copies your evidence (entries, bullets, links, identities, exclusions, descriptions and unambiguous skill aliases) into a new database and leaves the original intact. Old drafts, postings, confirmations, presets, library settings and histories remain in the original file.

1. Close all other Ablebase Desktop and CLI windows before converting.
2. In Desktop, open your existing database to launch the side-by-side upgrade flow (or run `ablebase --db <old.db> library upgrade --destination <new.db>`).
3. If your machine does not have a retained v0.2.2 CLI reader (for example after a manual install or older updater), download the matching `recovery-v0.2.2-ablebase-cli-*` archive and `.sha256` file from this release:
   - Verify the SHA-256 checksum against the `.sha256` file (and `SHA256SUMS.txt`).
   - Unpack the complete archive (executable **and** adjacent ONNX Runtime library) into a private recovery directory.
   - Select that unpacked `ablebase` / `ablebase.exe` executable in the upgrade flow (or pass `--reader <path>`) before confirming activation.
4. Confirm the preview to verify recovery on a disposable copy, convert into the new file, and switch the host pointer. Update any scripts or `ABLEBASE_DB` overrides to point at the new database.

### Rolling back or reading old drafts

Stop Ablebase clients, keep the new database and any work saved in it, and run the retained v0.2.2 CLI against a **fresh copy** of `source.db` from the private recovery directory. Never run the old CLI directly against the only recovery snapshot. New and old libraries do not synchronize.

## Downloads

Windows, macOS, and Linux installers are unsigned at the OS level. Ablebase verifies signed desktop updates.

- Desktop ships ONNX Runtime in `resources/` when available at build time and checks `ablebase-releases` for updates.
- Standalone CLI (`ablebase-cli-*`) ships with ONNX Runtime side-by-side and supports `ablebase update`.
- Recovery bundles (`recovery-v0.2.2-ablebase-cli-*`) preserve the previous CLI and its runtime with SHA-256 checksums for manual upgrade and rollback.
- Ranking defaults to `off` (lexical + BM25). Enable Lightweight ML in Settings or via `embed.enable` + `embed.preflight`.
