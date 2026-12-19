# Ablebase

Ablebase stores your skills, projects, credentials and experience in a local library. Build a general résumé or tailor one to a job, then export it to PDF or Word.

Desktop and the CLI share a SQLite library, a ranking and packing engine, and the same exporters. [Browse the documentation](docs/README.md).

## Install (end users)

Download the installer for your platform from [GitHub Releases](https://github.com/jaxon-larsen/ablebase-releases/releases/latest). The installers are unsigned at the operating system level, so Windows SmartScreen or macOS Gatekeeper may warn. Ablebase verifies signed Desktop updates.

| Platform | Artifact |
|---|---|
| Windows | `.exe` (NSIS) or `.msi` |
| macOS | `.dmg` |
| Linux | `.AppImage` or `.deb` |

On first run, **Ablebase** creates a library under platform app data (`%APPDATA%\ablebase\library.db` on Windows). Use **Open…** / **New…** in the header to switch databases, and link skills to supporting evidence in the Library view.

Open **Résumés** to browse templates or return to a saved draft. Choose a page target and format, then optionally paste a job description to review matching skills. In the [résumé builder](docs/builder.md), add evidence from the library or click a heading, entry, date or bullet in the preview to edit it. Apply any pending changes and use **Save as…** to export a PDF or editable Word document.

In **Settings**, configure resume defaults, ML resume-generation tools, and validation rules, save portfolio JSON with **Export library…**, back up and restore the full library, or revert recent library edits.

For command-line use, extract the `ablebase-cli-*` archive for your platform. Keep the executable and ONNX Runtime library together. Use `ablebase --version` and `ablebase update --check` to inspect the installation. See the [CLI reference](docs/cli.md).

## Develop

Use a Rust toolchain compatible with [the workspace](Cargo.toml), Node.js 22, and the native Tauri build dependencies for your platform. Run these commands from the repository root.

```sh
cargo build --locked -p ablebase-cli
npm --prefix apps/desktop ci
npm --prefix apps/desktop start
```

`npm start` opens the Tauri window. The Vite dev server alone has no native bridge. Use `--db <path>` for the CLI or `ABLEBASE_DB` for either client.

### Build a demo PDF in PowerShell

Run this from the repository root after building the CLI. It creates an isolated library with fictional evidence. Each run gets a new directory under `dogfood/`.

```powershell
$cli = (Resolve-Path 'target/debug/ablebase.exe').Path
$demo = New-Item -ItemType Directory -Path "dogfood/demo-$(New-Guid)" -Force
$db = Join-Path $demo.FullName 'demo.db'
$pdf = Join-Path $demo.FullName 'resume.pdf'
foreach ($request in Get-Content 'fixtures/demo/seed.jsonl' -Encoding utf8) {
    if (!$request.Trim()) { continue }
    $request | & $cli --db $db json | Out-Null
    if ($LASTEXITCODE) { throw 'Demo import failed' }
}
& $cli --db $db match --job job/demo-data-engineer
if ($LASTEXITCODE) { throw 'Skill matching failed' }
& $cli --db $db resume build --job job/demo-data-engineer --accept-matches --starter technical --pages 1 --fit-policy strict --selection selection/demo
if ($LASTEXITCODE) { throw 'Build failed' }
& $cli --db $db render --selection selection/demo --no-trim --out $pdf
if ($LASTEXITCODE) { throw 'Export failed' }
Write-Output $pdf
```

The demo accepts the proposed skills and renders offline. Use [strict link validation](docs/bot-cli.md) on real drafts before sharing. The fictional links in this fixture are examples.

### Tests and checks

```sh
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo test --locked --workspace --all-features
npm --prefix apps/desktop run test:release
npm --prefix apps/desktop run check
npm --prefix apps/desktop run build
```

Linux CI requires Poppler `pdftotext` for PDF text checks. Local tests skip those checks only when the binary is absent.

Ranking starts in `off` (lexical + BM25) mode. Select **Lightweight** under **Settings → Ranking** (`ML resume-generation tools`) to download and prepare the local cross-encoder reranker (~40 MB). Builds use the local cache. See [CLI ML tier preparation](docs/cli.md#host-ml-ranking-tiers) for automation. On Windows, builds cache `onnxruntime.dll` under `%LOCALAPPDATA%\ablebase-build-cache\onnxruntime\<ver>\`. Use `ORT_DYLIB_PATH` to supply an existing runtime.

## Documentation and plans

[All guides](docs/README.md) · [Design principles](docs/principles.md) · [Release checklist](docs/releases.md) · [Release and CI plan](docs/release-ci-plan.md) · [Product proposals](docs/upgrades.md)
