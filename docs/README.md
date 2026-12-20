# Ablebase documentation

Start with the [installation and demo](../README.md) or go straight to the guide for your task. Development commands are in the README [Develop](../README.md#develop) section and in [AGENTS.md](../AGENTS.md).

| Task | Guide |
| --- | --- |
| Create a résumé, edit entries, and export to PDF or Word | [Résumé builder](builder.md) |
| Automate a draft edit and verify the result | [Bot walkthrough](bot-cli.md) |
| Find a command, JSON parameter, or exit code | [CLI and JSON API](cli.md) |
| Locate a library or change its defaults | [Architecture and settings](architecture.md) |
| Understand stored data, backups, and migrations | [Storage and interchange](schema.md) |
| Understand a match, score, or ranking fallback | [Matching and scoring](scoring.md) |
| Understand page estimates, fit, and refill | [Packing and page budgets](packer.md) |
| Test, publish, or troubleshoot a release | [Release checklist](releases.md) |

## Decisions and plans

- [Product and engineering principles](principles.md) guide design decisions across Desktop and CLI.
- [Ablebase architecture cutover](architecture-cutover.md) proposes a single résumé workflow, a breaking API redesign, an upgrade procedure and release checks.
- [Release and CI improvement plan](release-ci-plan.md) records timing evidence, implemented workflow changes, and remaining release verification.
- [Product proposals](upgrades.md) collect ideas to evaluate, including the first résumé experience, folder-backed storage, and ranking experiments.
- [Review and draft-check fixes](review-check-fixes.md) record evidenced draft-check bugs and the small corrections for hidden evidence, saved skill confirmation, and page warnings.
- [Quality audit](quality-audit.md) records validated matcher, export-order, review-contract, scoring, packing, storage, CLI, Desktop, and related findings from the current tree.

Keep project plans in this directory and link them here. When work ships, update the relevant guide and remove the completed proposal. Keep personal data, local measurements containing private evidence, and temporary test output in the ignored `dogfood/` directory.
