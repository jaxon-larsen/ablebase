# Agent notes

Before changing scoring, matching, packing, settings, or the Desktop/CLI contract, read [docs/principles.md](docs/principles.md).

- Do not commit, push, stash, or edit unrelated uncommitted files unless you were asked to.
- Personal snapshots and dogfood output go in gitignored `dogfood/` inside this repo (for example `dogfood/before/`), never loose under `C:\Users\Jaxon\coding\`.
- On SpaghettiSteed, prefer the CI `ablebase-cli-Windows` / `ablebase-cli-Linux` artifact for the commit under test instead of compiling the full app. Check free space on `C:` before any `cargo` build, share one build per test round, and delete scratch `target` folders when the round no longer needs them.

See also [docs/architecture.md](docs/architecture.md), [docs/scoring.md](docs/scoring.md), and [docs/cli.md](docs/cli.md).
